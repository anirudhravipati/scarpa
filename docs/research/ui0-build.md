# UI-0 build report — `scarpa-ui` (native gpui shell + drawing tools)

Date: 2026-12-31. Scope: a walking skeleton of UI-0 in `loop/ui/` wired to the Blood core through
`build/scarpa-loop.exe`, following `docs/paper-loop/ui-plan.md`, `DESIGN.md`, `PRODUCT.md` and
`docs/research/gpui.md`. Nothing outside `loop/ui/` and this report was changed. No oracle or
product-code check was touched.

![dark plan](../../loop/ui/screenshots/ui0-dark-plan.png)

*Tokyonight dark, `examples/architects/scarpa-jointed-threshold.scarpa` (271 confirmed entities):
custom-painted viewport, circle `e129` selected (primary halo, outline, grips), status bar in
AutoCAD order, Properties/Layers/Proposals/Error Inbox, real register chip from `scarpa-loop report`.*

![light drawing and dynamic input](../../loop/ui/screenshots/ui0-light-drawing-dyn.png)

*Catppuccin light, View ribbon, `CIRCLE` tool in progress on `aalto-fan-courtyard.scarpa`: ghost
circle, live dynamic-input boxes, `Nearest · e82` snap marker + name chip, and an Error Inbox row
from a rejected dynamic-input token (status `failed`, Ack, filter counts).*

## Run

```powershell
. .\scripts\env.ps1

# dev
cargo run --offline --manifest-path loop\ui\Cargo.toml -- examples\architects\scarpa-jointed-threshold.scarpa

# release binary (built here: 14,151,168 bytes)
& "$env:CARGO_TARGET_DIR\release\scarpa-ui.exe" examples\architects\scarpa-jointed-threshold.scarpa
```

Flags: `[path.scarpa]` (otherwise a blank A3 plan is created via `import-sensed`), `--theme dark|light`,
`--tab home|insert|annotate|view|output`, `--demo`, `--demo-tool LINE|PLINE|ARC|CIRCLE|ELLIPSE|SPLINE|RECTANG`,
`--smoke <ms>` (open, wait, close, exit 0 — used for every capture here; no window is left behind).
`SCARPA_LOOP_EXE` overrides the core binary; otherwise `build/scarpa-loop.exe` is found in the
repo/worktree ancestors. Fonts are the six unmodified IBM Plex Sans/Mono OFL TTFs + licence copied
from `loop/experiments/gpui-spike/assets/fonts/`. `Cargo.lock` is the spike's lockfile (gpui `=0.3.0`,
gpui_platform `=0.3.0`) with the `scarpa-ui` root package added; builds run `--offline`.

Capture helpers used for evidence live in `loop/ui/capture/` (`screenshot.ps1` posted nothing;
`type-commands.ps1` posted real `WM_CHAR`/`WM_KEYDOWN`; `click-test.ps1` moved the real cursor and
clicked). They are test helpers, not part of the app.

## Module map (`loop/ui/src/`)

| Module | Role |
| --- | --- |
| `main.rs` | args, font registration, key bindings, window (1480×800 logical, min 1080×620), smoke timer, temp cleanup |
| `theme.rs` | Tokyonight dark + Catppuccin light token tables from `DESIGN.md`; fixed `#7C3AED` proposed, marquee hues; ACI-7-like layer-colour adaptation for the dark field (true ink on paper) |
| `model.rs` | `scarpa.plan/1` export parsing (µm → mm), entity shapes, AABB/bounds, hit test, closest point, grips, bulge/arc/ellipse/spline sampling, window/crossing marquee, pairwise intersections, 3-point arc |
| `camera.rs` | f64 world-mm ↔ screen-px camera, cursor-anchored zoom, pan, fit, adaptive grid step (spike camera + tests) |
| `drafting.rs` | running object snaps (endpoint, midpoint, centre, intersection, perpendicular, nearest), Ortho, Polar presets, grid snap, simplified O-snap tracking, dynamic-input point parser/readout |
| `commands.rs` | command table, AutoCAD aliases, autocomplete ranking, help text |
| `core_link.rs` | process-per-action Blood transport: catalog, staged atomic `scarpa.command/1` exec chain, export-json, report parser, render, blank import, plain error/status/affected-id parsing |
| `command_line.rs` | fixed command-line entity: `EntityInputHandler` with UTF-16/IME ranges, prompt, suggestions + Tab, history Up/Down, F2, Enter/Space repeat, Esc, custom focus-step events |
| `viewport.rs` | custom-painted plan viewport (`canvas` + `Window::paint_path`/`paint_quad` + shaped text): layers, proposed ghosts, text, selection/hover, grips, guides, ghosts, marquee, snap markers, crosshair/pickbox, paper sheet |
| `shell.rs` | root `Shell`: state, command interpreter + tool state machines, undo/redo snapshots, Error Inbox, keyboard focus ring, rendering of QAT/ribbon/palettes/status/overlays |

