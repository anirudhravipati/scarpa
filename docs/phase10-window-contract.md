# Phase 10 viewer window — host contract (RQ-037, RQ-142, RQ-181)

**Status:** contract frozen before implementation (branch `feature/scarpa-viewer-window-1m`,
base `main` `0f3c3b0`). The DoD for each clause is the gate list in §9. Implementation
notes live in [docs/phase10-viewer.md](phase10-viewer.md); this file is the interface.

## 1. Shape: Blood drives, Rust pumps and paints

**Dependency note:** the crate pins `winit 0.31.0-beta.5` (a pre-release, pinned in
`viewer/Cargo.lock`); its event-loop API (`pump_events_ext`, `ActiveEventLoop`,
`create_window`) is the 0.31 surface and may move at 0.31 final.

- **Blood owns the handler and all camera/input decisions.** `src/viewer_window.blood`
  maps a raw window event to `scarpa.viewer_session.Input` and calls
  `scarpa.viewer_session.apply_input`; it owns the session (camera, home, hover point,
  hover item, selection, legend, keyboard focus, window focus, virtual clock, frame
  counter), builds the state, the layout (`scarpa.viewer_layout.build_layout`), the
  request (`scarpa.viewer_host.window_request_json`) and the SCN1 bytes
  (`scarpa.scene_pack.pack_view` — once per session). No camera math lives in Rust.
- **Rust is the pump and the painter.** `viewer/src/window.rs` creates the winit event
  loop and window, pumps raw events into a buffer for Blood, paces frames, runs the
  async `HoverPicker`, builds a `PreparedRender` per frame on a session-long
  `GpuContext`, and paints one `encode_frame(target_view)` for both the window (the
  acquired surface view) and the scripted path (the offscreen `colour_view`).
- **One handler for the window and the script.** A real `scarpa view BUILDING` runs
  `poll -> (raw events) -> handle_event -> frame_begin -> layout -> paint(surface)`.
  `--script` feeds the scenario's `event` / `semantic` steps into the same
  `handle_event`, the same `frame_begin`, the same `paint(offscreen)`. The scripted
  mode never creates a winit window, never reads a wall clock, and never calls `poll`.

## 2. CLI surface

```
scarpa view BUILDING [VIEW] [--window] [--size WxH] [--dpr 1|2] [--adapter auto|cpu|gpu]
scarpa view BUILDING [VIEW] --script FILE.scenario.json --out DIR [--size WxH] [--dpr 1|2] [--adapter auto|cpu|gpu]
scarpa view BUILDING [VIEW] --window-smoke [N] [--capture-png OUT.png] [--size WxH] [--adapter auto|cpu|gpu]   (added with the display-handle fix; P10-16)
scarpa view BUILDING --capture-png OUT.png --state STATE.json ...      (unchanged)
scarpa view --adapter-probe                                            (unchanged)
```

- `--window-smoke [N]` (added 2026-12-30, RQ-037 / RQ-181, harness check
  P10-16) is the real-window E2E smoke: it opens the real winit window, wgpu
  surface and swapchain on the desktop, pumps the OS event queue and paints N
  frames (default 8) through the same `frame_once` → `frame_begin` / `layout` /
  `paint(surface)` path the interactive window runs, **then interacts**: it
  posts real Win32 input messages to the window's HWND (the host
  `scarpa_viewer_window_input` → `PostMessageW` → winit's wndproc → the
  translator → `handle_event`): first a left-drag orbit (`WM_LBUTTONDOWN`, six
  `WM_MOUSEMOVE`s, `WM_LBUTTONUP`), then a `WM_MOUSEWHEEL` zoom notch, key `P`
  and key `L` (`WM_KEYDOWN` + `WM_CHAR` + `WM_KEYUP`), then a left click —
  pumping and painting frames between them — and requires the view and state
  to change (yaw ≥ 5°, ortho height shrank, projection `perspective`, legend
  toggled, a selection, a different canonical state hash, 0 post errors); then
  **in perspective it wheels in to the zoom-in limit (§3 Zoom)**: 16 posted
  wheel messages at the viewport centre, each preceded by a posted pointer
  move at the same point (a `WM_MOUSEWHEEL` carries no position — the
  translator builds the wheel event from its tracked cursor, which real OS
  pointer moves overwrite while the mouse sits in the window; the pointer move
  pins the anchor deterministically); each posted `WM_MOUSEWHEEL(120)`
  arrives at the handler as three wheel lines, so about 48 notches — the pose
  before the wheel-in is 17.00338 m, the limit at that pose is 5.422972 m, and
  the 11th notch — posted message 4 of the 16 — reaches it), then one more
  posted
  wheel message that must leave the camera unchanged (the notch is
  absorbed at the limit; the canonical state hash may change if real OS
  pointer moves change the hover point). The smoke requires the camera to have stopped within
  1e-3 m of `zoom_in_bound` computed at runtime at the same local point, the
  effective eye not inside the Scene bounds, the distance smaller than before
  the wheel-in, and the extra message to be a no-op; `persp_zoom_converged`
  compares the stopped distance with `zoom_in_bound` computed at the stop
  camera — a consistency check inside the smoke (the independent recomputation
  of the limit in Python from the manifest bounds is harness check P10-17);
  the observed values are in
  the summary's `interaction` object (`persp_zoom_before_m`,
  `persp_zoom_after_m`, `persp_zoom_bound_m`, `persp_zoom_converged`,
  `persp_zoom_at_bound`, `persp_zoom_eye_inside`,
  `persp_zoom_extra_notch_noop`). It then reads
  the PRESENTED swapchain frame back through the key-`S` path (copy before
  `present()`), writes the PNG (`--capture-png PATH`, default
  `window-smoke.png`) and its `scarpa.view.shot/1` sidecar (`kind: presented`,
  `presented: true`, RFC 3339 `captured_at`, app build hash) and prints one
  `scarpa.view.window-smoke/1` JSON line on stdout (frames requested/painted,
  `events_seen`, shot, `interaction`, `host`: `created`, `format`,
  `presented_copy`, `size_px`, `dpi_scale`, `frames_presented`, `present_skips`,
  `readback_ok`), exit 0. Any winit/wgpu/surface failure or an interaction
  that did not change the view exits 1 typed (`scarpa view for <path>: …` or
  `cannot open window: <reason>`) and claims nothing presented. A frame the
  host skipped (surface/texture size mismatch for one frame, occluded window)
  does not count toward N: the smoke paints a bounded number of extra frames
  until the host reports N presented frames. Usage errors (N = 0 or non-numeric,
  `--script`, `--window` or `--state` with `--window-smoke`, `--capture-manifest`
  etc.) exit 2, nothing written. `--capture-png` is interpreted as the smoke's
  shot path only when `--window-smoke` is given.