## What works in this slice

**Shell.** Tokyonight dark default; Catppuccin light via the title/status Theme control or `THEME`.
IBM Plex Sans/Mono registered and used. Title/QAT strip: New, Open, Save, Plot, Undo, Redo, document
name + saved/modified/unsaved word, entity counts, Theme, register chip. Ribbon tabs
`Home · Insert · Annotate · View · Output`: Home (Draw/Modify/Layers & Properties), View
(Zoom/Pan, drafting toggles, 15/30/45/90 polar presets, Model/Paper, Theme, Clean Screen) and Output
(Plot SVG, Save, Save As, Copy register line) are wired; Insert and Annotate carry an explicit
"planned for UI-2 / no dead controls" note. No disabled placeholder buttons: Undo/Redo are disabled
only when their stack is empty, and the Home "Accept proposed" control is present only when the plan
actually has PROPOSED entities.

**Viewport.** Exact exported geometry drawn for lines, polylines (including `bulges_mdeg` included-
angle arcs), arcs, circles, ellipses, sampled clamped B-splines, and single-line text. Layer colour,
lineweight (toggleable), linetype dashes, visibility; PROPOSED entities are always the fixed
`#7C3AED` dashed ghost and count only in PROPOSED. Selection = primary halo + primary outline +
grips (square handles, capped for very dense splines); hover = info tint; isolate PROPOSED ghosts
everything else. Wheel zoom is cursor-anchored; middle-drag pans; `PAN`/`P` is a drag tool; fit on
open/tab switch/ZOOM E. Crosshair + pickbox follow the pointer with a millimetre readout in the
status bar (3 dp). Selection supports click (Shift add/remove), window marquee left→right (blue
solid, encloses), crossing marquee right→left (green dashed, touches), typed `SELECT id`,
`SELECT kind:line`, `SELECT layer:walls`, `SELECT all`, and a selection-cycling picker on overlapping
clicks. Model space is the dark/light field with adaptive grid; Paper mode draws the white sheet
(`paper` dimensions from export) with true layer ink and a shadow. `[Model][Paper]` tabs sit at the
bottom-left of the drawing area and are mirrored in the status bar.

**Command line.** Fixed bottom-left above the status bar, command line owns typing focus (primary 2 px
top rule + caret). Prompt with bracketed defaults/options (`CIRCLE ▸ Centre point [0.000,0.000]:`,
`OFFSET ▸ Distance [10.000] mm:`, `TEXT ▸ Height [2.800] mm:`). Autocomplete list with alias and
summary; `Tab` completes the top match; ↑/↓ recall history; `F2` toggles a latest-first history
panel; Enter/Space on an empty line confirms/finishes the active tool or repeats the last command;
Esc clears typed text, then cancels the active tool, then clears selection (and closes pickers/popups)
with nothing left. Echo strip shows the last two lines; the full recent history is in F2. Every
committed edit is a `scarpa.command/1` envelope with actor `{kind:"human", id:"scarpa-ui"}`, executed
against a working copy in a per-process temp folder and swapped in only after all commands succeed.
Supported typed commands and aliases:

`LINE/L`, `PLINE/PL`, `ARC/A` (3-point + `ARC C` centre-start-end), `CIRCLE/C`, `ELLIPSE/EL`,
`SPLINE/SPL`, `RECTANG/REC`, `TEXT/TXT`, `MOVE/M`, `COPY/CO`, `ROTATE/RO`, `ERASE/E`, `TRIM/TR`,
`EXTEND/EX`, `OFFSET/O/F`, `UNDO/U`, `REDO`, `ZOOM/Z`, `PAN/P`, `LAYER/LA` (`list`, `new`, `set`,
`on`, `off`, `lock`, `unlock`), `SELECT/SEL`, `SAVE`, `OPEN`, `NEW`, `PLOT`, `HELP/?`,
`ACCEPT/ACC`, `PROPERTIES/PR`, `THEME`, `GRID`, `SNAP`, `ORTHO`, `POLAR`, `OSNAP`, `OTRACK`, `DYN`,
`LWT`, `CYCLE`, `ISOLATE`, `CLEAN`. (`F` maps to OFFSET here because no FILLET exists in this slice.)
Scripted forms (`LINE 10,10 100,10`, `CIRCLE 60,60 20`, `RECTANG ...`, `OFFSET 5 e7 left`, …) and
interactive tool prompts share the same parsers. A command missing from the core catalog is refused
with a typed "not available in this scarpa-loop build … Nothing was changed" message, never a fake
success.

**Drawing tools.** Pointer-driven Line (chains segments; Enter finishes), Polyline (Enter finishes,
`C` closes), Arc (3-point by default, `C` switches to centre-start-end), Circle (centre-radius),
Ellipse (centre → major-axis endpoint → minor radius), Spline (click control points, Enter/RMB-less
Enter finishes), Rectangle (two corners → closed polyline), Text (position → height `[2.800]` →
string). All show a ghost preview while in progress. Dynamic input near the cursor shows `L` mm
(3 dp) and angle boxes, highlights the length or angle box according to typed input, and accepts
`x,y`, `@dx,dy`, `length<angle`, and a bare `length` along the current base→cursor direction; the
command line remains the typing surface. Ortho (F8, Shift inverts/overrides while held) and Polar
tracking (F10, presets 15/30/45/90, 6° capture, dashed guide) constrain the rubber band. Running
object snaps (F3) find endpoint, midpoint, centre, intersection, perpendicular and nearest, paint
distinct markers and a name chip, and choose by priority then distance. Object-snap tracking (F11)
records acquired snap points and offers dotted vertical/horizontal alignment guides with a snap to
the tracked coordinate. Snap-to-grid (F9) uses the adaptive grid step. Selection-first modify
commands: Move/Copy/Rotate prompt for base and second point/angle (or select objects first and press
Enter), with live ghosts for selected geometry; Erase picks an entity or acts on the selection; Trim
picks cutter then target; Extend picks boundary then target; Offset prompts distance, object and side.
All modify tools commit through the core (`drawing.copy/rotate/extend/offset/trim/erase`).

**Undo/redo.** In-memory snapshots of the working `.scarpa` bytes + model + report + selection; each
edit pushes a named snapshot (`CIRCLE e272`, `MOVE e273, …`, `LAYER walls 29`, `ACCEPT …`) and undo
echoes `UNDO: <name> undone.`; redo echoes `REDO: <name>.`; a new edit clears redo. `Ctrl+Z`/`Ctrl+Y`
plus the QAT buttons (which show disabled state when empty).

**Palettes.** Docked right (288 px), each header collapses, each body scrolls inside a bounded height
so all four headers stay visible:

- **Properties** — no-selection teaching state, multi-selection summary, single-entity fields
  (ID, kind, layer+colour+lineweight+linetype, state word, provenance, kind-specific geometry,
  lengths/diameters tagged `DERIVED` as display-only calculations). PROPOSED shows a purple swatch +
  `PROPOSED — dashed ghost, never issued`. No semantic-label claims.
- **Layers** — all layers from export-json with real swatch, entity count, current marker. Click a
  name to make it current; when the core catalog has `layer.set` (current `build/scarpa-loop.exe`
  has 27 catalog entries including `layer.set`, `drawing.copy/rotate/extend/offset`, `exec-batch`)
  each row has working on/off and lock/unlock buttons; otherwise the palette shows an honest
  read-only note and plain state words instead of dead toggles. Toggling walls off in the real app
  hid the walls layer, updated the report counts and echoed `LAYER: walls turned off (hidden)`.
- **Proposals** — proposed count from the report, ghost legend, read-only list of PROPOSED entities
  (click selects), per-row **Accept** and **Accept all proposed (N)** (one undoable `drawing.accept`
  edit). Empty state points to UI-1 for agent proposal cards. `Reject`/`Edit` are not shown yet.