- `--window` is the default interactive mode; it is also accepted explicitly
  (`scarpa view BUILDING VIEW --window`). `--script` selects headless scripted mode and
  requires `--out DIR`; `--out` without `--script` is a usage error; `--script` together
  with `--window` is a usage error.
- `--size WxH` (within 320x200 .. 4096x2560) is the logical window size: in window mode
  the initial inner size **requested** of the window (1600x1000 default), fitted to the
  display as stated in "Initial window fit" below; in scripted mode the window
  whose events the script drives (never fitted). `--dpr 1|2` is the device pixel ratio in scripted mode
  (default 1). In window mode `--dpr` is **ignored**: the OS scale factor decides
  (`>= 1.5 -> 2` else `1`, read from the window once it exists; the sidecar records the
  true `dpi_scale`).
  `--adapter` selects the DX12 adapter (`auto` prefers a hardware GPU, `cpu` is WARP —
  the scripted smoke runs on `cpu` so it is deterministic on any DX12 host).

**Initial window fit (added 2026-12-30, RQ-037 / RQ-142 — the fix for survey pin 1,
`qa/viewer-survey` `default-window-exceeds-screen`).** In window mode the window the
viewer opens is fully inside the display's usable work area (the monitor's bounds less
the taskbar and other reserved strips) on any DPI — except when the work area itself is
smaller than the 320x200 minimum (rule 3), where the window keeps the minimum and
overhangs. The rules, in order:

1. The wanted physical inner size is the requested logical size × the OS scale factor
   (`1600x1000` → `2000x1250` px at 125 %), snapped down to a multiple of the integer dpr
   the renderer paints at (`>= 1.5 -> 2` else `1`), so the swapchain stays exactly
   `logical × dpr` px on every frame.
2. The ceiling is the work area less the window's frame (outer minus inner, measured on
   the created window): the whole outer rectangle — title bar, top strip, viewport,
   legend and status bar — lies inside the work area. A request that fits is opened at
   exactly its size; one that does not is clamped to the largest size that fits.
   `--size WxH` is therefore a **requested** initial inner size in window mode, not a
   promise: on a 1920x1080 display at 125 % (work area 1920x1020, frame 18x47 at this
   scale) the 1600x1000 default opens at 1902x973 inner / 1920x1020 outer at (0, 0)
   instead of 2000x1250 at the OS default position; a `--size` larger than the display
   is clamped the same way (at the same display `--size 640x400` fits and opens at
   exactly 800x500 inner / 818x547 outer, centred at (551, 236)).
3. The documented 320x200 minimum is a floor: the inner size never drops below
   `320×dpr × 200×dpr` physical (the 320x200 logical minimum once divided by dpr). On a
   work area too small even for that the window keeps the minimum and overhangs the
   work area, pinned to the work-area origin — it is never opened below the minimum.
4. The window is centred in the work area when there is slack, and pinned to the
   work-area origin when it fills or overhangs it (title bar and top strip stay visible).
5. Scripted mode (`--script`) never applies the fit: `--size` there is the logical window
   the script drives, unchanged. `--window-smoke` opens the real window and so applies
   the fit like any window (with `--size 640x400` it opens at that size; without
   `--size` it shows the default clamp).
The fit is applied once, at open: dragging the window to another monitor or a taskbar
that appears later does not re-fit it. A runtime scale change is still handled as before
(the surface is reconfigured for the new `ScaleFactorChanged`); the initial fit is not redone.