- **Error Inbox** — every failed command/CLI error and every non-empty core stderr warning becomes a
  row: severity word chip, source, sequence + UTC time, plain message, `status:` word
  (`failed`/`unsupported`/`skipped`/`not claimed`), affected entity ids, and **Ack**. Filter chips
  `All / Errors / Warnings`, **Clear all** after review, empty teaching state, and clicking a row
  with an existing affected id selects and centres it. Errors are never toasts.

**Register chip.** Title and status chips show the real `scarpa-loop report` counts
(`FACTS 0 / DERIVED 399 / ESTIMATES 0 / PROPOSED 0 / not claimed: …`); clicking opens a breakdown
popover with the full register line, not-claimed list, Error Inbox error/warning counts, PROPOSED
count and confirmed/total counts. It refreshes after every edit (e.g. accepting 271 proposed entities
changed the chip to `FACTS 0 · DERIVED 399 · EST 0 · PROP 0`, PROPOSED → confirmed 271).

**Status bar (AutoCAD order).** Coordinates `x, y mm` (3 dp, blank `—, — mm`), Model/Paper,
Grid (F7), Snap (F9), Ortho (F8), Polar (F10 + degree preset), OSNAP (F3), OTracking (F11),
Dynamic Input (F12), Lineweight, Selection Cycling, view scale, Isolate Proposed, register chip,
Theme (workspace control), Clean Screen (Ctrl+0). Toggles show `on`/`off` words plus tint and a 2 px
focus ring when keyboard-focused; the row wraps to a second row at narrower widths. Clean Screen
hides ribbon and palettes leaving the 30 px QAT strip, viewport, Model/Paper tabs, command line and
status bar; the status Clean Screen control stays reachable to turn it back off. Verified by real
click on the status button.

**Files and plot.** `NEW` calls `import-sensed` with an empty `scarpa.sensed/1` document (unclaimed
calibration) and opens a blank A3 plan. `OPEN path`, `SAVE path`, `NEW`, `PLOT [out.svg] [--paper WxH]`
work by typed path (spaces in paths accepted unquoted for SAVE/OPEN/PLOT without `--paper`; `PLOT`
defaults to `<plan-stem>-plot.svg` beside an opened plan, or `<name>-plot.svg` in the working
directory for an unsaved plan). Open QAT uses `cx.prompt_for_paths`, Save (before a path exists) /
Save As uses `cx.prompt_for_new_path`; the native dialogs are wired but were not exercised in the
headless captures — path entry was exercised end-to-end. `PLOT` runs `scarpa-loop render` and echoes
the exact output path.

**Accessibility / keyboard.** The command line is always visibly focused by default (2 px primary
top rule, caret, `Tab: complete / focus ring · F2 history`). Tab on an **empty** line enters a
keyboard focus ring across chrome controls (QAT buttons, Theme, Register, ribbon tabs, status
toggles, Clean Screen, palette headers); the prompt reads
`Keyboard focus ▸ <control> [Enter activates · Tab next · Esc returns]:`, the focused control gets a
2 px primary border/tint, Tab/Shift+Tab step, Enter activates, Esc returns, and typing a command
takes focus back immediately. With text typed, Tab completes the top suggestion instead. F-keys:
F1 Help, F3 OSNAP, F7 Grid, F8 Ortho, F9 Snap, F10 Polar, F11 OTracking, F12 Dynamic Input; Ctrl+Z
Undo, Ctrl+Y/Ctrl+Shift+Z Redo, Ctrl+S Save, Ctrl+O Open, Ctrl+N New, Ctrl+P Plot, Ctrl+E Zoom
Extents, Ctrl+0 Clean Screen. Controls carry AccessKit `Role::Button`, `aria_label`, `tab_stop`;
state is never colour-only (words `on/off`, `saved/modified/unsaved`, `failed/unsupported`, severity
words, `PROPOSED`/`issued`, `CURRENT`, marquee words, snap names). Focus is visible; attention
colour is reserved for primary actions/selection and violet for PROPOSED. Motion: no decorative
animation was added in this slice (hover/press are immediate; the 150–200 ms budget is respected by
omission; there is no load choreography).

## Measured (this machine, same rig as `docs/research/gpui.md`; release

binary in `$env:CARGO_TARGET_DIR\release\scarpa-ui.exe`, 14,151,168 bytes)

| Measure | Result |
| --- | --- |
| `cargo test --offline` (debug, first full run) | **41 tests, all pass** in ~23–25 s (two simulated-window suites dominate; pure tests run in ~0.01 s) |
| `cargo build --offline` (debug, incremental single-file) | ~12–15 s |
| `cargo build --offline --release` | **67.3 s** cold (release profile/deps, shared target dir); **50.5–51.1 s** per one-file edit (`lto = "thin"`, `codegen-units = 1`) |
| Release `--smoke 700`, 3 runs, 271-entity example | boot + catalog + open + export + report **141–159 ms**; **first frame 328–340 ms** from process start; window-open callback **386–405 ms**; exit 0, no window left |
| Font registration | `IBM Plex Mono`, `IBM Plex Sans` reported by `all_font_names()` |
| Plan loading | 271 entities (1.3 MB export-json for larger examples not used here; typical architect example export ~77 KB) |

The viewport paints 271 entities at fit comfortably; no 10⁵–10⁶-entity frame-budget benchmark was
run (deferred to UI-3), and no GPU timing hooks are claimed. `transcript`: 9-entity blank plan via
real posted typing created line/circle/rectangle/polyline/spline/ellipse/arc/text + copy/rotate/move
through Blood; a 271-entity `import-sensed` plan was opened, proposed ghosts shown, and **Accept
proposed (271)** clicked with real mouse events to confirm all.

## Tests

`cargo test --offline --manifest-path loop\ui\Cargo.toml` → **41 passed, 0 failed**.

Pure logic (39 tests):

- `camera`: 6 (round-trip at large coordinates, y-up, cursor-anchored zoom, clamp, fit, pan).
- `commands`: 4 (all decided aliases including `PL`=PLINE, `P`=PAN, `F`=OFFSET, `PR`=PROPERTIES;
  alias uniqueness; completion ranking; help).
- `model`: 9 (export JSON parse/bounds/bad schema/unknown kind refusal, bulge arc flattening,
  spline endpoint/closed/degree-1 sampling, hit test incl. hidden layer + arc sweep + text,
  window-vs-crossing marquee, select by kind/layer/id, 3-point arc winding, line-line/line-circle
  intersections).
- `drafting`: 8 (snap candidates for all six kinds + hidden-layer exclusion; intersections and
  circle snap; ortho; all four polar presets/tolerance/projection; full cursor pipeline precedence;
  tracking alignment; dynamic-input point forms `x,y`, `@dx,dy`, `length<angle`, bare length;
  dynamic readout/highlight).
- `core_link`: 5 (report parse with counts/layers/register, proposed/empty not-claimed report,
  error-prefix stripping + status words, affected-id extraction, core binary lookup).
- `theme`: 3 (committed tokens, hex/theme parsing, dark ACI-7 adaptation vs true paper ink).
- `viewport`: 2 (linetype dash patterns, pen weights).
- `command_line`: 2 (single-line flattening of CRLF/tabs, key binding registration).

Simulated-window `#[gpui::test]` suites (2, real `TestAppContext` + `VisualTestContext`, no desktop
window):

1. **`typed_commands_edit_through_blood_and_undo`** (24 s) drives the command line with
   `simulate_input`/`simulate_keystrokes`: opens the 271-entity Scarpa example through the real
   `build/scarpa-loop.exe`; `CIRCLE 200,150 10` adds `e272`; `U`/`REDO` with named echo; unknown
   command lands in the Error Inbox as `failed` without changing the plan; `SELECT kind:circle`
   (26), `COPY 20,0` (26 copies), `ROTATE 90`, `MOVE 0,5`; `OFFSET 5 e272 left` (r=15) and
   `OFFSET 2 e272 right` (r=8); `ERASE` + undo; `LAYER NEW drafting #7AA2F7 0.35 dashed`,
   current-layer drawing, `LAYER SET drafting color=#FF9E64 visible=false locked=true`, locked-layer
   edit refused and logged in the Inbox, `LAYER ON`/`UNLOCK`; interactive `LINE` chain + Enter,
   interactive `CIRCLE`, interactive `TEXT` height/string; `SAVE`/`PLOT`/`NEW`/`OPEN` with paths
   containing spaces; F8/F7 shortcut dispatch; `TRIM` and `EXTEND` through the envelope; Esc
   cancels the active tool and clears selection; Tab enters the keyboard focus ring and moves;
   prompt text updates; Esc returns; typing `pl` + Tab completes `PLINE `.