`scarpa_viewer_window_info` (the smoke's `host` object) records the fit: `requested_logical`
`[w, h]` (the requested logical inner size), `frame_px` `[w, h]` (outer minus inner,
physical), `work_area_px` `[x, y, w, h]` (the monitor work area the fit used, physical
desktop coordinates; `null` where the platform cannot report one), `window_outer_px`
`[x, y, w, h]` (the live outer rectangle of the created window, frame included) and
`fit_clamped` (true when the opened inner size differs from the request snapped down to
the dpr grid: the work area forced a size smaller than the snapped request, or the
320x200 x dpr floor raised it. A request that fits is opened at its snapped size and
reports `fit_clamped: false` even when the snapping itself moved it off the raw logical
x scale value).
Harness check **P10-19** (added with this fix; P10-16 is unchanged) asserts
`window_outer_px` lies inside `work_area_px`, that `size_px` + `frame_px` = the outer
size, that the inner size never drops below the 320x200 minimum, sits on the dpr render
grid, is the fit of the request and is centred, that `fit_clamped` is true exactly when
the opened inner size differs from the request snapped to the dpr grid, and that a
clamped fit is tight to the work area; it runs the smoke both with `--size 640x400` and without `--size` (the default
request 1600x1000), and each run's PNG still decodes, is non-blank and draws the model.
Positive controls: the pre-fix numbers (outer 2018x1297 at (160, 160) on a 1920x1020 work
area) and an uncentred window are flagged by the same predicate. Where the platform
cannot report a work area (`work_area_px: null`) the host opens the window at its
requested size and P10-19 fails rather than passing silently — it fails in the safe
direction.
- `--frames` and `--state` (and the `--capture-*` paths) remain capture-only: giving
  them in window/script mode is a usage error (exit 2), as today.
- Exit codes: `0` success; `1` typed failure on stderr `scarpa view for <path>: <reason>`
  with no partial files (`--script`: the artefacts are collected in memory and written
  only after every step succeeded); `2` usage / scenario-shape error, nothing written.
- Leaving the window (close button, Esc, or the event loop exiting) is success (0).
  A host that cannot create a window or a surface fails typed (exit 1):
  `scarpa view for <path>: cannot open window: <reason>`.

## 3. Raw window event vocabulary

The single event shape both the winit translator (Rust `poll`) and the scenario `event`
steps produce. Coordinates are logical window pixels, top-left origin. JSON objects:

| kind | fields | source (winit) | handler effect |
|---|---|---|---|
| `pointer_move` | `x_px`, `y_px` | `PointerMoved` | hover point; drag delta if a button is held |
| `pointer_down` | `button` (`left`\|`middle`\|`right`), `x_px`, `y_px` | `PointerButton` pressed | arm drag or click; hit target if over one |
| `pointer_up` | `button`, `x_px`, `y_px` | `PointerButton` released | release drag; click if the pointer did not travel ≥ 4 px |
| `wheel` | `delta_y` (notches, positive = zoom in), `x_px`, `y_px` | `MouseWheel` (`LineDelta(y)`; `PixelDelta` / 120 px) | `Zoom { notches, x_px, y_px }` in viewport coords |
| `key` | `key` (`F`\|`R`\|`P`\|`L`\|`S`\|`Escape`\|`Tab`\|`Enter`\|`Space`), `pressed`, `repeat` | `KeyboardInput` (any A–Z letter or Backspace; unlisted keys are logged and ignored) | F fit, R reset, P toggle projection, L legend, **S presented shot (window mode only — a scripted S is logged as `shot_window_only` and takes no shot)**, Esc close, Tab focus, Enter/Space activate |
| `modifiers` | `shift`, `ctrl`, `alt` | `ModifiersChanged` | Shift + left drag pans; Shift + click is not a click |
| `resize` | `width`, `height` (logical), `dpr` | `SurfaceResized` / `ScaleFactorChanged` | window size, viewport, session viewport |
| `focus` | `focused` (bool) | `Focused` | `window_focused` (status + observers) |
| `close` | — | `CloseRequested` | close session (always closes; Esc clears a non-empty selection first and closes only when nothing is selected) |
| `redraw` | — | `RedrawRequested` | request one frame (tick). The current host does not call `window.request_redraw()`, so a real window never emits it; the row is kept in the vocabulary so a later repaint scheduler can use it — Blood paints whenever the state is `dirty` |

Handler rules (all in Blood, `src/viewer_window.blood`):

- **Orbit:** left button down in the viewport + move: `Input.Orbit { dx_px, dy_px }`
  per move event (drag deltas, `viewer_camera.orbit`: 0.25°/px yaw and pitch, no roll,
  pitch clamped ±89° by `clamp_pitch`).
- **Pan:** middle button, or Shift + left button: `Input.Pan { dx_px, dy_px }` (1:1 at
  the target depth, `viewer_camera.pan`).
- **Zoom:** wheel over the viewport: `Input.Zoom { notches, x_px, y_px }` with the
  cursor in viewport coordinates, applied through `viewer_camera.zoom_at_bounded`
  (below the zoom-in limit it is exactly `zoom_at`: anchored at the cursor,
  factor `0.9^notches`). **Zoom-in limit (RQ-037):** the wheel never takes the
  eye inside the bounding box that encloses the model's evaluated solid geometry — the
  Scene bounds, the same box fit-all frames — grown by 1 % of its diagonal as
  a clearance (at least 1 mm), so the near plane does not touch the geometry.
  The wheel stops when the next notch would take the eye inside that bounding
  box. The effective eye distance D is the perspective `distance_m` and, in
  ortho, `ortho_height_m / (2 · tan 22.5°)` — the distance the P toggle assigns
  (`toggle_projection` preserves D exactly, so both projections stop at the
  same D at the same cursor). The eye travels along its zoom direction: the
  line from the cursor anchor A (the world point on the target plane under the
  cursor) to the current effective eye E, where the eye at effective distance
  t is `A + (t / D) · (E − A)`. A notch that would cross the bounding box is
  applied only as far as the face, so the eye stops on the box face (to the
  camera's floating-point tolerance — the harness P10-17 allows 2e-3 m;
  measured 1.9e-7 m); the next notch inward changes
  nothing and is logged `zoom_at_bound` (`notches=<n> at <vx>, <vy> absorbed at
  the zoom limit`). The event-log detail of the step that moved and stopped on
  the face says `(stopped at the zoom limit)`. Steps below the limit are the
  unchanged `0.9^notches` step anchored at the cursor, and an in-then-out round
  trip below the limit returns to the starting camera the way the unbounded
  step itself does (the distance exact, the target within 1 ulp, the canonical
  6-decimal echo identical). That round-trip exactness is a property of
  unclamped steps only: a step stopped at either face is not undone by one
  notch the other way — one notch out from the inner stop moves outward toward
  the outer limit, and one notch in from the outer stop moves inward. **Zoom-out
  limit:** the zoom range has two limits. The outer zoom-out limit is 10 times
  the fit-all distance of the current view — 10 times the distance at which
  the whole model just fits the window (the fit-all distance for the current
  view direction and window size; `viewer_camera.zoom_fit_distance`:
  the orthographic fit height of the Scene bounds at the camera's yaw, pitch
  and the viewport, converted to the effective distance D — the same D in both
  projections); the effective eye distance may not exceed it. A wheel-out that
  would exceed it is applied only as far as the limit (detail `(stopped at the
  zoom-out limit)`); a further notch outward changes nothing and is logged
  `zoom_at_outer_limit` (`notches=<n> at <vx>, <vy> absorbed at the zoom-out
  limit`). A pose already beyond the outer limit is pulled back to it by the
  next zoom-out notch. The 10 is a declared viewing cushion, not a measurement
  of the building and with no code or safety meaning. Fit and reset set the fit
  distance, inside the range. With no bounds (empty model) zoom-out keeps the
  old absolute ceiling (1 000 000 m). On ordinary-house at 640×296, yaw 45°,
  pitch 35.26439°: D_fit 23.324253 m, outer 233.242528 m (ortho_height_m
  193.224437 m). The outer limit and the ortho effective distance use the 45°
  toggle convention, so a perspective state loaded with a different `fov_deg`
  is compared against the 45°-equivalent scale; the inner bound is exact at
  any fov because it uses the camera's own focal. Fit,
  reset and the projection toggle are unchanged. In orthographic projection the
  eye does not enter anything: the same limit is carried as the view height —
  `ortho_height_m` may not shrink below the height a 45° perspective view would
  frame from that eye distance, so toggling P keeps the same framing and the
  same stop. With no bounds (empty model) the old absolute floors apply:
  0.001 m perspective, 0.0001 m orthographic. This is a bound on the camera,
  not a collision check: the bounding box is not a declared property of the
  building, and annotation lines (grid lines are drawn 3 % beyond it; level
  marks, dimensions, leaders) may sit outside it. The bounding box is
  conservative: inside it there may be air (a courtyard, an L-plan, a low
  wing), so the wheel may stop in open air short of the walls — the limit says
  the wheel keeps the eye outside the bounding box, never that the eye cannot enter the
  building. It bounds the eye, and only the wheel: orbit swings the eye around
  the target at the same distance, pan carries target and eye together, and
  fit, reset, the P toggle, an injected `--state` pose, a `--script` semantic
  zoom/orbit/pan or a distance already outside the range can all
  put the eye inside the bounding box or beyond the outer limit; the wheel then
  does not move deeper at once and zoom-out still works (the interface does not
  push out an eye that is already inside the box; a pose beyond the outer limit
  is pulled back to it by the first zoom-out notch). The 1 % of the diagonal is a declared viewing cushion — a
  constant chosen so the stop sits just outside the outermost wall and the near
  plane does not touch the geometry — not a measurement of the building and no
  code or safety meaning. The box is the evaluated Scene as drawn — the whole
  building's solid geometry, not the declared cells and not the selection — and
  a section clip does not shrink it. It bounds the eye, not where the view
  points: with the cursor over empty ground or sky the target can still walk
  away and the house can leave the frame.
- **Fit / Reset / ToggleProjection:** F, R, P: `Input.Fit`, `Input.Reset`,
  `Input.ToggleProjection` (Fit and Reset start the declared 180 ms transition —
  `StartTransition` to the target camera, `Progress` each frame from the clock; any
  orbit/pan/zoom during a transition interrupts it with `Interrupt { to }`, no jump).
  ToggleProjection applies immediately.
- **Legend:** L, or a click on the `legend-toggle` hit target, or Enter/Space while
  `legend-toggle` has keyboard focus: toggles `legend_collapsed`. Hit targets and the
  legend region are tested **before** viewport picking: a click on the legend never
  selects or orbits, a **pointer move over the legend (or a hit target) clears the
  hover** (no pick request), and the **wheel over it is ignored** (`wheel_ignored`) —
  the open legend panel shields the viewport drawn beneath it. The hover tooltip is
  never drawn over the open legend panel: when its clamped position would overlap the
  panel it moves left of it, and when no room is left it is hidden. The hit target
  carries its accessibility shape in the layout: `role: "button"` and `name`
  (`"Hide legend"` when the panel is open, `"Show materials (n)"` on the collapsed
  chip). **The open legend panel is clamped to the viewport inset and never draws
  over the status bar or the top strip:** the clamped height holds as many rows as
  fit (material rows, with `legend.more` naming the rest — one row reserved for it).
  The panel is drawn only when the clamped height can hold its header block (title +
  toggle, 40 px at `ui_scale` 1) plus at least one row; otherwise it is not drawn at
  all — no `legend` region, no `legend.*` text, no `legend-toggle` hit target (e.g.
  320x200: the clamp is 48 px idle and <= 32 px with a wrapped selection, below the
  40 px header + 20 px row; `L` still toggles, and the collapsed chip is the compact
  form). `legend.more` is never laid out outside the legend region.
- **Hover:** while the pointer is inside the viewport (and not over chrome), the hover
  point is the pointer's viewport-local `(x_px, y_px)`; it is what the async picker
  samples (§5). **The hover tooltip (and the pinned `selected:` label) is never drawn
  over the top strip or the status bar:** a position the window clamp already lands
  inside the viewport is kept; one that would land on a strip is re-clamped inside
  the viewport inset (8 px); when the viewport is too short to hold the 4-line label
  plus that inset the label is hidden (no `tooltip` region, no `tooltip.*` text).
- **Click select:** a left click in the viewport (down+up, no drag ≥ 4 px, no Shift) on
  empty space clears the selection.
- **Status bar:** `units: m`, the cursor coordinate (3 dp, equal to the CPU pick's
  `world_m`, or `cursor: not claimed`), the selection summary and the clip text. The
  clip text is the canonical state's `clip` (§7): a `section:`/`plan:` view token
  resolves to its cut plane at session open and the window's state carries it, so
  opening `section:x:6000:-x` shows `clip: x = 6.000 m, keep negative` (a plan cut
  keeps the geometry below the plane — axis z, keep negative:
  `clip: z = 1.200 m, keep negative`) with `clip_active`
  true and the `clip-control` region in the layout; an uncut view has no clip and no
  clip text. The
  bar's **shape depends on the window width and whether the view shows a clip**
  (a cut view token, fixed at session open), never on the pointer: a wide window
  (single-row selection slot `>= 400 px * ui_scale`) lays out one row
  `units | cursor | selection`; a narrow window always uses at least two rows — row 1
  `units | cursor`, row 2 the selection summary across `w - 2*p16`. When the view
  has a clip, the `clip-control` region sits at the right of the bar across its full
  height and its width is reserved out of the single-row selection slot, so a cut
  view reaches the two-row layout at a wider window than an uncut one (at 800 px
  wide: uncut `[0, 208, 800, 32]`, cut `[0, 192, 800, 48]`). The selection
  wrap reserves the widest cursor readout, so a selection summary that fits row 2
  keeps the bar two lines tall and the viewport rect constant for a given window size
  and view and whatever the pointer says (the pass-1 layout and the final layout
  agree, and the pick is computed against the same viewport the frame is drawn in:
  before any pick ray is cast the session's viewport is refreshed from that frame's
  layout). A summary that wraps adds a line per wrapped row — the declared escape
  hatch: at 320 px wide a single office-archetype item id already takes three rows
  (status 80 px, viewport 32 px, against 64 px idle) — so a selection can shorten
  the viewport. Known limit (pre-existing in `viewer_layout.blood`; named in
  docs/phase10-viewer.md §10.3): at and below 320 px wide (and with a real hover
  readout below about 412 px) the cut view's clip text overprints the cursor readout,
  and below about 640 px wide it overprints a selection summary on row 2 (measured at
  400 × 300: selection `[16, 278, 299, 12]` under `clip-control` `[200, 252, 192, 48]`).
- **Close:** `close` (the window's close button) or the event loop exiting always
  closes. **Esc clears a non-empty selection first** (`escape_clear_selection`); with
  nothing selected Esc closes the session (`escape`).
- **Focus:** Tab moves keyboard focus between the viewport (none) and `legend-toggle`;
  the layout's `focus` ring shows it (`FocusRing`).

## 4. Blood <-> Rust extern service

`src/viewer_window.blood`:

```
extern service ViewerWindow {
    fn open(request: [u8], scene: [u8]) -> i32 = "scarpa_viewer_window_open"
    fn poll(mut buf: [u8], cap: u32) -> i32 = "scarpa_viewer_window_poll"
    fn frame_begin(mut buf: [u8], cap: u32) -> i32 = "scarpa_viewer_window_frame_begin"
    fn paint(request: [u8], target: i32) -> i32 = "scarpa_viewer_window_paint"
    fn shot(png_path: [u8], sidecar_path: [u8], meta: [u8]) -> i32 = "scarpa_viewer_window_shot"
    fn layout(mut buf: [u8], cap: u32) -> i32 = "scarpa_viewer_window_layout"
    fn sha256(text: [u8], mut out: [u8], cap: u32) -> i32 = "scarpa_viewer_window_sha256"
    fn close() -> i32 = "scarpa_viewer_window_close"
}
```

(`layout` returns the measured layout JSON of the last painted frame — the layout
observer; `sha256` returns 64 hex characters of a text — the state hash in observers and
sidecars. Both are `scarpa_viewer_window_*` exports too.)
```

All exports are `scarpa_viewer_window_*` (covered by `package.blood`'s
`ffi.symbols: ["scarpa_viewer_*"]`). There is one window session per process (the CLI
runs one); a second `open` closes the first.

- `open(request, scene)`: `request` is the first frame's `scarpa.view.request/1`
  document (§6), `scene` the SCN1 buffer packed once for the view draw. Returns
  `0` ok; `1` typed failure (Rust prints `scarpa view for <path>: <reason>`); `2`
  request-shape error (Rust prints `scarpa view: <reason>`). In `window` mode the winit
  event loop is created here; the window itself and the surface are created on the
  first `poll` (winit 0.31 hands out `&dyn ActiveEventLoop` only inside a pumped
  callback — `ApplicationHandler::can_create_surfaces`). In `offscreen` mode no winit
  type is touched; the `GpuContext` is created against `Rgba8Unorm`.
- `poll(buf, cap)`: window mode only. Pumps the event loop
  (`pump_events_ext().pump_app_events(Some(16 ms), app)`), translates every winit
  window event to the §3 vocabulary and writes
  `{"events":[...],"exit":false|true}` into `buf`; returns the byte count, `-1` when
  `cap` is too small, `-2` when the session is not a window session, `-3` on a pump
  failure (typed line printed). Offscreen sessions never call it.
- `frame_begin(buf, cap)`: starts one frame and drains the async `HoverPicker`. The two
  hosts pace differently and the contract states it plainly:
  - **window mode** is paced by the window loop itself (the 16 ms winit pump and the
    Fifo swapchain acquire/present). `frame_begin` polls non-blockingly
    (`device.poll(PollType::Poll)`) and drains; **only while a pick tile copy is in
    flight** (the frame after a pick request) it waits, bounded (2000 ms), with
    `PollType::Wait { submission_index: None, timeout: 50 ms }` until the map callback
    has fired and the answer is drained. That keeps the one-frame hover latency honest
    on any frame time (on WARP or a slow GPU a bare `Poll` used to leave the hover
    highlight waiting for the next input event). With nothing in flight it never blocks.
  - **scripted (offscreen) mode** is headless and has no swapchain to pace it, so
    `frame_begin` waits (bounded, 2000 ms `Wait` steps, 120 s deadline) on the previous
    submission's fence every frame after the first — the headless analogue of vsync —
    then drains.
  Both waits are **fence waits** (pacing), never readback waits: the pick answer is read
  from the map callback's channel (`drain`), never from a block on the map. Writes the
  frame status JSON:
  `{"frame":N,"resolved":R,"resolved_frame":F,"item_index":I,"sync_waits":W,"fence_waits":K,"in_flight":B,"dt_ms":D}`
  where `item_index` is the raw id-texture value of the latest resolved pick
  (`0` = nothing, `k` = drawn face `k - 1` of the view draw — quads then polygons, the
  same order as the SCN1 items table), `resolved_frame` the frame whose pick it is;
  `sync_waits` counts **synchronous readback waits** (blocking waits taken to obtain an
  answer in the same frame — the bench's control path only; structurally 0 on the
  product window and scripted paths because no code there increments it), `fence_waits`
  counts the **waited frames** (one per `frame_begin` that waited at all — never the
  number of `Wait` slices, which is a timing quantity and would differ between two
  identical runs), `in_flight` says whether a pick copy is still pending
  (the session then keeps painting, at most 3 extra frames, to drain it).
  Returns the byte count, `-1`/`-2` as above.
- `paint(request, target)`: builds one frame for `request` on the shared `GpuContext`
  (fonts cached; layout re-measured with the renderer's font metrics; atlas, projector,
  instancing types, mesh and UI vertices rebuilt; `PreparedRender` buffers created) and
  paints it with the one `encode_frame(target_view)`. `target` `0` = the window: acquire
  the surface texture, paint into its view, submit, `present()`; `1` = the offscreen
  `colour_view`, submit only. If `request.state.hover` is set and the pointer is inside
  the viewport, the same submission copies the `HoverPicker` tile of the id texture
  around that point and registers the asynchronous map (never waits). Returns `0` ok;
  `1` typed failure; `2` request-shape error (stderr lines as `open`).
- `shot(png_path, sidecar_path, meta)`: writes the last painted frame as a PNG and its
  sidecar JSON (§8). Window mode: the surface is configured with `COPY_SRC` when the
  capabilities list it; the shot paints one more frame into the acquired swapchain
  texture, copies that texture to a readback buffer in the same submission, presents,
  waits for that buffer's map and writes the PNG — a **presented** shot. When the
  surface cannot be copied, `shot` returns `1` and writes nothing (it never substitutes
  an offscreen frame for a presented one). Offscreen mode: reads the offscreen colour
  target and writes the PNG — `kind: "offscreen"`, `presented: false`. `meta` is a JSON
  object with the fields Blood knows (`schema`, `kind`, `captured_at`, `note`,
  `app_build_sha256`, `design_hash`, `state_hash`); Rust adds `window_title`,
  `window_rect_px`, `dpi_scale`, `presented` and writes the sidecar. Returns `0` ok,
  `1` typed failure, `2` bad arguments.
- `close()`: drops the surface, window, event loop and `GpuContext`, flushes the
  picker. Returns `0`. Idempotent.

## 5. RQ-142: the async hover picker in the product path

The window loop uses `viewer/src/hover.rs`'s `HoverPicker` exactly as the pick bench
paces it: each painted frame queues a `TILE x TILE` (5 x 5) id-texel copy centred on
the hover point (`copy_at`) in the frame's submission, registers the asynchronous map
(`map`), and the next `frame_begin` drains and reports `item_index`/`resolved_frame`.
In window mode that next `frame_begin` polls without blocking when nothing is in
flight and waits (bounded) on the previous submission's fence only while the tile copy
is in flight, so the map callback has fired before `drain`; in scripted mode the
bounded fence wait covers every frame. Latency is one frame (two if the pointer moved
between the request and the answer). `sync_waits` is the count of **synchronous readback
waits** and stays `0` — it is incremented only by the bench's control path; the
meaningful evidence on the product path is the bounded wait timeout, the `fence_waits`
count and the `picks_resolved` count (P10-15 asserts a pick resolves within the
scenario's frame budget with `sync_waits` 0). The capture path (`--capture-*`) keeps
its synchronous id-buffer readback unchanged.

Hover identity (the outlined item, the tooltip, the hover-id in the layout, the
`hover` object in the request) is the item of the **async GPU pick** resolved for the
current hover point. The status-bar cursor coordinate (`cursor: x, y, z m`) is the CPU
analytic ray hit at the same point (`viewer_pick.ray_pick`, 3 decimals) — the GPU id
buffer carries no world point. When the two disagree on the item (edge pixels), the
hover highlight follows the GPU pick and the CPU cursor text still shows the analytic
surface point (`hover_agree: false` in observers); on non-edge pixels they agree, as
the capture agreement grid already establishes. A click selects the item of the async
pick requested at the click point when that answer arrives (the pending click is
resolved on the next `frame_begin`); a click on empty space clears the selection.

## 6. The per-frame request

`src/viewer_host.blood` gains `window_request_json(prepared, options, building_path,
binary_sha256, blood_version, pick, window_mode, title)`: the same `scarpa.view.request/1`
document `request_json` builds, with empty `picks.samples`, `paths` as empty strings,
`frames: 1`, and one extra key:

```json
"window": { "mode": "window" | "offscreen", "title": "<window title>", "pick": true | false }
```

`pick` is whether this frame asks the host for a fresh async hover pick (true only when
the session has a hover point and the pick state is waiting for one).

`Request` gains `#[serde(default)] window: Option<WindowSpec>` (capture requests omit
it). Blood builds a `PreparedCapture` value per frame from the session: stored scene
facts (design hash, register, bounds, building id/name, palette, draw) and the frame's
`ViewState`, effective camera (`session.camera`, with projection), layout and hover
pick. The SCN1 bytes are packed once at session open from the same draw.

## 7. Canonical state: dump and inject

The canonical state document is exactly what `--state` takes: `viewer_state.parse_state`
accepts it and `viewer_state.canonical_echo_json` emits it (`id`, `view`, `projection`,
`camera`, `clip`, `hover`, `selected`, `legend`, `phase`, `loading_progress`,
`error_message`, `motion`, `ui_scale`). The window keeps its extra interface facts
(window focus, keyboard focus target, hover item, frame counter) in the session and
reports them through the layout observer and the event log — never by adding keys to
the canonical state (which would break `--state`'s fail-closed validation).

- **Dump:** every `state` step (and the end of a scripted run) writes
  `<out>/<id>.state.json` = the canonical echo. The window's `clip` is the view
  token's resolved cut plane — `section:x:6000:-x` dumps `"clip": { "axis": "x",
  "position_m": 6, "keep": "negative" }`, `plan:ground:1200` dumps `"clip": {
  "axis": "z", "position_m": 1.2, "keep": "negative" }` (a plan cut keeps the
  geometry below the plane — axis z, keep negative), an uncut view dumps `"clip": null`.
- **Inject:** `{ "op": "state", "inject": "<path>" }` reads the file, validates it with
  `viewer_state.parse_state` (unknown key / wrong type / out-of-range → exit 2,
  `scarpa view: state <path>: <field> <problem>`, nothing written), validates `hover`
  inside the viewport and every `selected` id in the visible item set (fail-closed,
  exit 2), then sets the session camera (and its projection), hover point, selection
  and legend from it. `home` is not replaced (R resets to the opening home camera).
  `motion` must be `null` in an injected state (a scripted inject is a pose, not a
  playback). The `clip` is fixed by the view token (the draw list and the SCN1 bytes
  are cut once at session open), so the injected `clip` must equal the session's:
  `null` for an uncut view, the token's cut plane for a `section:`/`plan:` view; a
  mismatch is refused exit 2 (`scarpa view: state <path>: clip a window session's
  clip is fixed by the view token (clip must be ...)`). A dumped state always
  re-injects cleanly.

## 8. The scenario format `scarpa.view.scenario/1`

A scenario is a `*.scenario.json` document under `examples/design-eval/viewer/scripts/`:

```json
{
  "schema": "scarpa.view.scenario/1",
  "name": "smoke",
  "description": "opens, ticks, hovers, clicks, orbits, zooms, fits, resets, toggles projection and legend, resizes, closes",
  "frame_ms": 16,
  "frame_budget": 24,
  "steps": [ { "op": "tick", "frames": 2 }, ... ]
}
```

Unknown top-level keys or step keys are script errors (exit 2). `frame_ms` (default 16)
is the virtual clock step per frame; `frame_budget` (default 64) caps the frames a
script may run (`frames_used > frame_budget` → exit 1 typed). Steps:

| op | fields | effect |
|---|---|---|
| `tick` | `frames` (default 1) | run N frames: `frame_begin` → resolve pending picks/transitions → layout → `paint(offscreen)` |
| `event` | §3 event fields (`kind`, ...) | deliver one raw window event to the handler |
| `semantic` | `action` (`fit`\|`reset`\|`toggle_projection`\|`toggle_legend`\|`escape`\|`focus_legend`\|`orbit`\|`pan`\|`zoom`), plus for the camera ones `dx_px`/`dy_px` (orbit, pan) or `notches`/`vp_x_px`/`vp_y_px` (zoom, viewport-local pixels) | the named handler action, same entry point as its key/click; the camera actions apply `viewer_session.Input` directly |
| `state` | optional `inject: path` | dump (`<out>/<id>.state.json`) and/or inject a canonical state (§7) |
| `shot` | — | one frame, then write `<out>/<id>.png` + `<out>/<id>.png.shot.json` on the offscreen target (§9) |

Every step may carry `id` (default `step-<NN>`, two digits), `observe` (`["state",
"layout", "pick"]`) and `expect` (below). Observers are written as
`<out>/<id>.state.json`, `<out>/<id>.layout.json` (the measured layout document, the
same shape as `--capture-layout`), `<out>/<id>.pick.json`
(`{schema:"scarpa.view.pick/1", x_px, y_px, hover_item, hover_source, gpu_item_index,
cpu:{...}|null, hover_agree}`). The event log always records every step.

`expect` keys (unknown key → exit 2; the first mismatch → exit 1
`scarpa view for <path>: script step <n> (<id>): <field> expected <want> got <got>`):

- `projection`: `"ortho"` | `"perspective"`
- `camera`: object with any of `target_m`, `yaw_deg`, `pitch_deg`, `distance_m`,
  `ortho_height_m`, `fov_deg` (each compared to the canonical 6-decimal value within
  1e-3)
- `selected`: array of item ids (exact); `selected_count`: integer
- `hover`: `null` or `{"x_px", "y_px"}`; `hover_item`: string or `null`
- `legend`: `"open"` | `"collapsed"`; `window_focused`: bool; `focus_id`: string or `null`
- `clip`: `null` or `{axis: "x"|"y"|"z", position_m: number, keep: "positive"|"negative"}`
  — the canonical state's clip (the view token's cut plane for a cut view, `null`
  for an uncut view; position compared within 1e-3 m)
- `clip_active`: bool — the last painted frame's measured layout `state.clip_active`
  (the host's layout observer; an `expect` on an `event` step reads the layout the
  previous painted frame left — tick after a resize or a state change when the
  check must see the new frame's layout)
- `clip_plane`: string or `null` — the measured layout's `clip.plane` text run
  (e.g. `"clip: x = 6.000 m, keep negative"`), `null` when the run is absent (same
  last-painted-frame rule; when no frame has painted yet the expect fails exit 1
  naming that)
- `pick_item`: string or `null`; `hover_agree`: bool
- `closed`: bool; `frames_used`: integer; `shot_kind`: `"offscreen"`

Always written on success: `<out>/event-log.json`
(`{schema:"scarpa.view.eventlog/1", name, building, view, steps:[{index, id, op, kind,
action, frame, t_ms, detail, ...}]}` — deterministic: `t_ms = frame * frame_ms`, no wall
clock; `action` names what the handler did: `zoom` for a wheel step (its detail says
`(stopped at the zoom limit)` when the zoom-in limit stopped a step that moved,
`(stopped at the zoom-out limit)` for a zoom-out step the zoom-out limit
stopped),
`zoom_at_bound` for a wheel notch absorbed at the zoom-in limit — the camera is
unchanged — `zoom_at_outer_limit` for a wheel notch absorbed at the zoom-out
limit (also unchanged), `wheel_ignored`, `orbit`, `pan`, `fit`, `reset`, `toggle_projection`,
`toggle_legend`, `click`, `hover`, `escape`, `shot`, …), `<out>/state.json` (final canonical state), `<out>/layout.json` (final measured
layout), `<out>/summary.json`
(`{schema:"scarpa.view.script/1", name, building, view, size, dpr, adapter, frame_ms,
frame_budget, frames_used, steps, expects_checked, sync_waits, fence_waits,
picks_requested, picks_resolved, design_hash, final_state_hash, closed}` —
`sync_waits` is the synchronous-readback-wait counter (0 on this path by
construction: the host never blocks on a map; kept so the assertion cannot be
silently dropped), `fence_waits` counts the waited frames (one per scripted
`frame_begin` that waited, i.e. every frame after the first: `frames_used - 1`,
a deterministic number, not a timing quantity)). Two runs of the same
command are byte-identical in every one of these files and every PNG.

## 9. Shot sidecar `scarpa.view.shot/1`

Written beside every shot PNG as `<png>.shot.json`:

```json
{
  "schema": "scarpa.view.shot/1",
  "kind": "presented" | "offscreen" | "native",
  "window_title": "...",
  "window_rect_px": [1600, 1000],
  "dpi_scale": 1,
  "captured_at": "virtual-frame:3",
  "app_build_sha256": "<sha256 of the running executable>",
  "design_hash": "<scene design hash>",
  "state_hash": "<sha256 of the canonical state document>",
  "presented": false,
  "note": "..."
}
```

- Scripted (`--script`): `kind: "offscreen"`, `presented: false`,
  `captured_at: "virtual-frame:<frame>"` (a virtual clock, never a wall-clock time),
  `note` says the pixels are the offscreen target, not a presented swapchain frame.
- Real window, `COPY_SRC` surface: `kind: "presented"`, `presented: true`,
  `captured_at` an RFC 3339 UTC timestamp, `note` says the pixels were copied from the
  acquired swapchain texture before `present()`.
- `native` (an OS screen capture) is reserved for the `scarpa shot` tool and is not
  produced by this pass.

## 10. What the scripted mode does not claim

`--script` drives the same handler and the same renderer, but it is not a pixel
capture of a presented window and does not claim to be (the sidecar says so). Named
differences: no swapchain, no window manager, no OS input queue, no wall-clock time;
the scripted host's frame pacing is a bounded fence wait (the headless analogue of
vsync; the real window is paced by its Fifo swapchain and only waits for the fence
while a pick copy is in flight); font fallback and adapter are the host's
(`--adapter cpu` = WARP, the declared golden adapter). The presented-frame shot (key
`S`) exists only in a real window; a scripted `S` key is logged as `shot_window_only`
and takes no shot. Everything the scripted mode cannot read or set is listed in
docs/phase10-viewer.md §10.3.