2. **`pointer_drawing_snaps_polar_and_marquee`** (11.5 s) drives real viewport pointer events:
   blank plan; `LINE` by click-move-click commits a line through Blood with ghost preview; second
   `LINE` near an endpoint acquires `Endpoint` snap (10 px radius) and clicking near the far endpoint
   commits an overlapping duplicate `e2`; F8 Ortho constrains the rubber band; F10 Polar at 45°
   pulls the cursor onto the 45° ray and sets `polar_guide`; clicking the overlapped line opens the
   selection-cycling picker with `e1` + `e2` (Esc closes); `CYCLE OFF` picks topmost `e2` directly;
   window marquee cutting the lines selects nothing (`window — encloses`), crossing marquee
   right→left selects both (`crossing — touches`), enclosing window selects both; Esc clears;
   middle-drag pan moves the camera by the exact screen delta; UI action hub checks tab switch,
   theme toggle, grid toggle, zoom-in, Clean Screen on/off, SelectEntity, Error Inbox row click
   highlights `e1`, and Ack removes the row.

Real-message evidence (scripts in `loop/ui/capture/`, run against the app window, screenshots
inspected and then removed except the two final ones): posted `WM_CHAR` sequence created 9 entities
(line, circle, rectangle, polyline, spline, ellipse, arc, text, copied/rotated/moved circle), selected
`kind:circle`, produced an Error Inbox row and opened history; real clicks switched the View tab,
toggled OSNAP, switched Tokyonight ↔ Catppuccin, collapsed Properties, turned layer `walls` off via
`layer.set`, opened the register popover, toggled Isolate Proposed, switched Model → Paper, entered
Clean Screen, and accepted 271 proposed entities. Keyboard Tab focus ring was exercised through
posted `WM_KEYDOWN` tab events (Plot focused with 2 px ring + prompt text).

## Honest gaps / deferred to the follow-up slice

- **Ribbon depth.** Insert and Annotate tabs are honest notes, not tools (blocks/xrefs/underlays,
  dimensions/leaders/hatches are UI-2 per plan). Output has SVG plot via `render`; PDF/DXF export,
  plot-style tables, a plot dialog, sheet layouts and `+` layout tabs are UI-2. PLOT default path is
  a convenience for this slice, not a final plot workflow.
- **Proposals.** Agent proposal cards (actor chip, before/after, register delta, ghost toggle,
  Reject, Edit) are UI-1. This slice lists PROPOSED entities from the plan and offers Accept one /
  Accept all (undoable). Accepting all clears selection so confirmed geometry is not buried under
  grips. Read-only list is capped at 14 rows + `… N more`; the palette body scrolls.
- **Grips.** Grips are display handles only (no grip stretch/move/rotate/scale/mirror editing).
  Editing goes through the typed modify commands and the tools.
- **Text rendering.** Drawing text is painted with GPUI shaping at a world-scaled font size (a
  display approximation; 0°/180° horizontal, 90°/270° stacked glyphs, arbitrary rotations drawn
  horizontally). Blood remains the metric authority; rotated/scaled plot-parity text is future work
  (see `docs/research/gpui.md`). Ellipses and splines are display-sampled polylines; snap
  intersections involving ellipse/spline use flattened segments. Commit geometry is always exact in
  Blood. Bulge polylines are flattened for display.
- **Pan modifiers.** Middle-drag and the `PAN`/`P` drag tool work; Space-drag pan is not implemented
  because Space on an empty command line is AutoCAD's Enter/repeat and Space inside arguments must
  stay typeable. Pan while a draw tool is active works via middle-drag.
- **Drafting aids.** Running object snaps are all-or-nothing behind OSNAP (no per-snap settings
  dialog / right-click settings sheet). Object-snap tracking is the simplified acquired-point
  alignment described above (not full AutoCAD multi-point tracking with intersection acquisition).
  F9 grid snap uses the adaptive grid spacing. Dynamic-input boxes are live readouts and highlight
  length/angle while typing, but typing stays in the command line (no in-canvas field focus or
  Tab-jump between length and angle boxes). Ortho Shift override was verified in unit/code path, not
  by a real held-Shift capture. Perpendicular snap needs a base point (active draw/modify base); it
  is not offered for a cold first click.
- **Layers.** Current-layer + visibility/lock toggles use `layer.set` when present in the core
  catalog. Creating a layer is typed (`LAYER NEW name [color] [lineweight] [linetype]`); there is no
  new-layer form in the palette and no layer rename/delete. Linetype editing is via `LAYER SET`.
- **Selection.** Window/crossing marquee is idle-only; `SelectForModify` (selecting objects after
  starting MOVE/COPY/ROTATE with nothing selected) uses click pick + typed selectors, not marquee.
  The selection-cycling picker is covered by simulated pointer data and rendered from the same
  action closures as other buttons, but a row click was not driven by a real mouse capture. Locked
  layers allow hover/pick and the backend refusal lands in the Error Inbox.
- **Command line.** IME composition is implemented in the input handler (`replace_and_mark_text_in_range`
  underlines marked text) but no real IME session was available. Mouse text selection/drag-select and
  click-to-position caret are not implemented (keyboard editing, Ctrl+A, Ctrl+V paste path, Home/End
  are). Command history is session-only. Scripted typed arguments for every modify tool are
  supported (`TRIM target cutter pick`, `EXTEND id boundary pick`, `OFFSET dist id side`), but
  scripted bulged polylines (`PLINE` with `bulges_mdeg`) are not exposed by a typed syntax yet —
  interactive PLINE draws straight segments and closes with `C`; bulge data from imports/exports
  renders and hits correctly.
- **Error Inbox.** In-memory for the session (cleared on OPEN/NEW); no copy/export report, no
  persistence across restart, no linking of CLI warnings with no entity. Unknown-command failures
  use status `failed`; `unsupported` is reserved for missing/unsupported backend capability,
  `skipped`/`not claimed` come from message text. `app.errors.list` (agent query) is not exposed by
  the core yet.
- **Native dialogs / OS integration.** Open/Save As file dialogs are wired through gpui
  `prompt_for_paths`/`prompt_for_new_path` but were not exercised in captures (path entry was). The
  Copy register line button writes via gpui clipboard; not verified against an external clipboard
  reader. There is no unsaved-changes quit confirmation yet; the window owns a native OS title bar
  (no custom chrome/drag region). No custom app icon.
- **Accessibility.** AccessKit roles/labels/tab stops and the custom focus ring/keyboard shortcuts
  are in place, and focus is visible; Narrator/UIA focus tracking was not tested (the OS focus handle
  stays on the command line while the custom ring moves — screen-reader focus would not follow the
  ring until real per-control focus handles are added). Contrast follows the committed
  Tokyonight/Catppuccin tokens; light-theme primary is used for tint/border and text switches to ink
  for contrast. No reduced-motion switch is needed yet because no transitions/animations are used.
- **Fonts/symbols.** IBM Plex Sans/Mono only (OFL licence copied). Noto Sans Math/CJK fallback fonts
  are not bundled yet. Icons are words plus simple drawn primitives/Unicode marks (`–`/`+`, `∠`,
  `·`); a Phosphor/custom CAD glyph set is not integrated.
- **Scale/perf.** No display-list tile cache; each frame rebuilds GPUI paths and text shaping for
  visible entities (fine for the 271-entity example; 10⁵+ budgets and frame-time bench are UI-3).
  Process-per-action round trips are ~tens of ms per edit; the `CoreClient` surface is isolated in
  `core_link.rs` so a long-lived child or C ABI can replace it.
- **Backend drift.** The catalog is read at startup; missing commands produce a typed refusal + Error
  Inbox row even if an older `build/scarpa-loop.exe` lacks `layer.set` or the new modify commands.
  This fallback path is unit-tested at message/status level, not end-to-end against an old binary.
  (The current core catalog has 27 entries and all commands this UI dispatches are present.)
- **Other platforms.** Windows-only captures; gpui code is mostly platform-neutral but only Windows
  11 was built/run.
