# UI-0 build report — `scarpa-ui` (native gpui shell + drawing tools)

Date: 2027-01-01 (Review 003 follow-up in commit `4279029`; Review 004 follow-up in `d8c0935`;
schema-10 model-space/sheets UI-0.1 follow-up; speech Preferences follow-up applied; Review 008b
UI Preferences follow-up applied; independent relay/prefs contract-pod follow-up applied; Start
state/examples gallery + installation portability follow-up applied; OS-native titlebar / dynamic
window title / Linux CSD fallback follow-up applied; first-launch boot-ok marker (Review 010 P1-3)
and Windows native titlebar DWM theming follow-up applied). Scope: UI-0 in `loop/ui/`
wired to the Blood core through
`build/scarpa-loop.exe`, following `docs/paper-loop/ui-plan.md`, `DESIGN.md`, `PRODUCT.md`,
`docs/research/gpui.md`, `docs/paper-loop/schema10-modelspace-sheets.md`,
`docs/paper-loop/speech.md` ("Model choice + download from Preferences"),
`docs/paper-loop/start-state.md`, `docs/paper-loop/install-update.md` (UI portability sections) and
the findings in `docs/paper-loop/reviews/review-003-ui0-and-flatten.md`,
`docs/paper-loop/reviews/review-004-ui0-fixes.md` and the UI-side Preferences items of
`docs/paper-loop/reviews/review-008b-relay-phone-ui-prefs.md`. `DESIGN.md` was updated with the
contrast-corrected tokens in commit `4279029`; the Review 004, schema-10, speech Preferences,
Review 008b UI and Start-state/portability follow-ups changed only `loop/ui/`,
`examples/gallery.json` (new source-of-truth gallery manifest), `loop/ui/screenshots/` and this
report. No oracle or product-code check was touched; `loop/relay`, `loop/speech`, `loop/agent`,
`loop/bridge` and the other crates were left to their own owners.

**Skills:** `impeccable` and `emil-design-eng` were loaded and followed for this work.
`impeccable context` was run at the start of UI-0 and `reference/craft-floor.md` and
`reference/operate.md` were read. Guidance that changed the build:

- **impeccable (Operate mode):** familiarity is the feature and the drawing is the hero — AutoCAD
  anatomy is copied (title/QAT, tabs, ribbon panels, docked palettes, bottom-left command line,
  status bar order) with restrained chrome, no cards/hero/gradients/neon. No dead buttons: Insert
  and Annotate show honest "UI-2" notes, "Accept proposed" exists only when PROPOSED entities exist.
  Honesty surfaces stay visible and plain-worded (full register wording, Error Inbox as rows not
  toasts, `DERIVED`/`PROPOSED`/`not claimed` labels, current layer/lock words). Empty states teach.
  Craft-floor checks drove the contrast-corrected tokens, visible focus ring, reviewable inline
  confirmation instead of a modal-first flow, and error copy that names the problem and recovery.
- **emil-design-eng:** keyboard/pointer shell controls are used hundreds of times a day, so no
  animation was added to them — hover/press/active/hover feedback is immediate and colour/border
  based, with no transition over 200 ms (the 150–200 ms budget is respected by omission rather than
  decorative motion). Press feedback uses a darker press fill (`active`), not scale tricks. The
  inline unsaved-changes strip is the one authored interruption moment and is static (no entrance
  choreography). Disabled controls lose their tab stop and say "unavailable" in their accessible
  name. `animate` / `animation-performance` were not loaded because this slice introduces no motion.

![dark plan](../../loop/ui/screenshots/ui0-dark-plan.png)

*Tokyonight dark, `examples/architects/scarpa-jointed-threshold.scarpa` (271 confirmed entities):
custom-painted viewport, circle `e129` selected (primary halo, outline, grips), full register wording
in title and status chips, Properties/Layers/Proposals/Error Inbox, status bar in AutoCAD order.*

![light drawing and dynamic input](../../loop/ui/screenshots/ui0-light-drawing-dyn.png)

*Catppuccin light, View ribbon, `CIRCLE` tool in progress on `aalto-fan-courtyard.scarpa`: ghost
circle, live dynamic-input boxes, `Nearest · e82` snap marker + name chip, and a complete Error Inbox
row from a rejected dynamic-input token (`status: failed`, Ack, filter counts).*

![dark curves fixture](../../loop/ui/screenshots/ui0-dark-curves.png)

*`loop/ui/examples/ui0-curves.scarpa`: committed UI fixture with closed/open bulged polylines, a
full ellipse, a 270° elliptical arc, open and closed cubic B-splines, and labels. Selected closed
bulged polyline shows halo, outline and grips; layers `curves`/`profiles` keep their own colours and
lineweights.*

![schema-10 model space](../../loop/ui/screenshots/ui0-model-sheet-model.png)

*Schema-10 example `loop/ui/examples/ui0-model-sheet.scarpa` (generated with the schema-10 Blood CLI),
Model tab: true-size 15.0 × 9.0 m building on the Model canvas, `[Model][Layout1][A102][+]` space
tabs with Model active, status Model active and `View 1:1`; circle `e5` selected with halo, outline
and grips; Properties shows `Space: Model space`; Layers counts include model + sheet paper entities
(walls 6, sheet 9, notes 2).*

![schema-10 sheet Layout1 at 1:100](../../loop/ui/screenshots/ui0-sheet-layout1-100.png)

*Same example, Layout1 tab: white A3 paper sheet with the 1:100 viewport composing model space
(model text scaled to 3/2.5 mm on paper), paper-space titleblock + notes on top, `[Model][Layout1]
[A102][+]` with Layout1 active, status Paper active and `View 1:100`. Viewport rectangles/frames are
not drawn (plot-faithful), matching `scarpa-loop render`.*

![schema-10 Output ribbon sheets](../../loop/ui/screenshots/ui0-sheet-output-ribbon.png)

*Output ribbon on a sheet tab: `SHEETS · SPACES` group lists Model + sheet tabs (up to 3, with
`+N more` note) and `+ New sheet`; the note names what is still deferred (viewport edit UI, sheet
dialogs, PDF/DXF, plot styles).*

![schema-10 tab strip overflow](../../loop/ui/screenshots/ui0-sheet-tabs-overflow.png)

*Tab strip overflow (Review 006 P2-3): `loop/ui/examples/ui0-tabs-overflow.scarpa` (the schema-10
example plus 5 empty `sheet.create` sheets, 1389 B) with `--sheet S205`. Tabs live in a horizontal
scroll container with wheel scrolling, explicit `‹` / `›` buttons when >3 sheets, and the active
`S205` tab auto-scrolled into view so the trailing `[+]` stays visible and reachable; the right
pointer hint is capped at 420 px.*

![Preferences speech models](../../loop/ui/screenshots/ui0-preferences-speech.png)

*Preferences (non-modal overlay anchored right over the drawing/palettes, leaving the space tabs,
command dock and status fully visible) with the mock `scarpa-speech` CLI (`SCARPA_SPEECH_EXE`,
`loop/ui/capture/mock-speech/`). Appearance has the working Tokyonight dark / Catppuccin light
toggle; Speech recognition shows the selected/active status line first (green here because the
selected parakeet model is installed and `models status` agrees), then lists the catalog with
name, id, engine, languages, STREAMING / PUNCTUATION chips, size, licence/attribution/links,
installed path, status chips (RECOMMENDED / ACTIVE / MISSING), and only the actions that apply
(Remove for the already-active row; Set active would appear only when installed+selected+CLI do
not agree). The footer reminds that the panel scrolls to Voice output, Storage and Agent & relay.
The header shows the real `scarpa.settings/1` path
(`C:\Users\ravip\AppData\Roaming\Scarpa\settings.json`).*

![Preferences download progress](../../loop/ui/screenshots/ui0-preferences-progress.png)

*Download progress in Preferences (mock `models download qwen3-asr-0.6b --json-progress`, panel
scrolled with the capture helper's wheel commands so the action area is visible): status chip
DOWNLOADING, progress bar, `833.0 MB / 1.19 GB · 70%`, stage `downloading`, one-time-download
note, and the 44 px-high `Cancel download` control. While the job runs, conflicting model actions
are rendered disabled with an accessible “unavailable” state (the parakeet Remove button is
muted; Whisper's Set active/Remove are likewise disabled below the fold). Cancel runs on a
background worker: it asks `scarpa-speech models cancel` for the marker, waits up to 600 ms for a
clean exit, then kills/reaps the child and removes the job; the UI thread never waits on the
child mutex or subprocess. The active job stays visible/cancellable even if Refresh status fails.
No auto-activation: the downloaded model still needs Set active.*

![Preferences with real scarpa-speech CLI](../../loop/ui/screenshots/ui0-preferences-real-cli.png)

*Same Preferences surface using the real `CARGO_TARGET_DIR/release/scarpa-speech.exe` (no
`SCARPA_SPEECH_EXE` override) with settings selecting `parakeet-unified-en-0.6b`, which is not
installed on this machine: the selected/active line is a warning (“Selected model unavailable …
no fallback model is used”), the warning strip repeats the reason, the row is `MISSING` (never
green ACTIVE), and Download stays available. The live 10-model catalog renders with real
`installed_path`/`attribution`/`licence_url`/source fields; `info` supplies the TTS status
(Windows SAPI/OneCore voice list parsed). Models were not downloaded in this capture (catalog
rows show raw licence/attribution/source text wrapped/clipped inside the panel).*

![Start state — dark](../../loop/ui/screenshots/home-dark.png)

*Start/Home state (no-arg launch or `--home`) in Tokyonight dark: no plan open, no plan
buffer/working temp file, no title entity counts; QAT Save/Plot/Undo/Redo, ribbon tools, view
tabs and status plan toggles are disabled with honest “unavailable” labels; New plan + Open path
field + Recent plans + the nine-card Examples gallery (six architect studies with the honesty
note, three UI-0 examples) are shown; Error Inbox docked right; command line prompt “Start ▸ NEW,
OPEN <path>, or pick an example”. All nine cards and the honesty note fit the default window.*

![Start state — light](../../loop/ui/screenshots/home-light.png)

*Same Start state in Catppuccin light (contrast tokens unchanged; disabled controls muted,
available chips/buttons retain contrast).*

## Run

```powershell
. .\scripts\env.ps1

# dev
cargo run --offline --manifest-path loop\ui\Cargo.toml -- examples\architects\scarpa-jointed-threshold.scarpa

# release binary (built here: 15,807,488 bytes)
& "$env:CARGO_TARGET_DIR\release\scarpa-ui.exe" examples\architects\scarpa-jointed-threshold.scarpa

# Start/Home state (no plan; also the no-argument launch default)
& "$env:CARGO_TARGET_DIR\release\scarpa-ui.exe" --home

# version
& "$env:CARGO_TARGET_DIR\release\scarpa-ui.exe" --version

# Preferences (settings / speech models / voice / storage)
& "$env:CARGO_TARGET_DIR\release\scarpa-ui.exe" --preferences

# curves fixture
& "$env:CARGO_TARGET_DIR\release\scarpa-ui.exe" loop\ui\examples\ui0-curves.scarpa

# schema-10 model space + 1:100 sheet with paper titleblock (Model tab / Layout1 tab)
& "$env:CARGO_TARGET_DIR\release\scarpa-ui.exe" loop\ui\examples\ui0-model-sheet.scarpa
& "$env:CARGO_TARGET_DIR\release\scarpa-ui.exe" loop\ui\examples\ui0-model-sheet.scarpa --sheet layout1
```

Flags: `[path.scarpa]` (a path opens that plan directly; **no path launches the Start/Home state**
with no plan buffer or working-copy temp file), `--home` (force Start/Home even when a path is
given; capture/smoke helper), `--theme dark|light` (overrides the saved theme for this launch
without rewriting it), `--tab home|insert|annotate|view|output`, `--sheet <id|name>` (open on a
sheet/layout tab instead of Model; capture helper; refused in Start), `--preferences`
(`--prefs`: open Preferences at startup; capture helper), `--demo`,
`--demo-tool LINE|PLINE|ARC|CIRCLE|ELLIPSE|SPLINE|RECTANG`, `--smoke <ms>` (open, wait, close,
exit 0 — works from Start with no plan; smoke mode is non-interactive and its timed close skips
the unsaved-changes guard), `--version`/`-V` (prints `scarpa-ui <version> (<target-triple>)`; build
script reads repo-root `VERSION` when present, else Cargo package version; currently
`scarpa-ui 0.1.0 (x86_64-pc-windows-msvc)`), `--help`. Environment: `SCARPA_LOOP_EXE` (core
binary), `SCARPA_SETTINGS_PATH` (override settings file), `SCARPA_SPEECH_EXE` (override
`scarpa-speech`; used by tests and the mock capture CLI), `SCARPA_MODEL_DIR` (models folder when
settings `models_dir` is unset), `SCARPA_EXAMPLES_DIR` (test/capture override for an installed
examples directory). Capture-only mock speech assets live in `loop/ui/capture/mock-speech/`
(`scarpa-speech.cmd`, catalog/status/info/progress JSON); `SCARPA_MOCK_STATE` points its
marker/flag files at a temp folder. `capture/type-commands.ps1` also accepts `<WHEELUP>` /
`<WHEELDOWN>` (wheel over the right-hand panel) so the scrolled Preferences progress capture is
reproducible: `PREFERENCES`, six `<TAB>`s, `<ENTER>`, `<WHEELDOWN>`, `<WHEELDOWN>` with `slow.flag`
set in `SCARPA_MOCK_STATE`. `SCARPA_LOOP_EXE` overrides the core binary; otherwise the platform exe
name (`scarpa-loop` + platform suffix) is resolved beside `scarpa-ui`, macOS `Resources`, then
repo `build/`/root ancestors. Fonts are the six unmodified IBM Plex Sans/Mono OFL TTFs + licence
copied from `loop/experiments/gpui-spike/assets/fonts/`.
`Cargo.lock` is the spike's lockfile (gpui `=0.3.0`, gpui_platform `=0.3.0`) with the `scarpa-ui`
root package added; builds run `--offline`. Capture helpers used for evidence live in
`loop/ui/capture/` (`screenshot.ps1`, `type-commands.ps1` posting real `WM_CHAR`/`WM_KEYDOWN`,
`click-test.ps1` moving the real cursor) — test helpers, not part of the app.

## Module map (`loop/ui/src/`)

| Module | Role |
| --- | --- |
| `main.rs` | args (`--home`, `--version`/`-V` via `parse_args_from` pure helper), font registration, key bindings, window (1480×800 logical, min 1080×620; explicit opaque native `TitlebarOptions { appears_transparent: false }` + `window_decorations: Some(WindowDecorations::Server)`), startup snapshot of the updater data dir (`platform::resolve_update_data_dir`, passed as `ShellOptions.update_data_dir`), `on_window_should_close` guard, smoke timer, temp cleanup |
| `build.rs` | emits `SCARPA_VERSION` (repo-root `VERSION` when present, else Cargo package version) and `SCARPA_TARGET` (`TARGET` triple) for `--version` |
| `platform.rs` | cross-platform paths (`Platform::{Windows,MacOs,Linux}` settings/models/updates dirs + env overrides; `CURRENT`), `resolve_update_data_dir` (non-empty `SCARPA_UPDATE_DATA_DIR` → Windows `%LOCALAPPDATA%\Scarpa\updates` / `%USERPROFILE%\AppData\Local\Scarpa\updates`, macOS `~/Library/Application Support/Scarpa/updates`, Linux `$XDG_DATA_HOME/scarpa/updates` / `~/.local/share/scarpa/updates`; `None` when indeterminate), `boot_ok_json(version, at)` (`scarpa.update.boot-ok/1` exact compact JSON), `format_utc_iso8601`/`now_utc_iso8601`, platform exe suffix/file names (no hard-coded `.exe`), binary discovery (env override → beside exe → macOS `../Resources` → repo `build/`/root dev fallback), folder-open programs (`explorer.exe` / `open` / `xdg-open`) with pure tests for all three platforms |
| `gallery.rs` | `scarpa.gallery/1` parse/validate (BOM-tolerant, `file`/`source_path`/`title`/`subtitle`/`description`/`badge`/`honesty`), installed-bundle vs repo-checkout discovery (`<exe>/examples`, macOS `../Resources/examples`, ancestors with `examples/gallery.json`), honest raw `*.scarpa` fallback with typed warning when manifest missing/corrupt, resolved path helper |
| `path_input.rs` | Start-state Open path text field entity (`EntityInputHandler`, UTF-16/IME ranges, selection, cursor, clipboard, Enter submit/Esc cancel events) |
| `theme.rs` | Tokyonight dark + Catppuccin light token tables, contrast-corrected text/focus/proposed tokens, fixed `PAPER_INK`, `contrast_ratio` + WCAG tests |
| `model.rs` | `scarpa.plan/1` export parsing (µm → mm) including schema-10 `sheets`/`viewports`/paper entities (schema-9 export without `sheets` synthesises `layout1`/`vp1` full-page 1:1), model + paper entity spaces, `Viewport::model_to_paper`/`paper_to_model`/`transform_entity`/`paper_rect`, `clip_segment_to_rect`/`clip_polyline_to_rect`, AABB/bounds, space-aware hit/marquee, closest point, raw + capped display grips, bulge/arc sampling, adaptive ellipse/spline flattening, pairwise intersections, 3-point arc |
| `camera.rs` | f64 world-mm ↔ screen-px camera, cursor-anchored zoom, pan, fit, adaptive grid step |
| `drafting.rs` | space-aware running object snaps (endpoint, midpoint, centre, intersection, perpendicular, nearest) on the active space's entities, Ortho, Polar presets, grid snap, simplified O-snap tracking, dynamic-input point parser/readout |
| `commands.rs` | command table, AutoCAD aliases, autocomplete ranking, help text (SPLINE/TEXT wording corrected); `SHEET/SH` and `VPORT/VP`; `HOME` command |
| `core_link.rs` | process-per-action Blood transport: catalog, staged atomic `scarpa.command/1` exec chain, export-json, report parser (tolerates schema-10 `sheets`/`sheet` report lines; aggregate counts stay report-sourced), blank import, plain error/status/affected-id parsing, full register chip wording; platform-aware `locate_core` via `platform::resolve_binary` |
| `prefs.rs` | `scarpa.settings/1` load/parse/atomic save (theme, speech model/language/cleanup/vocabulary note, voice enabled/engine/voice_id, optional models_dir, optional `recent_plans` max 8/1,024 chars/deduped; no secrets; BOM-tolerant; 64 KiB file/8,192-char note/1,024-char field caps), platform path resolution via `platform`, non-fatal recent warnings, `scarpa-speech` locator (`SCARPA_SPEECH_EXE`, beside platform exe, `CARGO_TARGET_DIR/release`, target/build ancestors with platform suffix), `models list/status --json` parsing (contract labels + real CLI `installed_path`/`attribution`/`licence_url`/top-level active/`disk_used_bytes`, `file_present`, status `active_path`/`active_problem`/`installed[].file_present`/recorded `size_bytes`), `info` text/JSON TTS parsing, JSON-line download progress parser, spawn/cancel/kill download child, active/selected model helpers (usable = installed + file_present; status-snapshot reconciliation; warnings), storage summary/byte formatting |
| `command_line.rs` | fixed command-line entity: AccessKit TextInput wrapper, `EntityInputHandler` with UTF-16/IME ranges, prompt, suggestions + Tab, history Up/Down, F2, Enter/Space repeat, Esc, custom focus-step events |
| `viewport.rs` | custom-painted viewport (`canvas` + `paint_path`/`paint_quad` + shaped text): layers, proposed ghosts, text, selection/hover, capped grips, guides, ghosts, marquee, snap markers, crosshair/pickbox, zoom-aware adaptive flattening; schema-10 sheet composition (paper page, each viewport's model entities transformed + culled + clipped with GPUI `ContentMask`, then paper entities on top; no viewport frames) |
| `shell.rs` | root `Shell`: `active_space` (`Model`/`Sheet(i)`), real `[Model][sheet…][+]` tabs, `SHEET`/`VPORT` command handlers, `sheet_id` injection for sheet-tab drawing, per-space pick/hover/marquee/snap/preview, active-space View scale (1:N viewport / 1:1), command interpreter + tool state machines, atomic file helpers, `write_boot_ok_marker` (create dirs + atomic temp-sibling replace), candidate-validated OPEN, undo/redo snapshots (bytes/model/report/selection/current_layer), clean-bytes dirty baseline, unsaved-changes confirm strip + quit guard, Error Inbox, keyboard focus ring, rendering; Start/Home state (no plan buffer/working file; New plan, Open path field + Open button, recent plans + Clear recent, examples gallery cards; plan controls disabled, plan commands/home shortcuts refused typed, `HOME` command with unsaved-confirm; held example working copy with guarded Save-As); first-frame `Window::on_next_frame` scheduling of `<data-dir>/boot-ok.json` once per process (best-effort non-fatal), skipped silently when `ShellOptions.update_data_dir` is `None`; dynamic native window title (`native_window_title`: `Scarpa`, `Scarpa — <plan>`, `… *` dirty) pushed via `window.set_window_title` on change; native titlebar chrome applied on first render and every theme change (`window_chrome::native_chrome`/`apply_native_chrome`); Linux CSD fallback titlebar rendered only when `window.window_decorations() == Decorations::Client` (drag region + `start_window_move`/`titlebar_double_click`, min/max/close `WindowControlArea` controls); Preferences overlay (status-bar Preferences button / `PREFERENCES`/`PREF` / Ctrl+, / `--preferences`), settings persistence wiring, speech catalog/download/cancel/remove/set-active actions, download job tokens/progress, voice/storage sections |
| `window_chrome.rs` | native titlebar theming: pure `colorref(rgb)` (`0x00BBGGRR`), `NativeChrome { dark, caption, text, border }`, `native_chrome(theme)` mapping theme tokens (dark Tokyonight `chrome`/`ink`/`border`; light Catppuccin `chrome`/`ink`/`border`), `apply_native_chrome(window, chrome)` (`cfg(windows)` inline `dwmapi` `DwmSetWindowAttribute` `DWMWA_USE_IMMERSIVE_DARK_MODE` 20 with 19 fallback + `DWMWA_CAPTION_COLOR` 35 / `DWMWA_TEXT_COLOR` 36 / `DWMWA_BORDER_COLOR` 34 + `SetWindowPos` `SWP_FRAMECHANGED`; no-op on macOS/Linux/best-effort on failure) with pure unit tests |

## Review 003 fixes

### P1 data safety (blocking, fixed)

- **P1-1 Failed OPEN no longer poisons the working copy.** `open_plan_path` stages the source into
  `open-candidate-<n>.scarpa` in the UI temp folder, validates it fully (`export-json` → JSON parse
  into `PlanModel` → `report`) while the live working copy is untouched, then atomically replaces
  the working copy and only afterwards adopts the plan/report/doc path/clean baseline. Any failure
  (missing file, non-plan text, corrupt SCMB bytes, parse/report error) deletes the candidate and
  reports an `OPEN` row in the Error Inbox; plan, working bytes, doc path, dirty state, undo/redo
  stacks, selection and current layer remain exactly as before. Regression test:
  `shell::tests::failed_open_keeps_current_plan_and_later_save_never_writes_bad_bytes` (missing,
  malformed text and truncated-SCMB candidates while dirty; then `SAVE` is verified valid via a
  fresh core `export-json`, 272 entities, and never the bad bytes).
- **P1-2 Atomic SAVE / working copy / SVG plot.** `atomic_write_bytes` writes a unique hidden temp
  sibling in the destination directory, `write_all` + `sync_all`, then replaces the destination
  atomically with Windows `MoveFileExW(..., MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`
  (POSIX `rename` elsewhere). The old destination is never deleted first; a failure cleans the temp
  sibling, leaves the old file intact and returns a typed error. It is used by `save_to`, every
  working-copy swap (`swap_working`; undo/redo now keep `working_bytes` in memory instead of a lossy
  `fs::read(...).unwrap_or_default()`), candidate adoption on OPEN/NEW, and PLOT (render goes to a
  unique sibling `.svg`, then atomic replace; render stderr warnings become inbox rows). Tests:
  `atomic_write_replaces_whole_file_and_preserves_destination_on_failure` (replace twice, directory
  target, missing parent, Windows read-only target keeps old bytes, no lingering temp siblings) and
  `save_failure_leaves_old_file_intact_and_reports_typed_error` (shell-level directory and read-only
  failures keep dirty/doc_path/clean baseline/working copy intact; retry succeeds atomically).
- **P1-3 Unsaved NEW / OPEN / QUIT require confirmation.** `request_new`, `request_open` (typed
  `OPEN`, QAT Open dialog result, shortcut) and the window-close hook (`allow_close` wired in
  `main.rs` via `Window::on_window_should_close`) check `dirty`. Clean plans act immediately. Dirty
  plans show a static inline confirmation strip (UNSAVED chip, plain message naming the action,
  `Save, then continue` / `Save As, then continue`, `Discard edits & <action>`, `Cancel (Esc)` and a
  prompt reading `Unsaved changes ▸ <action> will discard them [Y discard · N/Esc cancel · or SAVE
  first]:`). Only an explicit `Y`/button applies the pending action; `N`/Esc/`Cancel` keeps the plan,
  undo/redo, selection, doc path and dirty flag. Undo/redo clear only in the confirmed NEW/OPEN
  routines. QUIT confirmation sets `force_close` and calls `cx.quit()` so the close hook allows the
  second close. Tests: `dirty_new_open_quit_require_confirmation_and_clean_plans_do_not_prompt`
  (clean NEW/OPEN no prompt; dirty NEW/OPEN cancel via Esc/N, confirm via Y, undo cleared only after
  confirmation, Save & continue, quit guard clean=true/dirty=false + pending Quit + cancel).
  Real-window check: posted `WM_CLOSE` on a dirty plan kept the process alive with the
  `Discard edits & QUIT` strip; posting `Y` + Enter exited 0.
- **Review 004 P2-1 — the pending strip now blocks every non-confirm action.** `on_ui` rejects
  everything except `ConfirmDiscard` / `CancelPending` / `SaveThenPending`; `ui_toggle` (F3/F7–F12
  and status/QAT toggles), `do_undo`/`do_redo` (Ctrl+Z/Y and QAT), all `act_*` shortcuts save for
  Ctrl+S (F1 help, Ctrl+O, Ctrl+N, Ctrl+P plot, Ctrl+E zoom, Ctrl+0 Clean Screen, F2 history),
  scroll/move/pan/marquee/click viewport handlers, and typed commands are refused with a plain
  reminder. `HELP` is blocked too while pending; allowed input is `Y` / `N` / Esc / buttons, Enter
  on the confirm controls, and `SAVE` / Ctrl+S (save-then-continue). Focus ring is reset on
  confirm/cancel. Test: `pending_confirm_blocks_ui_actions_shortcuts_and_stray_commands` (drives
  dozens of `on_ui` actions, F/Ctrl shortcuts, wheel/plot side-effect check, stray typed commands,
  then Cancel/Discard still work).
- **Review 004 P1-4 (new blocking regression) — startup failure never leaves an unbacked empty
  working copy; SAVE is guarded and validated.** `boot` now checks `has_valid_working()` (non-empty
  `SCMB...` bytes matching the on-disk working file) after opening the startup path; on failure it
  preserves the `OPEN` Inbox row, echoes the fallback, and calls `new_blank` so the shell starts on a
  validated blank plan with real `working_bytes`/`clean_bytes`/working file. If blank creation also
  fails (core unavailable) the shell is marked dirty and `startup` is logged; it never looks clean.
  `save_to` refuses empty/non-SCMB working bytes with a typed `SAVE` error before touching any
  destination, then writes the exact bytes to a temp candidate and runs `export-json` + JSON parse +
  `report` validation through the core before the atomic replace; validation or replace failure
  leaves the old destination intact and deletes the candidate. Tests:
  `startup_open_failure_falls_back_to_valid_blank_and_save_is_safe` (missing + malformed startup
  files → blank plan, valid working bytes/file, OPEN error retained, SAVE over junk produces a
  validated non-empty `.scarpa`) and
  `save_to_refuses_empty_or_invalid_working_plan_and_preserves_destination` (empty bytes and
  SCMB-magic garbage refused without changing the existing destination; valid retry succeeds).
- **Review 004 P2-2 — Save-then-continue without a doc path now actually continues.** The confirm
  strip always offers `Save As, then continue` when `doc_path` is `None` (and `Save, then continue`
  otherwise), plus the focus-ring order includes it. `save_then_pending` opens
  `ui_save_as_dialog_then(continue_pending = true)`; on a chosen path `save_to` runs and, if the
  plan became clean, `confirm_pending` immediately applies the original NEW/OPEN/QUIT. Cancelling
  Save As or a save failure leaves the strip pending, still truthful because the plan is still
  dirty/unsaved. Typed `SAVE` (with or without a path) and Ctrl+S while pending follow the same
  save-then-continue path. Test:
  `save_then_continue_without_doc_path_uses_save_as_and_continues` (button with simulated Save As
  response → saved file has the circle and pending NEW completes; typed SAVE no-path → same;
  Ctrl+S with existing path saves then continues; cancelled Save As keeps the prompt, plan and
  undo intact and N cancels cleanly).

### P2 fixes closed

- **Dark-paper contrast.** `layer_display_color` on a paper sheet now uses the fixed dark
  `PAPER_INK = #1B222A` whenever the layer colour has less than 3:1 contrast with the sheet (instead
  of the dark theme's pale ink). On-paper selection/hover use dedicated dark inks
  (`paper_select = #2F5FD0`, `paper_hover = #0B6E8A`) instead of the sky-blue primary.
- **Contrast-corrected tokens (DESIGN.md updated in `4279029`; paper PROPOSED token added in
  this follow-up).** All ratios are asserted in `theme::tests::contrast_tokens_clear_wcag_aa_floors`:

  | Slot | `DESIGN.md` before `4279029` | Implemented value | Why |
  | --- | --- | --- | --- |
  | light `ink_muted` | `#6C6F85` | `#5C5F77` (Latte subtext1) | 4.06:1 → ≥4.5:1 on all light chrome/panel surfaces |
  | dark `ink_muted` | `#828BB8` | `#9099B2` (listed Tokyonight step) | 4.05:1 on raised panel → ≥4.5:1 everywhere |
  | focus ring / active underline (`focus`) | primary `#7287FD` light / `#7AA2F7` dark | light `#4E5FD6`, dark `#7AA2F7` | light primary was 2.6:1 on panel; new focus ≥3:1 on canvas/chrome/panel/raised |
  | model-canvas `proposed_ink` | `#7C3AED` | dark `#A78BFA`, light `#7C3AED` | dark `#7C3AED` was 3.00:1 on canvas and 2.68:1 on panel; new ghost ≥3:1 on canvas/panel/raised |
  | **paper-sheet PROPOSED (`proposed_paper`)** | (not listed) | **`#5B21B6`** both themes | dark screen `#A78BFA` on paper was 2.53:1; paper uses dark violet ≥4.5:1 on both sheet colours |
  | print/SVG PROPOSED | `#7C3AED` | unchanged (`Theme::proposed` / `PROPOSED_PRINT`) | print identity stays fixed |
  | paper sheet ink | theme ink fallback | fixed `#1B222A` when layer contrast <3:1 on sheet | removes dark-theme 1.5:1 pale-ink-on-white bug; ≥4.5:1 on sheet |
  | on-paper selection / hover | primary / info | `paper_select #2F5FD0` / `paper_hover #0B6E8A` | ≥3:1 on both white sheets |

  `DESIGN.md` lines 41–52 were updated in commit `4279029` to match muted/focus/screen-proposed/
  paper-select tokens (the previous revision of this report wrongly said DESIGN.md was still stale
  or out of scope). The paper-sheet PROPOSED override `#5B21B6` is documented here and in the
  Proposals legend/register popover; adding that one row to `DESIGN.md` is optional follow-up.
  Light-theme model selection/hover now also use `theme.focus` (`#4E5FD6`) and `paper_hover`
  (`#0B6E8A`) instead of the 2.8:1 `#7287FD`/cyan pair (dark theme unchanged: focus == primary).
  PROPOSED is never colour alone: it is also dashed, labelled in Properties (`PROPOSED — dashed
  ghost, never issued`), in the Proposals legend (shows model, paper and print colours) and in the
  register popover. Selected text gets an underline outline rule in addition to its colour change
  and grips.
- **Grip cap is real.** `viewport.rs` paints `display_grips(e)` (≤24 handles; raw `grips()` still
  exposes every control point) and skips entities on hidden layers. Tests:
  `model::tests::dense_entity_grips_are_capped_for_display` plus viewport code.
- **Palette-header focus ring and keyboard focus order.** `palette_section` consumes `KB_FOCUS_ID`
  and draws a full-strength focus colour/tint/bottom rule + shadow ring on the focused header (and
  exposes `aria_expanded`). Focus order is dynamic: confirm-strip buttons when asking, selection-
  cycling rows when the picker is open, QAT/theme/register, ribbon tabs, status toggles, all four
  palette headers, Error Inbox filters/Clear/row/Ack items while the Inbox is expanded, and the
  command line as the final item (Enter returns to typing). Typing any command takes over
  immediately. `focus_order_reaches_palettes_inbox_rows_and_command_line` checks the order, Shift+Tab
  landing on Command line, Layers header activation/collapse/expand and rendered `KB_FOCUS_ID`,
  Enter on an Inbox row selecting `e1`, and Enter on Ack removing the row. With text typed, Tab
  still completes (or stays autocomplete) instead of moving the ring.
- **Focus ring geometry.** Button focus rings are now a 2 px full-strength `theme.focus` ring with a
  2 px visual offset, drawn with two stacked zero-blur `BoxShadow` spreads (outer ring spread 4,
  inner parent-surface spread 2) so focus never changes layout; Tabs keep their 2 px focus-coloured
  underline plus tint. This replaces the earlier 2/3 px border swap. Palette headers always reserve
  their 2 px bottom rule (focus only changes colour/tint/shadow, so there is no 1 px shift). The
  custom focus order now omits disabled Undo/Redo (disabled controls are not focusable), and
  `cancel_pending`/`confirm_pending` reset `kb_focus` so Enter on a strip button never leaves a
  clamped ring on an unrelated control (Review 004 P2-5).
- **Accessibility roles/names (best effort).** Viewport wrapper: `Role::Canvas` with an
  `aria_label` summarising space, entity/confirmed/proposed/selected counts and pointer help, plus
  `aria_description`. Command line: outer wrapper is `Role::TextInput` with an `aria_label`
  containing the current prompt, `aria_value` (typed text) and `aria_placeholder`. Error Inbox rows:
  outer `Role::Group` + row focus ring; inner row is `Role::Button` + full `aria_label` +
  `tab_stop(true)` only when it has affected plan entities to highlight (otherwise `Role::Group`,
  no tab stop, and it is omitted from the focus order; its Ack button remains reachable). Selection-cycling rows:
  `Role::Button`, descriptive `aria_label`, `tab_stop(true)` and focus ring. `ui_btn`: `Role::Button`,
  `aria_label`, `aria_toggled` for toggles, `tab_stop(enabled)` (disabled Undo/Redo are not tab stops
  and append "unavailable" to their accessible name). Palette headers expose `aria_expanded`. OS
  focus still sits on the command line while the custom ring moves; Narrator/UIA was not exercised
  (see deferred).
- **Undo/redo restores `current_layer` and dirty baseline.** `Snapshot` now carries
  `current_layer`; undo/redo restore it and validate it exists (falling back to layer `0`/first
  layer). `clean_bytes` stores the last opened/new/saved working bytes; `dirty = working_bytes !=
  clean_bytes`, so undoing back to the saved state is clean again instead of dirty forever, and a
  failed save never moves the baseline. Test:
  `undo_restores_current_layer_and_dirty_baseline` (save baseline → LAYER NEW drafting → circle on
  drafting → undo circle keeps drafting → undo layer restores `0`, removes layer, dirty=false →
  redo restores drafting/current layer → redo restores circle on drafting).
- **Curve fixture + adaptive sampling.** Committed `loop/ui/examples/ui0-curves.scarpa` (12
  entities: closed and open bulged polylines, full ellipse, 270° elliptical arc, open and closed
  cubic B-splines, six labels) with `curves_fixture_exercises_ellipse_spline_and_bulge_paths`
  (parses, flattens, hit-tests and selects every curve kind, zooms 4×, paints without errors) and a
  release screenshot. Sampling is no longer fixed 72/96: viewport painting uses a zoom-aware
  tolerance (`display_tol`: 0.2 screen px sagitta, clamped 0.002–0.05 mm) and picking/snapping/
  marquee/intersections use a 0.02 mm sagitta tolerance. Ellipse/arc steps come from
  `dθ = 2·acos(1 − tol/r)`; B-splines use recursive flatness subdivision (midpoint and quarter
  points within tolerance of the chord, mirroring Blood), degree-1 curves are exact control
  polygons, closed curves pin closure, with caps `MAX_SPLINE_DEPTH = 12` and
  `MAX_CURVE_SEGMENTS = 4096`. Tests `adaptive_ellipse_flattening_meets_its_sagitta_tolerance` and
  `adaptive_spline_flattening_meets_tolerance_and_handles_many_controls` check independent dense
  sampling within 1.05× tolerance and confirm a 1024-control spline adapts past 72 segments. Blood
  remains the exact measurement/commit authority; UI flattening is for painting/picking/preview.
- **Smaller honesty/command cleanups.** Register chips spell out `FACTS / DERIVED / ESTIMATES /
  PROPOSED / not claimed` (full wording; "not claimed" shows the clause count on chips, full text in
  the popover); Properties adds `Not claimed` and compact layer style (and a `Space` row for
  schema 10); `LAYER NEW` rejects unrecognised
  trailing tokens; `SPLINE` help states that clamped uniform B-splines interpolate endpoints only;
  `TEXT` help explains that the scripted numeric token after the point is the height while
  interactive TEXT asks separately; PLOT surfaces non-empty render stderr as a `warning` Inbox row.

## Schema 10 — model space, sheets and viewports (UI-0.1)

This follow-up follows `docs/paper-loop/schema10-modelspace-sheets.md` (normative UI section).

- **Parsing (`model.rs`).** `PlanModel::from_json` reads schema-10 export-json: root `paper`,
  shared `layers`, `entities` = true-size model space, and `sheets` in declaration order — each
  `Sheet` has `id`, `name`, its own `paper` (`width_um`/`height_um`), paper-space `entities` (same
  flat entity shape/ids/layers/state/provenance/validation as model entities) and `viewports`
  (`id`, `center_um`, `width_um`, `height_um`, `model_center_um`, `scale_denominator`,
  `rotation_mdeg`, `locked`). Entity ids remain unique document-wide: `entity(id)` /
  `entity_location(id)` search model + all sheets; `space_entities(space)` returns one space;
  aggregate counts (`confirmed_count`, `proposed_count`, `proposed_entities`,
  `layer_entity_count`) and `select_by(all|kind:|layer:id)` cover all spaces; `bounds()` stays
  model-space only. Schema-9 exports have no `sheets` key and are parsed by synthesising the
  contract default `layout1` / `Layout1` / old `paper` / empty entities / `vp1` full-page 1:1
  viewport at the page centre (`center=model_center=(w/2,h/2)`, `scale_denominator=1`,
  `rotation_mdeg=0`, `locked=false`). Parser validation now mirrors the Blood contract so malformed
  export-json is a typed parse error (never a silent fallback): root paper and every schema-10
  sheet's own `paper` must be present, positive and within ±1e15 µm (a missing or nonpositive sheet
  `paper` is rejected with `sheet '<id>': …`, not replaced by the root paper); viewport ids are
  nonempty/unique per sheet, `width_um`/`height_um` positive and bounded, `center_um` lies inside
  `0..sheet paper`, the viewport rect fits inside the page (same odd-paper full-page floor/ceil
  rounding tolerance as `validate_viewport`), `model_center_um` stays within ±1e15 µm,
  `scale_denominator` is 1..=1e9, `|rotation_mdeg| <= 360000`, and entity ids stay unique across
  model + all sheets. Errors land in the editor's OPEN validation path.
- **Viewport transform math.** `Viewport::model_to_paper(p) = center + R(rotation_deg) · ((p −
  model_center) / N)` with counter-clockwise rotation in the y-up plane; `paper_to_model` is the
  inverse. `transform_entity` maps an entity into paper space with the same similarity: lines/
  polylines/splines transform points (bulges preserved), circles/arcs scale radius by 1/N and
  add rotation to start angle, ellipses scale major/minor and add rotation, text scales height
  by 1/N and adds rotation. `paper_rect()` returns the viewport window rectangle. Clipping is
  geometric at paint: model entities are culled by transformed AABB against the viewport rect
  and painted inside GPUI `Window::with_content_mask(ContentMask { bounds: screen(viewport rect) })`,
  so strokes, arcs, text and grips outside the viewport window are clipped while remaining
  vector-faithful inside. Pure `clip_segment_to_rect` (Liang–Barsky) and
  `clip_polyline_to_rect` helpers implement/test the same rectangle-clip semantics. Viewport
  rectangles/frames are not painted (plot-faithful; optional faint-frame overlay not
  implemented).
- **Real space tabs.** `[Model][Layout1]…[+]` replaces the single Paper tab: Model first, then
  each `plan.sheets` entry in declaration order (label = sheet name, aria includes id, paper
  size, paper entity count, viewport count and View scale), then `+` (`UiAction::NewSheet`,
  creates the next free `layoutN` through `sheet.create`). `active_space: EntitySpace`
  (`Model` | `Sheet(i)`) is the single source of truth; `set_view_mode(Model/Paper)` and the
  status/ribbon Model/Paper toggles map to Model / last-shown sheet and reflect the active tab.
  Switching tabs preserves the plan, working bytes, dirty flag, doc path, current layer and
  undo/redo stacks, clears space-local selection/hover/tool/marquee/cycle-picker/snap/tracking,
  cancels pan and refits the camera: model extents on Model, page fit on a sheet. `clamp_active_space`
  falls back to Model with a refit if undo/redo removes the active sheet. `--sheet <id|name>`
  opens on a sheet tab for captures; the tab strip is also mirrored by the Output ribbon
  `SHEETS · SPACES` group (Model + first 3 sheets + `+ New sheet`, `+N more` note). The tab strip
  is a horizontal scroll container (`overflow_x_scroll` with tracked `ScrollHandle`; wheel over
  the strip scrolls horizontally), not clipped: switching tabs auto-scrolls the active tab into
  view (`scroll_to_item`), and with more than 3 sheets explicit `‹` / `›` buttons
  (`UiAction::ScrollTabs(±160)`, clamped to `0..max_offset`) keep later tabs and the trailing `+`
  reachable. The right-hand pointer hint is capped at 420 px so it never starves the tabs.
- **Status/scale.** `view_scale_label()` reports `1:1` on Model, the viewport denominator
  (`1:N`) when all viewports of the active sheet share a scale, `1:a (+k)` when they differ, and
  `1:1` for an empty/no-viewport paper sheet; the status bar shows `View {view_scale_label()}`.
  The status and View/Output ribbon Model/Paper segments are active according to `active_space`;
  the viewport aria names the active space/page, counts and scale. The status `st-model` /
  `st-paper` accessible names are stable toggle descriptions (`Model tab toggle — true-size model
  space …` / `Paper tab toggle — composed sheet page …`) and never embed the active sheet's
  name/size/scale. `ZOOM` echoes still report the screen camera zoom (`camera.scale_label`)
  separately.
- **Sheet composition paint.** On a Sheet tab the viewport paints the theme surround, the white
  sheet at the sheet's own `paper` size, then `sheet.viewports` in order: model entities are
  transformed to paper coordinates, culled, and clipped to the viewport paper rectangle using
  `ContentMask`; sheet paper entities paint on top unclipped (Blood validates them inside the
  page). PROPOSED ghosts on paper use `theme.proposed_paper = #5B21B6` (both model entities
  inside a viewport and paper entities); layer visibility/lineweight/linetype apply; `ISOLATE`
  ghosts confirmed geometry in both viewport and paper entities; selection/hover/grips for
  paper entities use paper contrast inks. No grid on a sheet tab. Model-tab painting is
  unchanged (model entities, grid, canvas field, same colors/selection).
- **Drawing and modify on sheet tabs.** On a Model tab, every create command sends no
  `sheet_id` (model space). On a Sheet tab, `draw_args` adds `"sheet_id": sheet.id` to all
  eight create paths (TEXT, LINE, PLINE, RECTANG, ARC, CIRCLE, ELLIPSE, SPLINE) for both
  interactive tools and typed commands; the backend validates paper entities against the sheet
  page and typed refusals land in the Error Inbox without changing the plan. MOVE/COPY/ROTATE/
  ERASE/TRIM/EXTEND/OFFSET/ACCEPT forward ids and work on paper entities in paper-space
  coordinates (and by id across spaces as the backend supports); previews ghost only entities
  in the active space. Hover/pick/selection cycling/window-crossing marquee/OSNAP/grid snap all
  operate on the active space's entities; on sheet tabs paper entities are pickable and model
  entities are painted through viewports (picking/snapping model through a viewport is
  deferred). Typed `SELECT id|kind:|layer:|all` searches all spaces and switches to the
  matching tab when all selected ids live in one other space. Properties adds a `Space` row;
  Proposals lists PROPOSED entities across model + paper spaces and selecting one switches to
  its space; Inbox rows highlight affected entities in their space; `ZoomEntity` switches
  space before centring.
- **Commands.** `SHEET/SH`: `SHEET LIST` (Model summary + each sheet id/name/paper/entities/
  viewports/View with `[active]`), `SHEET USE id|name|1-based-index`, `SHEET MODEL`, and
  `SHEET NEW name [w_mm h_mm]` (exactly 2 or 4 tokens; validates token/duplicate/positive size,
  calls `sheet.create` through the core with `id`/`name`/`width_um`/`height_um`, then switches to
  the new sheet; a 3-token form says `missing height_mm` and any trailing tokens are rejected typed
  as `unexpected extra arguments`; honest missing-command message if the core build lacks
  `sheet.create`). `VPORT/VP`: `VPORT
  LIST` lists the active sheet's viewports (center, size, model center, 1:N, rotation, locked);
  any edit request (`NEW`/`SET`/`DELETE`/other) echoes a plain deferred/not-exposed message and
  changes nothing; on Model tab `VPORT` is a typed Error Inbox row. `PLOT` passes `--sheet
  <active sheet id>` when invoked from a sheet tab so the composed active sheet is rendered
  (Model tab leaves the core default = first sheet). Report parsing tolerates the new schema-10
  `sheets <n>` / `sheet <id> …` lines while keeping aggregate counts from the report.
- **Safety preserved.** All Review 003/004 P1/P2 guards remain in place: candidate-validated
  OPEN/NEW, atomic SAVE with SCMB + core validation and untouched destination on failure,
  clean-bytes dirty baseline, unsaved-changes confirm strip blocking every non-confirm action
  (new `SetSpace`/`NewSheet`/`ScrollTabs` actions and `SHEET`/`VPORT` typed commands are blocked
  too), Save-As-then-continue, atomic PLOT, boot blank fallback, quit guard.
- **Tests.** Added 6 pure model tests (`schema10_parses_sheets_viewports_and_paper_entities`,
  `schema9_export_without_sheets_synthesises_layout1_vp1_full_page_1to1`,
  `schema10_rejects_bad_viewport_geometry_and_duplicate_ids`,
  `schema10_rejects_invalid_sheet_paper_and_viewport_bounds`,
  `viewport_transform_maps_1to1_1to100_and_rotation_and_transforms_entities`,
  `viewport_clip_clips_segments_and_polylines_to_paper_rect`), 1 pure shell test
  (`status_space_toggle_accessible_names_are_stable_and_tab_scroll_helpers_clamp`), and 4
  simulated-window tests
  (`sheet_tabs_switch_spaces_update_scale_and_pick_paper_entities`,
  `sheet_tab_drawing_targets_paper_space_and_sheet_commands_create_sheets`,
  `view_tab_strip_scrolls_many_sheet_tabs_so_active_and_plus_stay_reachable`,
  `migrated_schema9_example_keeps_model_display_and_default_layout_tab`), plus the new committed
  fixture `loop/ui/examples/ui0-model-sheet.scarpa` (8 model entities; Layout1 with a 1:100
  viewport + titleblock/notes paper entities; empty A102 sheet with a paper note). Existing
  tests were updated for schema 10 (pending-action snapshot records `active_space` and sheet
  count; 44 blocked on_ui actions include `SetSpace`/`NewSheet`/`ScrollTabs` and Preferences
  actions; typed `PREFERENCES`/`PREF` are blocked too).

## Preferences — settings, speech models, voice, storage (2027-01-01)

Implemented per the "Model choice + download from Preferences" section of `docs/paper-loop/speech.md`.
`impeccable` (Operate mode) and `emil-design-eng` were kept loaded; the panel follows the same
flat, no-dead-button, state-word vocabulary as the rest of the shell (no decorative motion; honest
disabled/label reasons; stable contrast tokens; focus rings; no nested cards).

- **Entry points and surface.** A status-bar `Preferences` control (aria names it the status-bar
  gear), typed `PREFERENCES` / `PREF`, `Ctrl+,`, and `--preferences` (`--prefs`) for captures open
  the Preferences panel. It is a non-modal overlay (`Role::Group`, `.occlude()`) anchored inside the
  main area over the drawing + palettes, 580 px wide; it leaves the space tab strip, command dock
  (echo/history/command line) and status bar visible (no layout shift, no hidden controls) and its
  middle body scrolls (`overflow_y_scroll`, sticky footer names the sections below the fold).
  Opening closes the register popup/history/cycle picker and resets the focus ring. `Esc` closes
  (first cancels an in-progress vocabulary-note edit, second closes). The keyboard focus ring
  (`Tab`/`Shift+Tab` from an empty command line, `Enter` activates) walks only currently actionable
  Preferences controls (`pref-close`, theme buttons, Refresh status, model Download/Cancel/Remove/Set
  active, language, cleanup style, vocabulary edit/clear, speaking, Open folder, Copy path) then
  the command line; disabled controls are omitted. Clicking the status control or pressing `Ctrl+,`
  again toggles it closed. While the unsaved-changes confirm strip is up, opening Preferences and
  all Preferences actions are blocked like every other non-confirm control.
- **Settings persistence (`prefs.rs`, `scarpa.settings/1`).** Path resolution is
  `SCARPA_SETTINGS_PATH` if set, else `%APPDATA%\Scarpa\settings.json` (fallback
  `%USERPROFILE%\AppData\Roaming\Scarpa\settings.json`, then `.scarpa-settings.json`). JSON fields:
  `schema` (exactly `scarpa.settings/1`), `theme` (`dark`/`light`), `speech {model_id, language
  (auto/en/zh), cleanup_style (polished/casual/notes/verbatim), vocabulary_note}`, `voice {enabled,
  engine, voice_id}`, optional `models_dir`. No API keys or secrets are read/written — keys stay in
  environment variables. Saves create the parent folder and reuse `shell::atomic_write_bytes`
  (unique temp sibling, `sync_all`, `MoveFileExW(REPLACE_EXISTING|WRITE_THROUGH)`); every preference
  change saves immediately. At startup a missing settings file falls back to defaults and adds a
  typed `SETTINGS` **WARN** row (`settings file not found at … — using defaults (skipped load)`,
  status `skipped`); a corrupt/unreadable/wrong-schema/invalid-field file falls back to defaults
  and adds a typed `SETTINGS` **ERROR** row (`… is invalid (…) — using defaults; the next saved
  change replaces it atomically`, status `failed`). A valid saved theme applies to the first frame;
  an explicit launch `--theme` overrides it for that run without rewriting the saved choice.
  Theme changes from the title/status/theme command and Preferences all persist. Sizes are capped:
  settings files over 64 KiB are refused as corrupt/too large before parsing (and checked by
  metadata before read), vocabulary notes over 8,192 characters are refused in the file parser,
  in `save_settings`, and in the command-line note editor (with a typed `SETTINGS` error, keeping
  the edit open rather than writing an unloadable file), and scalar string fields are capped at
  1,024 characters. A leading UTF-8 BOM (Windows editors/PowerShell 5) is tolerated; unknown
  forward-compatible JSON keys remain ignored by design.
- **Speech model catalog (`scarpa-speech`).** Locator precedence: `SCARPA_SPEECH_EXE` (explicit
  path; if missing the error names the variable), then `CARGO_TARGET_DIR/release/scarpa-speech.exe`,
  then `target/release/scarpa-speech.exe` / `build/scarpa-speech.exe` beside the working
  directory/executable/manifest ancestors. When absent, the Speech recognition section shows a
  clear `scarpa-speech not built/found — expected … (build loop/speech …, or set
  SCARPA_SPEECH_EXE)` warning strip and renders **no** model rows or fake download controls;
  Refresh status re-probes. When present the panel runs `models list --json` (accepts a JSON array
  or `{models:[…]}`; parses the contract labels `id`, `name`, `engine`, `languages`,
  `size_bytes`, `streaming`, `punctuation` (or `itn`), `licence`, `installed`, `file_present`,
  `active`, `path` and also the real CLI's `installed_path`, `attribution`, `licence_url`,
  `recommended`, `speed_note`, `url`, top-level `active`), optional `models status --json`
  (`models_dir`, `installed_bytes` or real `disk_used_bytes`, `total_bytes`,
  `active`/`active_model`, `active_path`, `active_problem`, and `installed[]` entries with
  `file_present`, recorded manifest `size_bytes`, `path`, `active`, `in_catalog`), and `info`
  (plain text TTS provider/voice block or JSON `tts.windows` parsed into engine + voices).
  `file_present` is honoured as the CLI's “file exists **and** its byte length equals the recorded
  manifest size” flag, so `false` covers both a missing file and a size mismatch; missing
  `file_present` in legacy/contract arrays defaults to `installed`. Refresh status is a working
  control; catalog/status errors are shown inline in the panel. Each row shows
  name, id, engine, formatted size (`fmt_bytes`), languages, STREAMING/BATCH and
  PUNCTUATION/NO PUNCTUATION chips, licence/attribution plus separate licence URL/source URL
  rows, installed path when usable/present, a RECOMMENDED chip when flagged, and status chips
  ACTIVE / CLI ACTIVE / INSTALLED / DOWNLOADING / CANCELLING / UNAVAILABLE / MISSING (word +
  colour, never colour alone). Text rows use `min_w(0)` + `overflow_hidden` so long
  names/URLs/paths cannot force horizontal overflow; paths truncate with an ellipsis and the
  panel scrolls vertically.
- **Truthful selected vs active model (Review 008b P2-2 + contract-pod `file_present` follow-up).**
  Usable means `installed && file_present` (`SpeechModel::is_usable`); a model with
  `installed:true, active:true, file_present:false` is never installed/active usable. A row with
  a manifest entry but `file_present:false` renders a warning `UNAVAILABLE` chip, a warning line
  (“file is missing or its size does not match the recorded size (file_present:false) — not
  installed/usable until repaired with Download or removed”), `Recorded path: … (missing or size
  mismatch)`, a **disabled `Set active`** with accessible reason (omitted from focus), a
  `Repair download` action and `Remove`; `pref_set_active` also refuses it with a typed `SPEECH`
  error mentioning `file_present:false` and never calls the CLI. `pref_download` allows
  re-downloading it to repair (`Repair download` / echo “repair”); genuinely usable models still
  refuse duplicate download. `models status --json` is authoritative for the active marker,
  installed entries and file presence via `apply_status_snapshot` (stale list flags cleared;
  models absent from status `installed[]` are no longer installed; explicit status
  `active:null` clears active; legacy status shapes without those fields leave list data
  untouched), `active_model` requires usable, and `cli_active_id` still reports a broken active
  id honestly. `selected_model_problem` returns a typed problem for missing, uninstalled, or
  `file_present:false` (missing/size mismatch) selections, triggering
  `ModelActiveState::SelectedUnavailable` + warning strip + deduplicated `SPEECH` Inbox Warning.
  The status line above the catalog is derived from `speech.model_id` + usable state + CLI
  active: `Active` (green) only when the selected model is installed with file present, selected,
  and the CLI agrees; `NotActiveInCli` (warning) when selected is usable but the CLI reports a
  different active id or none, with `Set active` offered; `NoSelection` explicitly notes any
  CLI-active model (wording distinguishes not-installed vs file-missing/size-mismatched) without
  claiming it is selected. Rows show green ACTIVE only for usable+selected+CLI-active; a different
  usable CLI-active model is `CLI ACTIVE`; `Set active` is offered only on usable installed rows.
  Storage counts usable models (`Installed … (n of m usable models)`) and excludes broken
  manifest entries from the catalog-size fallback. Recognition language (Auto / English (en) /
  Chinese (zh)), cleanup style (Polished/Casual/Notes/Verbatim with the selected style's
  deterministic description), and Vocabulary note are live controls; the note is edited safely
  through the command line (`Edit note in command line…` sets a dedicated prompt; Enter saves,
  Esc cancels; `Clear note` removes it) and saved to `speech.vocabulary_note`.
- **`models status` failure + missing active file honesty (contract-pod follow-up).**
  `refresh_speech` no longer calls `models_status(...).unwrap_or_default()`: a status failure
  keeps the `models list --json` rows, stores `status_error: Some(err)` on
  `SpeechState::Ready`, and surfaces a deduplicated typed `SPEECH` **Error** Inbox row
  (`scarpa-speech models status --json failed: … — showing the catalog from models list only;
  active and storage checks may be stale (press Refresh status to retry)`, status `failed`). The
  panel shows the error strip (“scarpa-speech models status failed” + reason + note that rows
  still come from `models list` and `file_present:false` rows are unavailable), a warning-coloured
  “catalog only … models status failed” status line, storage marked “catalog estimate, models
  status unavailable”, and never shows green active success while status is unverified (the
  active line becomes warning text based on the list only). List `file_present:false` still
  drives `SelectedUnavailable`, no Set active, repair Download and Inbox warning even while
  status is failing. When status succeeds it parses `active_problem`/`active_path`/
  `installed[]`; a non-empty `active_problem` (e.g. active file deleted or size-mismatched)
  adds a warning strip “Active model is not usable — scarpa-speech reports: …” and a
  deduplicated `SPEECH` Warning row, while `installed[].file_present:false` reconciles the row to
  UNAVAILABLE. Recovery clears `status_error`, re-applies status disk usage/active_problem, and
  unlocks actions. The Error row persists as a reviewed Inbox item (dedup prevents duplicates on
  repeated failing refreshes).
- **Download / Cancel / Remove / Set active (Review 008b P2-3 + busy locking).** Download runs
  `scarpa-speech models download <id> --json-progress` with `SCARPA_MODEL_DIR` set to the
  resolved models folder (settings `models_dir`, else `SCARPA_MODEL_DIR`, else
  `%LOCALAPPDATA%\Scarpa\models`). One download at a time. While any job is active (including
  while cancellation is in progress) **all conflicting model actions are locked**: other missing
  rows render a disabled Download, installed rows render disabled Set active/Remove, and the
  downloading row shows only Cancel (or a disabled `Cancelling…` while the worker runs); disabled
  buttons carry the visible/accessible “unavailable” aria state, no click handler, no pointer
  cursor and `tab_stop(false)`. The handlers also refuse direct calls with typed `SPEECH` errors
  (a second download, `remove` of the downloading model or any model while busy, `set-active`
  while busy) so keyboard/agent paths cannot bypass the lock; language/cleanup/vocabulary/voice/
  theme edits remain available because they do not touch model files. Stdout JSON lines are
  parsed by `parse_progress_line` (`downloaded_bytes`/`downloaded`/`bytes`,
  `total_bytes`/`total`/`size_bytes`, `progress`/`percent`, `done`/`complete`/`completed`,
  `status`/`stage`/`phase`/`event`, `error`/`message`); a foreground timer drains events into a
  token-keyed job, showing a determinate bar, `downloaded / total · percent`, the stage word, and
  the one-time-download note. A quick/log download refreshes the catalog from `models list --json`
  and never auto-activates a model (`Set active` is explicit). Failed downloads surface
  stderr/the parsed error as a typed `SPEECH` Inbox row and inline row error. **Cancel is
  non-blocking:** clicking it marks the job `cancelling` (status `cancelling…`, `CANCELLING` chip,
  controls stay locked) and spawns a worker thread that calls `scarpa-speech models cancel <id>`
  (writes the CLI cancel marker so a cooperative download cleans its `.part`), waits up to 600 ms
  for the child to exit, then kills/reaps it; a foreground timer receives `CancelOutcome` and
  removes the job with an honest echo/error stating whether the child exited on its own or was
  killed after the grace period (or that the CLI cancel failed while the child was stopped). The
  UI thread never waits on the child mutex or subprocess. The download reader thread no longer
  holds the child mutex across a blocking `wait()` — it polls `try_wait` with the lock held only
  for that non-blocking call, and kill/reap happens outside the lock — so a closed stdout pipe
  cannot deadlock cancellation. `DownloadJob` stores its spawn-time CLI path, models folder,
  model name and token: a failed/missing catalog Refresh (`SpeechState::Error`/`Missing`/empty)
  renders the active download in a catalog-independent `Active download` block with the same
  44 px `Cancel download` control, and `prefs_focus_items` includes that Cancel even outside the
  model list; cancel continues to work from the Error state. Duplicate Cancel while cancelling is
  a plain no-op echo; a lost worker removes the job with a typed error. **Cancel control:** the
  Cancel/Cancelling button is a dedicated `DangerLarge` style, 44 px high and ≥176 px wide
  (touch-sized target, red-tinted danger colours with danger-specific hover/press), disabled with
  accessible “unavailable” aria state while cancelling. `Set active` runs `models set-active
  <id>`, saves `speech.model_id`, refreshes the catalog and shows ACTIVE only when installed +
  selected + CLI agree. `Remove` runs `models remove <id>`; if the removed model was the selected
  `speech.model_id` it clears the selection to `""` and persists the settings **before**
  `refresh_speech` re-derives catalog/selected state, then echoes that no active model is
  selected (Review 009b P2-2 fix: ordering prevents a stale `selected speech model … is
  not installed/not in the catalog` SPEECH Inbox Warning for the just-removed model) — **no
  automatic fallback** to another CLI-reported active model; non-selected removal leaves the
  selection untouched (with a note if the removed model had been CLI-active) and refreshes.
  Download child handles are token-stamped so a late
  Finished event from a cancelled download can never delete a newer job; a reader finish during
  cancellation is ignored because the cancel worker owns removal/reporting; Drop kills any live
  download child. When the binary is absent, every action is refused with a typed `SPEECH` Inbox
  error and no fake job/file is created.
- **Voice output.** The panel runs `scarpa-speech info` when the CLI is found and displays the real
  TTS status (text or JSON engine + voices; real CLI reports Windows SAPI/OneCore and its voice
  list) or an honest `Voice output unavailable / not yet wired: …` line when missing/failed. The
  `Speaking on/off` toggle is a real preference control that persists `voice.enabled` and states
  plainly that playback wiring arrives with the speech pipeline — it never pretends audio is live.
  Engine/voice fields display what `info` reports (or the persisted `voice.engine` / `voice_id`,
  defaulting to `not reported yet` / `system default (not selected)`); there is no dead voice
  picker.
- **Storage.** Shows the resolved models folder path (`settings.models_dir` / `SCARPA_MODEL_DIR` /
  `%LOCALAPPDATA%\Scarpa\models`), installed-vs-catalog disk usage + model counts (from CLI
  status/list, falling back to catalog sizes), the settings file path, working `Open folder`
  (creates the folder if needed, launches Explorer/`xdg-open`, typed `STORAGE` error on failure)
  and `Copy path` (clipboard + echo) buttons, plus the honesty note that models are never bundled
  or downloaded silently and nothing is written outside the folder.
- **Agent & relay.** Plain placeholder note only (no dead buttons): agent workspaces and phone
  relay devices are later slices; settings never store API keys/secrets.
- **Review 008b P2-7 prototype-key item (checked, UI unaffected).** The `S.proposalAck` plain
  object keyed by server proposal ids is in the phone page
  (`loop/relay/assets/index.html`, owned by the relay slice and not edited here). The gpui
  Preferences surface stores model jobs in a Rust `HashMap<String, DownloadJob>` (no prototype
  chain or JS object map) and parses JSON through `serde_json::Map`; model ids are only used as
  map keys/labels, so `__proto__`/`constructor`-style ids cannot corrupt UI state.
- **Real CLI compatibility check.** The concurrent `loop/speech` build (`scarpa-speech 0.1.0`)
  was probed through the UI first via the debug binary (`SCARPA_SPEECH_EXE`) and then via the
  release binary now present at `CARGO_TARGET_DIR/release/scarpa-speech.exe` (screenshot
  `ui0-preferences-real-cli.png`, no override needed, settings selecting the not-installed
  parakeet model): its `{models:[…], active, disk_used_bytes}` catalog, real
  `installed_path`/`attribution`/`licence_url`/source fields and plain-text `info` parsed and
  rendered; the selected-missing warning is shown at the top with no green ACTIVE state; the live
  10-model catalog shows MISSING chips/Download actions, and Windows SAPI/OneCore TTS engine +
  voice list are parsed. The committed mock CLI in `loop/ui/capture/mock-speech/` supplies
  installed/active + downloading states for deterministic readme screenshots
  (`ui0-preferences-speech.png`, `ui0-preferences-progress.png`) and tests.

## Start state, examples gallery and recent plans (2027-01-01, `docs/paper-loop/start-state.md`)

- **No-arg launch is Start/Home.** `scarpa-ui` with no path (or with `--home`, even if a path was
  supplied) enters Start: no plan buffer bytes, no working-copy temp file (`work_plan.exists()` is
  false), no viewport canvas/model, no doc path, clean/not-dirty. The shell keeps the title/QAT
  strip, ribbon tabs, command dock, status row and Error Inbox. Plan-dependent controls are
  disabled with honest accessible “unavailable” labels: QAT Open/Save/Plot/Undo/Redo, all ribbon
  tool buttons (a disabled Line/Rectangle/Move/Layers sample + note), status Model/Paper and all
  drafting/register toggles; title shows “No plan open — Start” and Inbox counts instead of plan
  name/entity counts; status shows coordinates `—, — mm`, “Start — no plan open”, active Theme,
  Preferences and Clean Screen. Theme/Preferences/Help/Clean Screen remain usable.
- **Command line in Start.** Accepts `NEW` (old blank A3 model + Layout1 starter), `OPEN <path>`,
  `HOME` (no-op message), `THEME`, `PREFERENCES`, `HELP`, `CLEAN`. Every other resolved plan
  command is refused typed in the Error Inbox with `"<NAME>: no plan open — run NEW, OPEN <path>,
  or pick an example."` (no state/working-file change). Keyboard shortcuts for plan actions
  (Ctrl+S/P/Z/Y/E, F3–F12 toggles, HOME/UNDO/REDO/PLOT/ZOOM) refuse the same way; Ctrl+O in Start
  points the user to the Open path field. `HOME` while a plan is open goes through the existing
  unsaved-changes confirm strip (`PendingAction::Home`; Y discards, N/Esc keeps, SAVE first works);
  confirmed HOME removes the working-copy temp file and resets plan state, preserving Inbox rows.
- **Start content.** Title “Scarpa” + “No plan open — start a new plan, open a plan, or pick an
  example.”; primary actions card with `New plan` (UiAction::New → blank A3 starter) and an
  `Open a plan by path` real text field (`path_input.rs`, `EntityInputHandler`/IME/selection,
  placeholder `path to .scarpa plan`) + `Open` button (Enter in the field also submits). Missing/
  empty/invalid path reports a typed `OPEN` Error row and stays in Start. Below: Recent plans
  (up to 5 shown from up to 8 stored; most recent first; available/unavailable chip) with
  `Clear recent`, and the Examples gallery cards (title, subtitle, badge chip, 2-line description,
  file name, missing-file chip when absent) with the manifest honesty note above the cards. Layout
  is compact so all nine cards + honesty note fit the default window; the body scrolls when
  shorter. Open path text field is embedded in the Start view; OS native open dialog remains
  deferred (QAT Open is disabled in Start; Ctrl+O explains the field).
- **Built-in gallery manifest.** New repo-root `examples/gallery.json` (`scarpa.gallery/1`) lists
  all nine shipped plans: six `examples/architects/*.scarpa` studies (titles/subtitles/short
  descriptions derived from `examples/architects/README.md`, badge `Architect study`) and three
  `loop/ui/examples/*.scarpa` plans (`ui0-curves`, `ui0-model-sheet`, `ui0-tabs-overflow`, badge
  `UI-0 example`). Top-level `honesty` preserves the README honesty note (original authored
  geometry, not copies/traces/scans/surveys or architects' drawings; UI-0 examples synthetic).
  `gallery.rs` parses/validates it (BOM-tolerant; entry requires nonempty `file`; title falls back
  to file stem; optional `source_path`, subtitle/description/badge/honesty defaults).
- **Discovery order.** (1) Installed bundle: `<exe dir>/examples` when it actually contains
  `gallery.json` or raw `*.scarpa` (an empty Cargo `target/<profile>/examples` directory is
  ignored), or macOS `Contents/Resources/examples` (`../Resources/examples` from `Contents/MacOS`);
  (2) dev checkout: ancestor roots (cwd / exe / `CARGO_MANIFEST_DIR`) with `examples/gallery.json`
  (falls back to an ancestor whose examples tree really contains `.scarpa` files, skipping the
  generator's `loop/examples/architects` source dir); entries resolve `source_path` relative to
  repo root; (3) missing/corrupt `gallery.json`: never crash or hide raw examples — lists raw
  `*.scarpa` (bundle `examples/*.scarpa`; dev `examples/`, `examples/architects/`,
  `loop/ui/examples/`) with title = file stem and adds a deduplicated `GALLERY` **Warning** Inbox
  row (`examples gallery warning: manifest unavailable … — listed raw .scarpa examples instead`,
  status `warning`); if no examples directory exists at all, Start shows an honest empty-gallery
  note + `GALLERY` warning. `SCARPA_EXAMPLES_DIR` overrides an installed dir for tests/captures.
- **Opening examples is non-destructive.** Clicking a card calls the validated OPEN flow but drops
  `doc_path` (`doc_title` = manifest title, `example_source` = source path, dirty=false/unsaved
  label, working copy bytes swapped into UI temp only, not recorded in recent plans). Title names
  the example; `SAVE` without a path invokes Save-As; explicit `SAVE` to a user path writes and
  adopts that path (clears example source/title, records recent); explicit `SAVE` to the example
  source path is refused typed (`refusing to overwrite the shipped example …`), source bytes stay
  identical. Missing/corrupt example file on click reports a typed `OPEN` Error Inbox row and
  stays in Start (no working bytes/temp file). History echo marks the held copy as unsaved and
  states the source is never overwritten.
- **Recent plans in `scarpa.settings/1`.** Optional `recent_plans: [string]` (default `[]`, no
  schema bump, omitted when empty). Bounded: max 8 stored, each path ≤1,024 characters, exact-
  string deduped, newest first. Recorded on successful open and save (not example working copies
  until saved); `record_recent_plan` moves an existing path to the front. Invalid entries (non-
  string, empty, overlong, control characters) and excess entries are ignored on load with
  non-fatal `SETTINGS` Warning Inbox rows (never a crash/whole-file rejection); non-array field
  ignored with warning; missing field is fine. Recent item click opens through `OPEN`; missing
  recent file shows `unavailable` chip and clicking reports a typed `OPEN` Error row while staying
  in Start (never crashes); `Clear recent` empties and persists atomically (tested across reopen).
- **Deliberate existing-test updates (Oracle-change: Start state replaces the implicit blank A3
  plan with no-plan Start; tests that needed a blank plan now call NEW explicitly; startup OPEN
  failure stays Start instead of falling back to a blank plan).** Updated:
  `open_test_shell_with_settings` refactored to use `open_test_shell_with_options`; added
  `open_test_shell_blank` (launch Start then explicit `NEW`) used by
  `pointer_drawing_snaps_polar_and_marquee`,
  `save_failure_leaves_old_file_intact_and_reports_typed_error`,
  `focus_order_reaches_palettes_inbox_rows_and_command_line`,
  `view_tab_strip_scrolls_many_sheet_tabs_so_active_and_plus_stay_reachable`,
  `save_to_refuses_empty_or_invalid_working_plan_and_preserves_destination`,
  `pending_confirm_blocks_ui_actions_shortcuts_and_stray_commands`,
  `save_then_continue_without_doc_path_uses_save_as_and_continues`;
  `startup_open_failure_falls_back_to_valid_blank_and_save_is_safe` rewritten to assert Start
  state + typed OPEN Error + no working file + refused SAVE in Start, then explicit `NEW` + safe
  SAVE over junk. `preferences_open_close...` and the other Preferences tests now run against Start
  (no blank plan needed); speech-exe resolution test uses platform-aware exe names. No assertion
  was loosened; added assertions cover the new contract.

## Portability (UI projection of `docs/paper-loop/install-update.md`)

- **Platform paths (`platform.rs`).** Pure `Platform::{Windows,MacOs,Linux}` + `CURRENT`:
  - Settings: `SCARPA_SETTINGS_PATH` override first; Windows `%APPDATA%\Scarpa\settings.json`
    (then `%USERPROFILE%\AppData\Roaming\Scarpa\settings.json`); macOS
    `~/Library/Application Support/Scarpa/settings.json`; Linux
    `$XDG_CONFIG_HOME/scarpa/settings.json` (fallback `~/.config/scarpa/settings.json`); final
    `.scarpa-settings.json`.
  - Models: settings `models_dir`, then `SCARPA_MODEL_DIR`, then Windows
    `%LOCALAPPDATA%\Scarpa\models`, macOS `~/Library/Application Support/Scarpa/models`, Linux
    `$XDG_DATA_HOME/scarpa/models` (fallback `~/.local/share/scarpa/models`), final temp fallback.
  - Updates cache helper: Windows `%LOCALAPPDATA%\Scarpa\updates`, macOS Application Support
    `updates`, Linux `$XDG_DATA_HOME/scarpa/updates`/`~/.local/share/scarpa/updates`
    (`platform.updates_dir` / `resolve_update_data_dir`; the `boot-ok.json` marker now uses the
    resolver, while the Preferences→Updates UI remains deferred).
  - `prefs::resolve_settings_path` / `resolve_models_dir` delegate to `CURRENT`; existing env
    override behaviour preserved. `Platform` pure tests cover all three OS rules + env overrides.
- **Binary discovery.** `platform::resolve_binary(env_var, base, platform, env, exists, exe_path,
  roots)` order: explicit env override → beside current executable (platform suffix; plus macOS
  `Contents/Resources/<name>`) → repo `build/` / repo-root ancestors dev fallback. `core_link::
  locate_core` uses it (`scarpa-loop` + platform suffix; error names the platform exe, no
  hard-coded `.exe`); `prefs::resolve_speech_exe_with_exe` checks `SCARPA_SPEECH_EXE` (missing
  explicit path reported honestly), beside-exe/macOS Resources, then `CARGO_TARGET_DIR/release`,
  `target/release`, `build/` dev fallbacks using the platform exe file name. Shell's missing-core
  placeholder and CoreClient help wording use the platform name. Pure tests cover explicit
  override, beside-exe wins over repo build, dev `build/` fallback, macOS Resources, and
  no-`.exe` suffixes on macOS/Linux.
- **Open folder.** Preferences Storage `Open folder` spawns
  `Platform::CURRENT.folder_open_program()` (`explorer.exe` on Windows, `open` on macOS,
  `xdg-open` on Linux) with the models dir; pure `folder_open_program` assertions for all three.
- **Version.** `build.rs` reads repo-root `VERSION` when present (currently absent in this
  checkout, so Cargo package version `0.1.0`) and emits `SCARPA_VERSION` + `SCARPA_TARGET`;
  `--version`/`-V` prints `scarpa-ui 0.1.0 (x86_64-pc-windows-msvc)` (verified against the release
  binary); `version_line()` + `--home` arg parsing unit-tested in `main.rs`.
- **Not run here:** macOS 15+/Linux x64 gpui builds/windows and system TTS/transcribe paths were
  not built or executed on this Windows x64 host (only pure platform logic is tested across all
  three OS rules); UI mock speech fixtures remain Windows `.cmd` scripts, so non-Windows test
  scripts/shell-script mocks are still a follow-up. `tools/xtask` packaging copies
  `examples/gallery.json` + flattened `.scarpa` files into `<install>/examples/` (or macOS
  `Contents/Resources/examples/`); that packaging code lives outside `loop/ui` and was not edited
  here.

## Native window bar, dynamic title and Linux CSD fallback (2027-01-01)

- **Native titlebar on every platform.** `main.rs` passes
  `titlebar: Some(TitlebarOptions { title: Some("Scarpa"), appears_transparent: false,
  traffic_light_position: None })` and `window_decorations: Some(WindowDecorations::Server)`.
  No app-drawn titlebar is rendered on Windows or macOS (the existing top strip is the in-app
  QAT/document strip, not OS chrome).

| OS | GPUI request / native result | Verified here |
| --- | --- | --- |
| Windows | `appears_transparent: false` → gpui keeps a normal opaque caption (`WS_CAPTION`), native min/max/close buttons | **Yes (runtime release binary):** `GetWindowLongPtrW(GWL_STYLE)` = `0x14CF0000` (`WS_CAPTION` bits `0x00C00000` present, `caption=true`); window height 1047 vs client 1000 → 47 physical px non-client at 125% DPI (~38 logical title bar); `GetWindowText` reads `Scarpa` in Start and `Scarpa — ui0-model-sheet.scarpa` with a plan. No CSD fallback bar in screenshots. |
| macOS | `appears_transparent: false` → AppKit `NSWindow` with `Titled` style and opaque native titlebar, no `FullSizeContentView`; native traffic lights | **Not executed here** (Windows x64 host); gpui request is the documented opaque path. |
| Linux X11 / Wayland (server-side) | explicit `window_decorations: Some(WindowDecorations::Server)` → gpui requests server-side decorations via xdg-decoration / X11 `_MOTIF_WM_HINTS`; WM draws the native titlebar | **Not executed here**; CSD fallback stays hidden because `window.window_decorations()` returns `Decorations::Server`. |
| Linux Wayland/X11 where compositor refuses SSD (e.g. GNOME Wayland) | gpui falls back to `Decorations::Client`; the shell renders a minimal fallback titlebar at the very top | Covered by gpui test with simulated `Decorations::Client` / `Server`; real Linux/compositor not run here. |

- **Linux CSD fallback bar (`render_csd_titlebar`).** Rendered only when
  `matches!(window.window_decorations(), Decorations::Client { .. })`; absent on `Server`.
  Minimal restrained 32 px bar (theme `chrome`/`border` tokens, above the QAT strip):
  - drag region: `window_control_area(WindowControlArea::Drag)`, left mouse down calls
    `window.start_window_move()`, double click (`click_count >= 2`) calls
    `window.titlebar_double_click()`;
  - `SCARPA` mark + current dynamic window title (truncating);
  - `Min` (`–`), `Max` (`□`), `Close` (`×`) controls with `window_control_area(WindowControlArea::{Min,Max,Close})`,
    Button role + aria labels + tab stops, click handlers calling
    `window.minimize_window()`, `window.zoom_window()`, `window.remove_window()` respectively;
  - debug selectors `scarpa-csd-titlebar`, `scarpa-csd-min`, `scarpa-csd-max`, `scarpa-csd-close`
    for gpui tests. GPUI test-platform `minimize`/`zoom` are unimplemented upstream, so tests
    assert the bar/control bounds and visibility toggle but do not click min/max; close handler
    is wired directly to `remove_window()`.
  - Honest scope: native OS titlebar wherever the OS/WM provides it; CSD fallback only where
    the compositor forces client-side decorations. Linux runtime was not executed on this host.
- **Dynamic native window title.** Pure `native_window_title(home, doc_name, plan_name, dirty)`:
  - Start/Home (no plan): `Scarpa`;
  - plan open: `Scarpa — <plan name>` (opened file name, saved-as destination name, held example
    title, or blank-plan name);
  - dirty working copy: `Scarpa — <plan name> *`;
  - `Shell::render` computes `native_title()` each frame, compares `last_window_title`, and calls
    `window.set_window_title(&title)` only on change; initial `WindowOptions` title is
    `Scarpa` (replaces the old static `Scarpa — paper-loop drafting shell`). Updates on
    NEW/OPEN/SAVE/save-as/HOME/example-open/dirty edits; tested via gpui `window_title()` helper
    through Start → NEW → dirty edit → SAVE-as → OPEN → dirty → save-as → HOME → example open.
- **Screenshots refreshed** with the new release: Windows native caption now shows `Scarpa`
  (home-dark/home-light) and `Scarpa — <plan file>` on plan/Preferences captures; native bar
  chrome (caption buttons, border, 38 logical px titlebar) is otherwise unchanged. Capture
  helpers use `PrintWindow` so obscured windows still capture the app frame.

## First-launch boot-ok marker and Windows native titlebar theming (2027-01-01)

- **Updater first-launch health marker (`boot-ok.json`).** After the first frame is rendered
  (scheduled once via `Window::on_next_frame` inside `Shell::render` when `frames == 0`, so it
  runs after that frame is presented), the shell calls `write_boot_ok_marker`:
  - writes `<data-dir>/boot-ok.json` with exactly
    `{"schema":"scarpa.update.boot-ok/1","version":"<SCARPA_VERSION>","at":"<UTC ISO8601 Z>"}`
    (compact JSON, no trailing newline; version = `env!("SCARPA_VERSION")`, e.g. `0.1.0`; time
    = `platform::now_utc_iso8601()` e.g. `2027-01-01T12:00:00Z`);
  - creates the data directory recursively, writes a temp sibling, fsyncs and atomically
    replaces (existing `atomic_write_bytes` + Windows `MoveFileExW(REPLACE_EXISTING |
    WRITE_THROUGH)`), and removes temp files on failure;
  - once per launch (only the first render schedules a callback; later renders/next-frame
    deliveries do not rewrite the marker);
  - best-effort non-fatal: an IO error logs `scarpa-ui: boot-ok marker not written: …` to
    stderr and never disrupts startup or shows an Error Inbox row.
- **Data-dir resolution (`platform::resolve_update_data_dir`, pure).** Precedence: non-empty
  `SCARPA_UPDATE_DATA_DIR` (trimmed; blank ignored) → Windows `%LOCALAPPDATA%\Scarpa\updates`,
  fallback `%USERPROFILE%\AppData\Local\Scarpa\updates` → macOS
  `~/Library/Application Support/Scarpa/updates` → Linux `$XDG_DATA_HOME/scarpa/updates`,
  fallback `~/.local/share/scarpa/updates`. Returns `None` when the platform env is
  indeterminate, and the shell skips the marker silently (no crash, no fallback file). The
  real app snapshots this env once at startup in `main.rs` and passes it explicitly via
  `ShellOptions.update_data_dir`; unit/gpui tests use a per-test temp override or `None`, so
  they never touch the user's real data dir and mutate no global env.
- **Runtime evidence (release binary, this host):**
  - `SCARPA_UPDATE_DATA_DIR=<temp>\updates` + `--smoke 1800 --home` → exit 0, creates
    `<temp>\updates\boot-ok.json` with
    `{"schema":"scarpa.update.boot-ok/1","version":"0.1.0","at":"2027-01-01T14:23:11Z"}` and
    only that file in the directory (no temp sibling);
  - default-path check with temp `LOCALAPPDATA` env → writes
    `<LOCALAPPDATA>\Scarpa\updates\boot-ok.json`, same schema/version;
  - live check with `--smoke 4500 --home`: while the process is still running at 1.6 s the
    marker already exists (`live_process_running=True marker_exists_while_running=True`);
  - `--version` = `scarpa-ui 0.1.0 (x86_64-pc-windows-msvc)` matches the marker version.
  - gpui test `boot_ok_marker_written_once_after_first_frame_with_data_dir_override` uses a
    nested temp override, asserts the marker is absent immediately after the first render,
    present after `window.simulate_next_frame(cx)`, parses exact schema/version/UTC format,
    checks no temp sibling, overwrites with a sentinel and proves a second render + next frame
    does not rewrite it.
  - **Cross-crate integration:** `loop/update`'s `spawn_ui` now takes the resolved data dir
    and passes `SCARPA_UPDATE_DATA_DIR=<absolute data dir>` to the relaunched UI (custom
    `--data-dir` > env > platform default), so the marker lands where `apply --relaunch`
    waits for it; the UI resolver's platform default also matches the worker default.
- **Windows native titlebar follows the app theme (DWM).** `window_chrome.rs` gets the raw
  HWND via `raw_window_handle::HasWindowHandle` (dependency `raw-window-handle = "0.6"`,
  matching gpui 0.6; call trait method explicitly because `Window` has an inherent
  `window_handle()`) and calls inline FFI `dwmapi!DwmSetWindowAttribute`, ignoring failures
  and missing handles:
  - `DWMWA_USE_IMMERSIVE_DARK_MODE` 20 (`BOOL` 1 dark / 0 light), retried with attribute 19
    if 20 fails (older Windows 10 builds) — runtime `DwmGetWindowAttribute(20)` returns
    `darkMode=1` for dark and `0` for light;
  - Windows 11 `DWMWA_CAPTION_COLOR` 35 + `DWMWA_TEXT_COLOR` 36 + optional
    `DWMWA_BORDER_COLOR` 34 as `COLORREF 0x00BBGGRR` from theme tokens: dark Tokyonight
    caption `chrome` #1e2030 → `0x0030201E`, text `ink` #c0caf5 → `0x00F5CAC0`, border
    `border` #3b4261 → `0x0061423B`; light Catppuccin caption `chrome` #e6e9ef → `0x00EFE9E6`,
    text `ink` #4c4f69 → `0x00694F4C`, border `border` #bcc0cc → `0x00CCC0BC`;
  - `SetWindowPos(..., SWP_NOMOVE|SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE|SWP_FRAMECHANGED)`
    forces the non-client frame to repaint after live changes.
  Applied on first render once the window exists (initial dark/light already correct before
  the first present) and whenever `Shell::render` sees a different `NativeChrome` (starting
  with startup settings theme and after `set_theme` from `THEME` command, status/title Theme
  toggle, or Preferences theme buttons). Runtime evidence:
  - `DwmGetWindowAttribute` attr 20 = `1` for `--theme dark`, `0` for `--theme light`
    (Start and plan);
  - live `THEME LIGHT` typed into a running dark instance flips `darkMode` `1 → 0` and
    persists `"theme": "light"` to settings;
  - `DwmGetWindowAttribute` for attrs 35/36/34 returns `E_INVALIDARG` on this Windows 11
    build (Get query unsupported), so caption colour was verified from the PrintWindow
    captures: titlebar pixel `#1E2030` dark / `#E6E9EF` light, exactly matching the app
    `chrome` strip;
  - **Screenshots refreshed** (all 12): `home-dark.png`/`home-light.png` and all plan/sheet/
    Preferences captures now show a dark native titlebar on dark screenshots (`#1E2030`) and a
    light native titlebar on the light screenshot (`#E6E9EF`); native caption buttons, border
    and ~38 logical px titlebar height remain unchanged. Capture helpers now ignore transient
    hidden/minimized helper windows (saw 199×34 at -32000,-32000) and wait for a real visible
    window (≥400×300).
  - **macOS/Linux:** native titlebar follows the system/WM theme (no per-app recolour; deferred,
    not executed on this Windows host); `apply_native_chrome` is a no-op there and the CSD
    fallback bar still uses theme tokens when the compositor forces `Decorations::Client`.

## Cross-platform test fixtures for macOS/Linux CI (2027-01-01)

GitHub macOS run `53156334625` job `164606658246` reported **102 passed, 9 failed** in
`loop/ui` tests; all 9 were test-fixture platform assumptions, not product logic. Fixed in
`loop/ui` only, Windows `.cmd` fixtures kept intact:

- **Path-resolution test (`prefs::tests::settings_path_and_models_dir_resolution_precedence`).**
  It previously assumed `resolve_settings_path`/`resolve_models_dir` follow Windows `APPDATA`/
  `LOCALAPPDATA`; those wrappers follow `platform::CURRENT`, so on macOS they resolve under
  `$HOME/Library/Application Support` and on Linux under `$XDG_CONFIG_HOME`/`$XDG_DATA_HOME` or
  `$HOME/.config`/`$HOME/.local/share`. The test now checks explicit
  `Platform::{Windows,MacOs,Linux}.settings_path`/`models_dir` rules for overrides, blank
  fallbacks, XDG/Linux fallbacks and Windows `USERPROFILE` fallback, plus that the prefs
  wrappers equal `platform::CURRENT.settings_path`/`models_dir` for the running platform.
- **`prefs` mock speech scripts (`write_script` + two CLI/cancel tests).** On Windows the
  existing `.cmd` batch bodies are unchanged (`cmd.exe /C` via `speech_command`). On Unix
  `write_script` writes an executable `#!/bin/sh` script (0755 via
  `std::os::unix::fs::PermissionsExt`) with equivalent `models list`/`status`/`download`/`info`
  dispatch and `printf` progress lines; the cancel mock emits progress then `exec sleep 2` so
  the grace-period kill is deterministic and the reader sees EOF promptly. Path arguments are
  POSIX single-quote escaped.
- **Shell `FakeSpeech` gpui fixture (6 Preferences tests).** `FakeSpeech::new` now uses
  `fake_speech_script(&dir)` with `#[cfg(windows)]` keeping the exact `.cmd` script and
  `#[cfg(not(windows))]` writing an executable `#!/bin/sh` script (chmod 0755, no `.cmd`
  extension) implementing the same `case "$1"/"$2"` dispatch: `models list` (removed →
  installed → active → base flag precedence), `models status`, top-level `info`, `models
  download` (progress lines, `slow.flag` → `exec sleep 3`, otherwise sets `installed.flag`
  after progress), `models cancel`/`remove`/`set-active` id markers + flag files, and
  unsupported-command exit 2. This covers the six failing gpui tests
  (`preferences_mock_speech_catalog_active_remove_and_voice_info`,
  `preferences_download_progress_cancel_and_install_flow`,
  `preferences_active_model_honesty_reconciles_status_and_never_false_green`,
  `preferences_download_busy_locks_controls_and_job_survives_refresh_error`,
  `preferences_file_present_false_model_unavailable_and_set_active_refused`,
  `preferences_models_status_failure_is_typed_deduped_and_keeps_catalog`).
- **`speech_command` on Unix** already executes the fixture path directly (`Command::new(exe)`)
  and relies on the shebang + executable bit set by the Unix helpers; Windows keeps the
  `.cmd`/`.bat` → `cmd.exe /C` branch. No product code changed in this follow-up.
- **Audit of other `loop/ui/src` tests:** searched for `.cmd`, `.bat`, `@echo`, `cmd.exe`,
  `ping `, `APPDATA`/`LOCALAPPDATA`/`USERPROFILE` and Windows path assertions. Remaining
  `C:/`/`D:/`/`P:/`/`T:/` strings are pure parser/JSON/recent-plan string tests or explicit
  `Platform::{Windows,MacOs,Linux}` path-rule tests; read-only destination failure tests are
  already `#[cfg(windows)]`; `core_link`/`gallery` tests use `current_exe_file_name`/platform
  discovery and pass with the CI-built `build/` binaries. No other Windows-only script or
  path assertion remains in a platform-run test.
- **Verification here (Windows x64 host):**
  - `cargo test --offline --manifest-path loop\ui\Cargo.toml` → **111 passed, 0 failed**
    in **42.16 s** (Windows `.cmd` paths unchanged; all 15 `prefs` tests including both
    script tests pass).
  - Unix script bodies were syntax-checked and behavior-exercised under Git Bash
    (MSYS GNU bash 5.2.37, `/bin/sh`): `bash -n` passed for equivalent generated mock scripts
    and a harness verified list/status/info/download/set-active/remove/cancel markers, JSON
    progress lines, unsupported exit 2, and paths containing spaces for the `prefs` and
    `FakeSpeech` script shapes.
  - **Caveat:** the macOS/Linux test jobs were not executed on this Windows host; the macOS
    runner result must be confirmed by rerunning CI (no macOS/Linux target is installed
    locally). Release binary/screenshots are unchanged by this test-only follow-up.

## What works in this slice

**Shell.** Tokyonight dark default; Catppuccin light via the title/status Theme control or `THEME`.
IBM Plex Sans/Mono registered and used. Title/QAT strip: New, Open, Save, Plot, Undo, Redo, document
name + saved/modified/unsaved word, entity counts, Theme, full register chip. Status bar also has
the `Preferences` control opening the non-modal settings/speech/voice/storage overlay (see the
Preferences section above). Ribbon tabs
`Home · Insert · Annotate · View · Output`: Home (Draw/Modify/Layers & Properties), View
(Zoom/Pan, drafting toggles, 15/30/45/90 polar presets, Model/Paper active-tab toggle, Theme, Clean
Screen), and Output (Plot SVG, Save, Save As, Copy register line, `SHEETS · SPACES` Model + sheet
buttons + `+ New sheet`) are wired; Insert and Annotate carry an explicit "planned for UI-2 / no dead
controls" note. Undo/Redo are disabled only when their stack is empty; the Home "Accept proposed"
control appears only when the plan has PROPOSED entities.

**Viewport.** Exact exported geometry drawn for lines, polylines (including `bulges_mdeg` included-
angle arcs), arcs, circles, ellipses, sampled clamped B-splines, and single-line text. Layer colour,
lineweight (toggleable), linetype dashes, visibility; PROPOSED entities are dashed purple ghosts
(screen `proposed_ink`, print `#7C3AED`) and count only in PROPOSED. Selection = halo + outline +
grips (capped for dense curves, hidden-layer grips skipped); hover tint; isolate PROPOSED ghosts
everything else. Wheel zoom is cursor-anchored; middle-drag pans; `PAN`/`P` is a drag tool; fit on
open/tab switch/ZOOM E. Crosshair + pickbox follow the pointer; coordinates read in mm 3 dp. Selection
supports click (Shift add/remove), window marquee left→right (blue solid, encloses), crossing
marquee right→left (green dashed, touches), typed `SELECT id`, `SELECT kind:line`,
`SELECT layer:walls`, `SELECT all`, and selection cycling on overlapping clicks. Model tab paints
the dark/light field with adaptive grid; each sheet tab paints its white paper page (sheet paper
size) with viewports composing model entities (transformed, clipped, no frames) and paper entities
on top, using true dark ink or contrast-safe `PAPER_INK`. `[Model][sheet name…][+]` tabs sit at the
bottom-left of the drawing area and are mirrored by the status Model/Paper toggle and the Output
ribbon `SHEETS · SPACES` group.

**Command line.** Fixed bottom-left above the status bar, command line owns typing focus (2 px
`theme.focus` top rule + caret). Prompt with bracketed defaults/options (`CIRCLE ▸ Centre point
[0.000,0.000]:`, `OFFSET ▸ Distance [10.000] mm:`, `TEXT ▸ Height [2.800] mm:`). Autocomplete list
with alias and summary; Tab completes; ↑/↓ recall history; F2 toggles latest-first history panel;
Enter/Space on an empty line confirms/finishes the active tool or repeats the last command; Esc
unwinds typed text → pending confirmation → focus ring → picker → active tool → selection → popups
with nothing left. Echo strip shows the last two lines; full recent history in F2. Every committed
edit is a `scarpa.command/1` envelope with actor `{kind:"human", id:"scarpa-ui"}`, executed against
a working copy in a per-process temp folder and swapped in only after all commands succeed.

Supported typed commands and aliases: `LINE/L`, `PLINE/PL`, `ARC/A` (3-point + `ARC C`
centre-start-end), `CIRCLE/C`, `ELLIPSE/EL`, `SPLINE/SPL`, `RECTANG/REC`, `TEXT/TXT`, `MOVE/M`,
`COPY/CO`, `ROTATE/RO`, `ERASE/E`, `TRIM/TR`, `EXTEND/EX`, `OFFSET/O/F`, `UNDO/U`, `REDO`, `ZOOM/Z`,
`PAN/P`, `LAYER/LA` (`list`, `new`, `set`, `on`, `off`, `lock`, `unlock`), `SELECT/SEL`,
`SHEET/SH` (`list`, `use id|name|index`, `new name [w_mm h_mm]`, `model`), `VPORT/VP` (`list`;
edit requests deferred), `SAVE`, `OPEN`, `NEW`, `PLOT`, `HELP/?`, `ACCEPT/ACC`, `PROPERTIES/PR`,
`PREFERENCES/PREF` (open Preferences; also Ctrl+,), `THEME`, `GRID`, `SNAP`, `ORTHO`, `POLAR`,
`OSNAP`, `OTRACK`, `DYN`, `LWT`, `CYCLE`, `ISOLATE`, `CLEAN`. (`F` maps to OFFSET here
because no FILLET exists in this slice.) Scripted forms and interactive prompts share parsers. A
command missing from the core catalog is refused with a typed "not available in this scarpa-loop
build … Nothing was changed" message, never a fake success.

**Drawing tools.** Pointer-driven Line (chains; Enter finishes), Polyline (Enter finishes, `C`
closes), Arc (3-point by default, `C` switches to centre-start-end), Circle (centre-radius), Ellipse
(centre → major-axis endpoint → minor radius), Spline (click control points, Enter finishes),
Rectangle (two corners → closed polyline), Text (position → height `[2.800]` → string). Ghost
preview while in progress. Dynamic input near the cursor shows `L` mm (3 dp) and angle boxes,
highlights the length/angle box according to typed input, and accepts `x,y`, `@dx,dy`,
`length<angle`, and bare `length` along the base→cursor direction. Ortho (F8, Shift
inverts/overrides while held) and Polar tracking (F10, presets 15/30/45/90, 6° capture, dashed
guide). Running object snaps (F3) find endpoint, midpoint, centre, intersection, perpendicular and
nearest, paint distinct markers and a name chip, choose by priority then distance. Object-snap
tracking (F11) records acquired snap points and offers dotted alignment guides with a snap to the
tracked coordinate. Grid snap (F9) uses the adaptive grid step. Selection-first modify commands:
Move/Copy/Rotate prompt for base and second point/angle (or select objects first and Enter) with
live ghosts; Erase picks an entity or acts on the selection; Trim picks cutter then target; Extend
picks boundary then target; Offset prompts distance, object and side. All modify tools commit
through the core (`drawing.copy/rotate/extend/offset/trim/erase`). Erase on a locked layer is refused
by Blood and logged in the Error Inbox.

**Undo/redo.** In-memory snapshots of working `.scarpa` bytes + model + report + selection +
`current_layer`; each edit pushes a named snapshot (`CIRCLE e272`, `MOVE e273, …`, `LAYER … 29`,
`ACCEPT …`); undo echoes `UNDO: <name> undone.`, redo echoes `REDO: <name>.`; new edits clear redo;
restoring to the saved baseline clears dirty; failed working-copy writes keep the old plan intact.

**Palettes.** Docked right (288 px), each header collapses (with visible focus ring) and each body
scrolls inside a bounded height so all four headers stay visible:

- **Properties** — no-selection teaching state, multi-selection summary, single-entity fields (ID,
  kind, `Space` = Model space or sheet name/id, compact layer colour/lineweight/linetype, state
  word, provenance, kind-specific geometry, lengths/diameters tagged `DERIVED`, `Not claimed` count
  pointing to Register). PROPOSED shows a purple swatch + `PROPOSED — dashed ghost, never issued`.
- **Layers** — all layers from export-json with real swatch, entity count (all spaces), current
  marker. Click a name to make it current; when the core catalog has `layer.set` (current
  `build/scarpa-loop.exe` has 31 catalog entries including `sheet.create`,
  `sheet.viewport.create/set/delete`, optional `sheet_id` on `drawing.*.create`, `layer.set`,
  `drawing.copy/rotate/extend/offset`, `exec-batch`) each row has compact working on/off and lock/unlock buttons; otherwise the palette shows an honest
  read-only note and plain state words instead of dead toggles.
- **Proposals** — proposed count from report, ghost legend (screen/paper/print colours), read-only
  list of PROPOSED entities across model + paper spaces (click selects and switches to its space),
  per-row **Accept** and **Accept all proposed (N)** (one
  undoable `drawing.accept` edit; Accept all clears the resulting selection so grips do not bury the
  confirmed drawing). Empty state points to UI-1. `Reject`/`Edit` are not shown yet.
- **Error Inbox** — every failed command/CLI error and non-empty core stderr warning becomes a row:
  severity word chip, source, sequence + UTC time, plain message, `status:` word
  (`failed`/`unsupported`/`skipped`/`not claimed`/`warning`), affected ids, **Ack**. Filters
  `All / Errors / Warnings`, **Clear all**, empty teaching state, and clicking/Enter on a row with
  an existing affected id selects and centres it. Errors are never toasts.

**Register chip.** Title and status chips show real `scarpa-loop report` counts with the binding
wording spelled out (`FACTS 0 · DERIVED 399 · ESTIMATES 0 · PROPOSED 0 · not claimed: 3`; popover
has the full line + not-claimed clauses + Error Inbox counts + entity totals). It refreshes after
every edit; accepting 271 proposed entities changed PROPOSED → confirmed 271 and updated the counts.

**Status bar (AutoCAD order).** Coordinates `x, y mm` (3 dp, `—, — mm` when none), Model/Paper
(active = Model tab vs sheet tab), Grid (F7), Snap (F9), Ortho (F8), Polar (F10 + degree preset),
OSNAP (F3), OTracking (F11), Dynamic Input (F12), Lineweight, Selection Cycling, `View 1:N` readout
(active viewport denominator, `1:1` on Model/empty sheet), Isolate Proposed, register chip, Theme,
Preferences (active when the overlay is open), Clean Screen (Ctrl+0). Toggles show `on`/`off` words
plus tint and aria-toggled state; the row wraps
to a second row at narrower widths (two rows at the default 1480 px width now that the register chip
spells out every term). Clean Screen hides ribbon and palettes leaving the QAT strip, viewport, space
tabs, command line and status bar; the status Clean Screen control stays reachable.

**Files and plot.** `NEW` builds and validates a blank candidate then adopts it atomically (with the
schema-10 core the blank carries the default `layout1`/`vp1` sheet). `OPEN` validates candidates as
above. `SAVE path` is atomic; `SAVE` with no path opens Save As. `PLOT [out.svg] [--paper WxH]`
renders the active sheet (passes `--sheet <id>` on a sheet tab; Model tab uses the core default first
sheet) to a sibling temp `.svg`, then atomically replaces the output; default path is
`<plan-stem>-plot.svg` beside an opened plan or `<name>-plot.svg` in the working
directory for an unsaved plan. Paths with spaces are accepted unquoted for SAVE/OPEN/PLOT without
`--paper`; quotes are stripped. Open / Save As dialogs are wired through `cx.prompt_for_paths` /
`cx.prompt_for_new_path`: Save As is driven in tests with gpui's simulated path prompt (including
save-then-continue), while real OS-native dialogs and Open-dialog selection were not exercised in
desktop captures; typed path entry is tested end-to-end. Unsaved changes gate NEW/OPEN/QUIT through
the inline strip described above.

**Accessibility / keyboard.** Command line visibly focused by default. Tab on an **empty** line
enters the keyboard focus ring (offset 2 px focus ring; prompt `Keyboard focus ▸ <control> [Enter
activates · Tab next · Esc returns]:`); typing takes over immediately. F-keys: F1 Help, F3 OSNAP,
F7 Grid, F8 Ortho, F9 Snap, F10 Polar, F11 OTracking, F12 Dynamic Input; Ctrl+Z Undo,
Ctrl+Y/Ctrl+Shift+Z Redo, Ctrl+S Save, Ctrl+O Open, Ctrl+N New, Ctrl+P Plot, Ctrl+E Zoom Extents,
Ctrl+0 Clean Screen, Ctrl+, Preferences. While Preferences is open the focus ring walks its
actionable controls then the command line; `Esc` closes it (or cancels a vocabulary-note edit
first), and the overlay is a `Role::Group` with an aria summary while its rows/buttons use the same
`ui_btn` roles, aria labels/states and focus ring. Controls carry AccessKit roles, `aria_label`, toggle/expanded state and
conditional `tab_stop`; state is never colour-only (words `on/off`, `saved/modified/unsaved`,
`failed/unsupported/warning`, severity words, `PROPOSED`/`issued`, `CURRENT`, marquee words, snap
names, unsaved `UNSAVED` chip + message). No decorative motion.

## Measured (this machine, same rig as `docs/research/gpui.md`; release

binary in `$env:CARGO_TARGET_DIR\release\scarpa-ui.exe`, 15,807,488 bytes)

| Measure | Result |
| --- | --- |
| `cargo test --offline --manifest-path loop\ui\Cargo.toml` | **111 tests, all pass** in ~42 s (79 pure + 32 simulated-window `#[gpui::test]` suites; pure `prefs`/gallery/platform/window_chrome tests exercise platform mock CLI scripts, temp dirs and all three OS path rules) |
| `cargo build --offline --release` | **109.4 s** final boot-ok + DWM-titlebar build (`lto = "thin"`, `codegen-units = 1`, shared target dir); earlier 98.0 s native-titlebar/CSD-fallback, 76.7 s Start-state/portability, 220.1/98.6 s builds under load, 110.1 s Review 009b P2-2, 71.4 s contract-pod `file_present`/status, 89.8 s Review 008b UI, 94.1 s initial 008b UI, 71.1 s speech-Preferences, 57.2 s Review 006 P2, 52.8–64.2 s schema-10, 50.7–55.7 s review-003/004 |
| `scarpa-ui --version` | `scarpa-ui 0.1.0 (x86_64-pc-windows-msvc)` |
| First-launch boot-ok marker runtime check (release, `SCARPA_UPDATE_DATA_DIR=<temp>\updates`, `--smoke 1800 --home`) | exit 0; creates `<temp>\updates\boot-ok.json` only (`{"schema":"scarpa.update.boot-ok/1","version":"0.1.0","at":"2027-01-01T14:23:11Z"}`), no temp sibling; default-path check with temp `LOCALAPPDATA` writes `<LOCALAPPDATA>\Scarpa\updates\boot-ok.json`; live check at 1.6 s of `--smoke 4500 --home`: process running and marker already present; version matches marker `0.1.0` |
| Windows DWM titlebar theming runtime check (release, `--smoke 3200` / `--smoke 9000`) | `DwmGetWindowAttribute(20)` dark flag = `1` for `--theme dark`, `0` for `--theme light` (Start and plan); live `THEME LIGHT` flips `1 → 0` and persists `"theme":"light"`; titlebar screenshot pixel `#1E2030` dark / `#E6E9EF` light matching app `chrome`; `DwmGetWindowAttribute(35/36/34)` returned `E_INVALIDARG` (Get unsupported) so caption colour verified by pixel |
| Windows native caption runtime check (release, `--smoke 3500`) | style `0x14CF0000`, `caption=true`, window 1047 / client 1000 → 47 physical px non-client at 125% DPI (~38 logical); titles `Scarpa` (Start) and `Scarpa — ui0-model-sheet.scarpa` (plan) |
| Release `--smoke 600`, 3 runs, Start state (no plan / `--home`) | boot **43–47 ms**; first frame **309–361 ms** from process start; window-open callback **349–403 ms**; exit 0, no window left, no working file |
| Release `--smoke 600`, 3 runs, 271-entity example | boot + catalog + validation/open + report **140–178 ms**; **first frame 382–464 ms** from process start; window-open callback **437–528 ms**; exit 0, no window left |
| Release `--smoke 600`, 3 runs, `ui0-model-sheet.scarpa` (schema 10, 2 sheets) | boot + catalog + validation/open + report **125–142 ms**; **first frame 363–396 ms**; window-open callback **407–440 ms**; exit 0, no window left |
| Font registration | `IBM Plex Mono`, `IBM Plex Sans` reported by `all_font_names()` |
| Curves fixture | 12 entities rendered, 4× zoom-in rendering frame cycle without errors |
| Schema-10 fixture | 8 model entities + 9 paper entities across 2 sheets; Model tab and Layout1 1:100 sheet tab render/compose without errors; clip/transform unit tests |

The viewport paints 271 entities at fit comfortably; no 10⁵–10⁶-entity frame-budget benchmark was
run (deferred to UI-3), and no GPU timing hooks are claimed.

## Tests

`cargo test --offline --manifest-path loop\ui\Cargo.toml` → **111 passed, 0 failed** (latest run
42.2 s on Windows; see the cross-platform test-fixtures section for the macOS/Linux CI fixture
fixes).

Pure logic (79 tests):

- `theme` (4): committed tokens + contrast floors (light/dark muted ≥4.5:1, focus ≥3:1 on
  canvas/chrome/panel/raised, model PROPOSED ghost ≥3:1 on canvas/panel/raised, **paper PROPOSED
  ghost `#5B21B6` ≥4.5:1 on both sheets and a guard that dark `#A78BFA` on paper would fail <3:1**,
  paper selection/hover ≥3:1 on sheet, high-luminance paper fallback uses fixed dark `PAPER_INK`
  ≥4.5:1 in both themes), hex/theme parsing, ACI-7 adaptation vs true paper ink.
- `model` (18): export JSON parse/bounds/bad schema/unknown kind, bulge flattening, spline
  sampling/closure, hit tests incl. hidden layer + arc sweep + text, window-vs-crossing marquee,
  select by kind/layer/id, 3-point arc winding, line-line/line-circle intersections, adaptive
  ellipse tolerance (full + partial), adaptive spline tolerance + 1024-control adaptation **and
  dense accuracy on the 1024-control curve (≤1.25× tol)**, capped `display_grips` vs raw `grips`;
  schema-10 parsing of sheets/viewports/paper entities/ids/counts/space-aware hit+select,
  schema-9 no-`sheets` synthesis of `layout1`/`vp1` 1:1 identity, schema-10 malformed scale/size/
  duplicate-id refusals, **invalid sheet paper (missing/zero/negative/huge, no root-paper
  fallback), invalid root paper, viewport centre/rect outside page, size-bounds, model_center
  domain, scale upper bound and rotation ±360000 boundary checks**, viewport 1:1 identity +
  1:100 mapping + rotation + entity similarity transform (circle/text/arc/ellipse/polyline bulges),
  Liang–Barsky segment + polyline clipping and viewport-rect transformed geometry clip.
- `drafting` (8): six snap kinds + hidden-layer exclusion, intersections, ortho, four polar presets,
  cursor pipeline precedence, tracking alignment, dynamic-input point forms, readout/highlight.
- `core_link` (5): report parse, proposed/empty not-claimed report + full/compact register chips,
  error-prefix stripping + status words (incl. warning), affected-id extraction, core binary lookup.
- `platform` (4): Windows/macOS/Linux settings/models/updates path rules + `SCARPA_SETTINGS_PATH`/
  `SCARPA_MODEL_DIR` precedence; platform exe suffixes, folder-open program per OS, binary
  discovery order (explicit override → beside exe → macOS Resources → dev `build/` fallback) and
  macOS/Linux no-`.exe` names; **boot-ok data-dir resolver** (`SCARPA_UPDATE_DATA_DIR` non-empty
  override precedence across all OS, per-OS fallback chains Windows `%LOCALAPPDATA%`→
  `%USERPROFILE%\AppData\Local`, macOS `HOME` Library Application Support, Linux
  `$XDG_DATA_HOME`→`~/.local/share`, blank override ignored, indeterminate env → `None`);
  **`boot_ok_json` exact compact schema/version/at string + JSON escaping** and UTC ISO8601
  formatting (`0` epoch, `2027-01-01T00:00:00Z`, `2023-11-14T22:13:20Z`, live `now` shape).
- `window_chrome` (2): `colorref` `0xRRGGBB` → `0x00BBGGRR` (black/white/red/green/blue/high-byte
  zero/Tokyonight `#1e2030`→`0x0030201E`, `#c0caf5`→`0x00F5CAC0`); dark flag + token mapping for
  Tokyonight dark (`chrome`/`ink`/`border`) and Catppuccin light (`chrome`/`ink`/`border`).
- `gallery` (3): `scarpa.gallery/1` parse/validation/BOM/defaults; repository `examples/gallery.json`
  lists nine examples (six `Architect study` + three `UI-0 example`) with existing source paths,
  honesty note and dev discovery; installed-bundle vs macOS `Resources/examples` vs repo fallback
  resolution + missing/corrupt-manifest honest raw `*.scarpa` fallback warnings.
- `main` (2): `version_line()` includes version + target triple; `parse_args_from` parses `--home`
  + path + theme and rejects unknown flags.
- `prefs` (15): `scarpa.settings/1` round-trip fields/schema/no-key guard (+ UTF-8 BOM tolerance),
  missing/corrupt/wrong-schema/invalid-field fallback + partial defaults, nested-dir atomic
  save/replace-corrupt/no temp siblings/typed error, `SCARPA_SETTINGS_PATH`/`APPDATA` +
  models-dir precedence, `SCARPA_SPEECH_EXE` / `CARGO_TARGET_DIR/release` resolution + honest
  missing text, contract + real-CLI (`installed_path`, `attribution`, `licence_url`, top-level
  `active`, `disk_used_bytes`, text/JSON `info`) catalog/status/voice parsing, JSON-line progress
  variants (`downloaded_bytes`/`bytes`/`progress`/`percent`/done/error/non-JSON), storage summary
  + byte formatting + selected-missing problems, a real fake `.cmd` CLI spawn test for
  list/status/info/download progress events/finish, **active-model truth helpers** (missing
  active flag never counts, `apply_status_active` overrides stale list flags, selected missing /
  CLI-different / no-selection / not-CLI-active summaries are warnings not success,
  `row_is_active` requires installed+selected+CLI agreement), **file_present/size-mismatch
  semantics** (`installed:true, active:true, file_present:false` → not usable/active,
  SelectedUnavailable + warning wording, legacy missing `file_present` defaults to installed,
  `installed:false + file_present:true` not usable, status `active_problem`/`active_path`/
  `installed[].file_present`/recorded `size_bytes` parsing, `apply_status_snapshot` overriding
  stale list flags/removing absent entries/clearing explicit active null, usable-only storage
  count), **settings caps** (64 KiB file, 8,192-char note, 1,024-char field; parse/load/save
  refusal), **recent plans** (record/dedupe/move-to-front/max 8/invalid refusal/truncation/
  atomic persistence/clear/legacy missing field/parse warnings for non-string-empty-overlong-
  duplicate-excess entries), and **background `cancel_download_blocking`** (writes the CLI marker,
  kills a slow mock child after grace, reader thread reports cancelled finish without deadlock).
- `camera` (6), `commands` (4), `viewport` (2), `command_line` (2), plus shell units
  `atomic_write_replaces_whole_file_and_preserves_destination_on_failure`,
  `status_space_toggle_accessible_names_are_stable_and_tab_scroll_helpers_clamp`,
  `native_window_title_uses_start_plan_and_dirty_marker`, and
  `boot_ok_marker_creates_nested_dir_writes_exact_json_and_reports_io_errors` (4).
- Total pure 79 (theme 4 + model 18 + drafting 8 + core_link 5 + camera 6 + commands 4 + viewport 2 +
  command_line 2 + prefs 15 + gallery 3 + platform 4 + window_chrome 2 + main 2 + shell 4).

Simulated-window `#[gpui::test]` suites (32 total, all in `shell::tests`, real `TestAppContext` +
`VisualTestContext`, no desktop window):

1. `typed_commands_edit_through_blood_and_undo` — full typed-command regression (open 271-entity
   example, circle, undo/redo, Error Inbox, `SELECT kind:circle` + COPY/ROTATE/MOVE/OFFSET, ERASE +
   undo, LAYER NEW/SET/locked-refusal/unlock, interactive LINE chain, CIRCLE, TEXT, SAVE/OPEN/PLOT,
   F-keys, TRIM/EXTEND, Esc, focus ring + Tab completion).
2. `pointer_drawing_snaps_polar_and_marquee` — pointer drawing, ghost, endpoint snap, Ortho, Polar
   guide, selection cycling picker, window/crossing marquee, middle-drag pan, UI action hub
   (tab/theme/toggles/zoom/Clean Screen/select/Inbox ack).
3. `failed_open_keeps_current_plan_and_later_save_never_writes_bad_bytes` — **P1-1**.
4. `save_failure_leaves_old_file_intact_and_reports_typed_error` — **P1-2** shell failure paths.
5. `dirty_new_open_quit_require_confirmation_and_clean_plans_do_not_prompt` — **P1-3** incl. Save &
   continue and quit guard (allow_close).
6. `undo_restores_current_layer_and_dirty_baseline` — layer/current_layer and saved-baseline fix.
7. `focus_order_reaches_palettes_inbox_rows_and_command_line` — palette header ring target, Inbox
   row/Ack keyboard activation, command-line focus item.
8. `curves_fixture_exercises_ellipse_spline_and_bulge_paths` — committed curve fixture; hit-test
   assertions now check the exact curve id for every bulged polyline/ellipse/spline.
9. `startup_open_failure_falls_back_to_valid_blank_and_save_is_safe` — **Review 004 P1-4** (missing
   + malformed startup OPEN → validated blank fallback with real working bytes; SAVE replaces junk
   with a valid non-empty SCMB plan; OPEN error retained in Inbox).
10. `save_to_refuses_empty_or_invalid_working_plan_and_preserves_destination` — **P1-4 SAVE guard**
    (empty working bytes and SCMB-magic invalid bytes refused; existing destination preserved;
    validation candidate cleaned; valid retry atomically replaces + validates).
11. `pending_confirm_blocks_ui_actions_shortcuts_and_stray_commands` — **Review 004 P2-1** (44
    `on_ui` actions incl. `SetSpace`/`NewSheet`/`ScrollTabs`/`TogglePreferences`/`PrefSetTheme`/
    `PrefDownload`, F/Ctrl shortcuts incl. Ctrl+P side-effect check, stray typed commands incl.
    `SHEET`/`VPORT`/`PREFERENCES`/`PREF` all blocked with zero state change; snapshot also records
    `preferences_open` + settings; Cancel and ConfirmDiscard still work and reset focus). Viewport
    click/move/scroll/marquee/pan freeze is implemented in the handlers; only on_ui/shortcut/typed
    paths are driven by this test.
12. `save_then_continue_without_doc_path_uses_save_as_and_continues` — **Review 004 P2-2** (Save As,
    then continue button without doc path; typed SAVE without doc path; Ctrl+S with doc path; cancel
    Save As keeps the prompt truthful; saved file validated via core).
13. `sheet_tabs_switch_spaces_update_scale_and_pick_paper_entities` — **schema-10 tabs** (opens
    `ui0-model-sheet.scarpa` on Model/1:1 with 2 sheets; Model edit/selection/tool preserved or
    cleared sensibly across tab switch; Layout1 fits the page, View 1:100, status Paper; paper
    titleblock line picked in sheet coordinates; A102 View 1:1; invalid index ignored; Model/Paper
    toggle returns to Model and last sheet; sheet-tab paint/pointer/zoom path runs without errors).
14. `sheet_tab_drawing_targets_paper_space_and_sheet_commands_create_sheets` — **schema-10 drawing
    & commands** (`SHEET USE`; TEXT + LINE on sheet tab create paper entities via `sheet_id` while
    model space stays 8; MOVE/COPY/ERASE of a paper line in paper coordinates; off-page paper text
    refused typed; Model tab TEXT creates model entity; `SHEET NEW B201 297 210` via sheet.create
    and switches tab; duplicate/invalid names/sizes refused; **`SHEET NEW ... 297 210 junk` and
    3-token form rejected typed (`unexpected extra arguments` / `missing height_mm`) with no sheet
    created**; `SHEET LIST/USE` id/name/index/error; `VPORT LIST` shows vp1 1:100; `VPORT SET`
    honest deferred message with zero change; `VPORT` on Model typed error; `UiAction::NewSheet`
    creates `layout4`; PLOT active sheet; persisted paper entities verified via core export-json).
15. `migrated_schema9_example_keeps_model_display_and_default_layout_tab` — **schema-9 migration**
    (271 model entities unchanged, default `layout1`/`vp1` full-page 1:1 fields, report counts
    unchanged, transformed entities identical within 1e-6 mm, Layout1 tab composes on white page at
    View 1:1 with no paper entities/inbox errors, switch back to Model/1:1).
16. `view_tab_strip_scrolls_many_sheet_tabs_so_active_and_plus_stay_reachable` — **P2-3 tab
    overflow** (injects 24 long-named sheets; 24 tabs overflow the strip; switching to the last
    sheet auto-scrolls it into view (`offset < 0`, `max_offset > 0`); rendering all tab buttons and
    `‹`/`›` overflow controls adds no errors; scroll actions clamp at both ends; switching back to
    Model brings the first tab into view).
17. `preferences_open_close_focus_esc_theme_persists_and_missing_speech_is_honest` — **Preferences
    entry/focus/settings/missing binary** (missing settings file → WARN `SETTINGS` `skipped` row +
    defaults; `PREFERENCES` opens; `SCARPA_SPEECH_EXE` missing → clear Missing message, no fake
    model rows/download; focus ring lists close/theme/refresh/language/cleanup/vocab/speaking/
    storage/command-line; Tab×3 reaches theme light, Enter applies + atomically saves valid
    `scarpa.settings/1` theme light with no temp siblings; direct Download action is a typed
    `SPEECH` error and no job; Esc closes even with ring active; `PREF` alias, status toggle close,
    `Ctrl+,` reopen and Esc close).
18. `corrupt_settings_fall_back_and_next_save_replaces_atomically` — corrupt JSON at boot → typed
    `SETTINGS` ERROR row (`failed`, "invalid", "using defaults", "atomically"), defaults apply; next
    theme change replaces the corrupt file with valid JSON and no temp leftovers.
19. `settings_env_override_loads_saved_theme_at_startup` — `SCARPA_SETTINGS_PATH` overrides the
    default path; saved light theme applies to the first frame; valid settings adds no Inbox row.
20. `preferences_mock_speech_catalog_active_remove_and_voice_info` — mock `scarpa-speech.cmd`
    through `SCARPA_SPEECH_EXE`: catalog parsing (3 models, contract + real-shape fields), active
    model, status disk bytes, `info` JSON engine/voices, focus items for Download/Set active/Remove;
    language/cleanup/speaking/vocabulary-note edits persist; Set active writes CLI marker +
    `speech.model_id` + updates active; Remove active writes CLI marker, clears active honestly in
    UI + settings and echoes no active model.
21. `preferences_download_progress_cancel_and_install_flow` — mock slow download: job tracked,
    JSON progress lines update downloaded/total/stage (750/1000, `downloading`), focus order swaps
    Download→Cancel; Cancel marks the job `cancelling` immediately (disabled `Cancelling…` not
    focusable, all other model actions locked) and the background worker invokes `models cancel
    <id>` marker, kills after grace and removes the job, echoing cancellation; quick second
    download refreshes installed state from CLI list without auto-activation and leaves existing
    active/settings unchanged.
22. `preferences_active_model_honesty_reconciles_status_and_never_false_green` — **Review 008b
    P2-2**: `models status` active wins over stale list flags; selected missing qwen while whisper
    is installed+CLI-active shows `SelectedUnavailable` warning (not ok/green), no row
    `row_is_active`, one deduplicated `SPEECH` inbox warning, Set active offered; Set active
    whisper while status still reports parakeet yields `NotActiveInCli` warning mentioning
    parakeet; status catching up to whisper yields the sole green Active state and hides Set
    active on that row; removing selected whisper while the CLI lists parakeet active clears
    in-memory + persisted `speech.model_id` to `""` with “no active model” echo and warning
    `NoSelection` (no auto-fallback), leaving CLI-active parakeet not shown as selected ACTIVE;
    **Review 009b P2-2**: asserts the Inbox has no stale SPEECH Warning mentioning the removed
    whisper model (selection is cleared + persisted before refresh_speech derives state).
23. `preferences_download_busy_locks_controls_and_job_survives_refresh_error` — **Review 008b
    P2-3 + busy lock**: slow download makes only Cancel focusable (disabled Download/Set
    active/Remove omitted from focus); direct `PrefDownload`/`PrefRemove`/`PrefSetActive` calls
    are refused with typed `SPEECH` errors and no CLI markers/settings change; corrupting the
    catalog then `PrefRefreshSpeech` yields `SpeechState::Error` while the job remains tracked,
    Cancel stays focusable outside the catalog; Cancel works from the Error state (job carries
    spawn-time exe/models dir), duplicate Cancel echoes already-in-progress, Remove stays
    blocked, cancelling hides `pref-model-*` from focus, background worker removes the job with
    marker + honest echo; restoring the catalog unlocks Download/Set active/Remove again.
24. `preferences_file_present_false_model_unavailable_and_set_active_refused` — **contract pod
    file_present/size mismatch**: list has parakeet `installed:true, active:true,
    file_present:false`; real status has `active` id + `active_path:null` + `active_problem`
    size-mismatch reason + `installed[].file_present:false`/recorded size; Ready has
    status_error None, raw flags kept but `is_usable()` false, `active_model` None,
    SelectedUnavailable warning, two Inbox warnings (selected missing/size + active not usable),
    focus offers Repair download/Remove and `Set active` on usable whisper but not parakeet;
    direct `PrefSetActive` refused typed with no CLI marker/settings change; `PrefDownload`
    starts a repair job (echo “repair”) which cancels cleanly.
25. `preferences_models_status_failure_is_typed_deduped_and_keeps_catalog` — **contract pod
    status failure**: invalid `models status` JSON yields Ready with `status_error: Some`, list
    rows retained (3 models, list active fallback), status defaults not faked, one typed
    `SPEECH` Error Inbox row (`failed`, message names models status + catalog-only fallback),
    repeated failing refresh deduplicates; list `file_present:false` still makes selected model
    SelectedUnavailable, blocks Set active and offers Repair even while status fails; status
    recovery clears `status_error`, applies `disk_used_bytes` (456) and `active_problem`, keeps
    the historical Error row once and preserves `file_present:false` from status/list.
26. `start_state_home_no_plan_examples_new_open_recent_clear_and_home_command` — **Start state**:
    no-arg launch = Start (no working bytes/file, no viewport, no doc path, 9 gallery entries,
    clean Inbox, Start focus order); `CIRCLE`/`SAVE`/`PLOT`/`LAYER` refused typed with “no plan
    open — run NEW, OPEN <path>, or pick an example”; NEW creates blank A3 (layer 0 + Layout1,
    working temp file) and dirty HOME confirms (N keeps plan, Y returns to Start and removes
    working temp file); missing recent click reports typed OPEN error and stays Start; Open path
    field + Open action opens 271-entity plan and persists recent front (exact dedupe); Clear
    recent empties + persists.
27. `start_state_example_open_save_as_guard_and_corrupt_missing_examples` — **examples**: opening
    `ui0-model-sheet` holds unsaved copy (`doc_path` None, title = manifest title, 8 entities,
    2 sheets) with source bytes unchanged and not recorded recent; explicit SAVE to source refused
    typed and source byte-identical; SAVE to user path adopts it + records recent; explicit
    corrupt/missing example bundle yields typed OPEN Error rows and stays Start with no working
    bytes/file.
28. `start_state_manifest_fallback_home_flag_and_invalid_recent_warnings` — **fallback/capture
    flag/settings**: missing gallery manifest lists raw `raw-study.scarpa` with typed `GALLERY`
    Warning row; `--home` forces Start even with a valid plan path (no working file), empty Open
    path reports typed error, then Open path works; invalid `recent_plans` entries load valid
    entries only with `SETTINGS` Warning rows.
29. `window_title_tracks_start_new_open_save_dirty_and_home` — **dynamic native title**: gpui
    `window_title()` helper tracks Start `Scarpa` → NEW `Scarpa — <blank>.scarpa` → edit adds
    ` *` → SAVE-as clears marker and names destination → OPEN `Scarpa — current.scarpa` → dirty
    ` *` → Save-As `Scarpa — renamed.scarpa` → HOME `Scarpa` → example open
    `Scarpa — <example title>`.
30. `csd_fallback_titlebar_only_when_client_decorations` — **Linux CSD fallback**: with default
    `Decorations::Server` `scarpa-csd-titlebar` debug bounds are absent; simulating
    `Decorations::Client { tiling }` renders the fallback bar (width > 500, height ≈32) plus
    `scarpa-csd-min`/`-max`/`-close` controls (heights 30–32, widths ≥34); simulating back to
    `Decorations::Server` hides the bar again.
31. `boot_ok_marker_written_once_after_first_frame_with_data_dir_override` — **boot-ok marker**:
    per-test nested `ShellOptions.update_data_dir` override (no global env, real user dir
    untouched); marker absent right after first render, exists after
    `window.simulate_next_frame(cx)` with exact
    `{"schema":"scarpa.update.boot-ok/1","version":"<SCARPA_VERSION>","at":"<UTC Z>"}` JSON
    (UTC length/shape), no temp sibling in data dir; sentinel overwrite + second render/next
    frame runs zero callbacks and leaves marker untouched (write once per launch).
32. `native_window_chrome_tracks_theme_changes` — **DWM chrome request path**: first render
    applies dark Tokyonight `NativeChrome`; `ThemeToggle` applies light Catppuccin;
    `PrefSetTheme(Dark)` returns to dark (gpui test platform has no raw HWND, so
    `apply_native_chrome` is a safe no-op and the tracked last-applied style proves render
    invokes it on startup and theme changes).

Real-message evidence (scripts in `loop/ui/capture/`, plus a temporary quit script): posted
`WM_CHAR`/`WM_KEYDOWN` sequences created 9 entities through Blood, selected by kind, produced Error
Inbox/history rows, entered keyboard focus ring (Plot ring, palette-header ring), and built the
confirmation strips; real mouse clicks switched tabs/theme, collapsed Properties, toggled OSNAP,
turned layer `walls` off via `layer.set`, opened the register popover, isolated proposed, switched
Paper, entered Clean Screen, and accepted 271 proposed entities. Posted `WM_CLOSE` on a dirty plan
kept the process alive with the `Discard edits & QUIT` strip; confirming with `Y`+Enter exited 0.

## Honest gaps / deferred to the follow-up slice

- **Start state / gallery / portability follow-ups.** OS native file dialogs stay deferred (Start
  uses the in-app path field + Open button; QAT Open is disabled in Start and Ctrl+O explains the
  field). Drag-and-drop open and double-click `.scarpa` association beyond the installer hook are
  deferred. Gallery cards are text/meta only — no rendered SVG thumbnails/preview. Recent paths
  are exact strings (no canonicalisation; symlinks/case aliases can appear separately); only the
  newest 5 are shown (8 stored). `HOME` is implemented as an explicit command/confirm flow; there
  is no dedicated QAT Home button (New/Open/theme/status/Preferences stay active in Start).
  Packaging (`tools/xtask`) generation of the installed flattened `gallery.json` is outside
  `loop/ui` and was not edited here (the UI consumes either repo `source_path` entries or
  installed `file` basenames). macOS 15+/Linux x64 gpui builds/runtime, macOS `open`/Linux
  `xdg-open` execution, system TTS/transcribe, and non-Windows shell-script speech test mocks
  were not run on this Windows x64 host; cross-platform paths, exe names, folder-open programs
  and binary discovery are pure-tested for all three OS rules. `--version` reads repo-root
  `VERSION` when present (this checkout has `VERSION` = `0.1.0`, also the Cargo package
  version). Updates Preferences surface remains deferred to the follow-up slice after
  `loop/update` lands (no network at launch; `platform.updates_dir` is ready). The first-launch
  `boot-ok.json` marker is implemented and runtime-verified as described above; `loop/update`'s
  `spawn_ui` now passes `SCARPA_UPDATE_DATA_DIR=<resolved data dir>` on relaunch (including
  custom `--data-dir`). **Titlebar theming on macOS/Linux is deferred:** the Windows DWM dark flag +
  caption colours follow the app theme, while macOS/Linux native titlebars follow the
  system/WM theme (no per-app recolour); neither macOS nor Linux runtime was executed here.
- **Preferences / speech follow-ups.** Preferences configures models and saves speech/voice
  preferences, but the drafting shell does not yet run ASR/listening or TTS playback: the speaking
  toggle saves `voice.enabled` only and says playback is not wired; there is no Push-to-talk,
  transcript/cleanup execution, or phone relay wiring in this shell yet (those live in
  `scarpa-speech` / agent / relay slices). Voice engine/voice are read-only displays from `info` /
  settings — no voice picker or "test voice" button; `voice.engine`/`voice_id` can only be seeded
  through the settings file. Vocabulary is a single note edited through the command line (via
  `Edit note in command line…`; capped at 8,192 characters, shared with the parser/save cap), not a
  vocabulary file list editor, and it is not yet passed to an engine from the shell. Cleanup style
  is saved/displayed with its description but cleanup itself is not invoked from the shell.
  Licence/attribution/source URLs are shown as text (no clickable external-browser links); long
  unbroken URL/name tokens are clipped by `overflow_hidden` rather than soft-broken at arbitrary
  characters (wrapped rows remain full-height). **Still synchronous:** catalog/status/info
  refresh (`refresh_speech`) and `models list/status/info` run subprocesses on the UI thread with
  no timeout (panel open / Refresh status / post-action refresh); only cancellation’s `models
  cancel` + grace wait + kill moved to a worker thread. If `models cancel` itself hangs, the job
  stays `cancelling` with controls locked until that subprocess exits; closing the shell still
  reaps live download children. The fallback kill uses `Child::kill` (not a Windows process-tree
  job object), so a `.cmd` wrapper’s descendant process (e.g. `ping` in the test mock) may outlive
  the killed wrapper briefly; real `scarpa-speech.exe` is a single process. One download at a
  time; if a cancel marker is not observed within the 600 ms grace period the child is killed and
  a `.part` sibling may remain until a later cancel/status cleanup (surfaced honestly in the echo;
  `models status --json` `in_progress`/`orphan_files` lists are still not displayed — only
  `installed[]` file_present/recorded size, active/active_path/active_problem and disk usage are
  consumed). `models status` failures are now surfaced as a deduplicated typed `SPEECH` Error row
  and warning UI state (catalog stays usable; active line refuses green while unverified), and
  `file_present:false` (missing file or size mismatch) is treated as unavailable everywhere
  (`active_model`/row ACTIVE/Set active/storage count) with repaired Download allowed; the UI does
  not separately compare catalog `size_bytes` against `installed[].size_bytes` (it relies on the
  CLI's `file_present` + `active_problem`), and there is no explicit “verify SHA-256” UI action.
  `models_dir` has no UI editor (env/settings only), no orphan/partial file cleanup UI,
  and the panel has no per-section collapse/tabs (single scrollable body with a sticky scroll
  hint). First run without a settings file intentionally adds a WARN `SETTINGS` Inbox row;
  unknown/forward JSON fields are ignored by design, schema other than `scarpa.settings/1` is
  refused as corrupt, UTF-8 BOM is tolerated, and settings file (64 KiB), vocabulary note
  (8,192 chars) and scalar field (1,024 chars) caps are enforced on load/parse/save/edit. The
  phone page’s `S.proposalAck` prototype-key finding (Review 008b P2-7) belongs to the relay
  slice; the UI Preferences state uses Rust maps and needs no change. The real release
  `scarpa-speech.exe` appeared during the follow-up and is captured in
  `ui0-preferences-real-cli.png`; the mock capture assets in `loop/ui/capture/mock-speech/` remain
  for installed/active/downloading states without network access. Installing a real multi-GB model
  end-to-end (network download, checksum verify, real ASR/TTS playback) was not run in this UI
  slice.
- **High-luminance Paper colour mapping** now uses fixed dark `PAPER_INK`; mid-tone layer colours
  that clear 3:1 on the sheet keep their layer colour, so Paper mode is a display proof, not a
  final plot-style mapping.
- **Token delta in DESIGN.md.** `DESIGN.md` lines 41–52 were updated in commit `4279029` with the
  review-003 contrast tokens (light/dark muted, light focus, screen PROPOSED, paper ink/selection/
  hover). This Review 004 follow-up adds one more screen-only override, `proposed_paper = #5B21B6`
  for PROPOSED ghosts on a white paper sheet (dark model `#A78BFA` was 2.53:1 on paper); that row is
  documented here and shown in the UI legend/popover, and can be added to DESIGN.md's table in a
  design-doc edit. Print/SVG PROPOSED remains `#7C3AED`.
- **Accessibility OS focus.** AccessKit roles/labels/state/tab-stop flags and the visual focus ring
  are in place, but real OS focus stays on the command line; Narrator/UIA focus does not follow the
  custom ring. Real Narrator/UIA and IME sessions were not run. The viewport/command-line semantics
  are on wrapper elements (Canvas/TextInput), not separate virtual children per entity/caret.
  Status `st-model` / `st-paper` accessible names are stable toggle descriptions (they describe
  Model vs sheet page and never include the active sheet's name/size/scale).
- **Ribbon depth.** Insert and Annotate remain honest notes (blocks/xrefs/underlays, dimensions/
  leaders/hatches are UI-2). Output has SVG plot + `SHEETS · SPACES`; PDF/DXF export, plot styles
  and a plot dialog are later. Sheet layouts/tabs and 1:N viewports are now real (schema 10); sheet
  rename/delete/reorder and page-setup dialogs are deferred. PLOT default path is a convenience for
  this slice.
- **Schema-10 viewport UI.** Viewports are painted and listed (`VPORT LIST`) but cannot be created,
  dragged, resized, rotated, scaled, locked/unlocked or deleted from the canvas or a dialog; the
  command line returns an honest deferred message for `VPORT` edits while the backend
  `sheet.viewport.create/set/delete` commands are available to the agent. No viewport selection,
  grips, frames or faint-frame overlay toggle (paint is deliberately plot-faithful: no viewport
  frames are drawn, matching `scarpa-loop render`). Model entities are not directly pickable or
  snappable through a viewport on a sheet tab (paper entities are pickable/snappable; typed `SELECT
  id` can still select a model entity by id and show it transformed through the viewport). Viewport
  `locked` is parsed/displayed but has no editing UI to lock against. No annotative scaling:
  model-space text/heights scale uniformly by 1/N as geometry (not annotation objects); paper
  entities are 1:1 on the sheet. No per-tab camera memory (switching tabs refits model extents/page).
  The view tab strip now scrolls horizontally (wheel, auto-scroll active tab, `‹`/`›` buttons when
  >3 sheets) instead of clipping tabs/`+`; it has no dropdown sheet menu or keyboard focus-ring
  entries for the tab strip/scroll buttons (tabs switch by click or `SHEET USE`), and the Output
  ribbon still lists only the first 3 sheets (`+N more` note). Sheet creation from the UI uses
  default paper and `layoutN` id (`+`/New sheet) or typed `SHEET NEW name [w_mm h_mm]` (rejects
  missing height/trailing tokens); there is no sheet-creation dialog, rename/delete UI, or
  sheet-list palette. Multi-sheet plot batch/plot all sheets is not exposed; PLOT renders the
  active sheet on a sheet tab and the first sheet on Model tab. Mixed-space selections are allowed
  through typed `SELECT` across spaces; modify previews ghost only active-space entities and
  coordinate deltas apply numerically in each entity's own space.
- **Proposals.** Agent proposal cards (actor, command summary, affected ids, diff, register delta,
  ghost toggle, Reject, Edit) are UI-1. This slice lists PROPOSED entities (first 14 + count, body
  scrolls) and offers Accept one / Accept all.
- **Grips.** Display only (capped, hidden-layer skipped); no grip stretch/move/rotate/scale/mirror.
- **Text rendering.** GPUI shaping at a world-scaled font size is a display approximation: 0°/180°
  horizontal, 90°/270° stacked glyphs, arbitrary rotations drawn horizontally (viewport transforms
  add rotation to text angles; paint still only special-cases 0/90/180/270). Blood remains the
  metric authority; rotated/paper-parity text is future work. Ellipse/spline preview/paint/pick uses
  adaptive flattening with documented caps (depth 12 / 4096 segments; extreme curves beyond the cap
  are approximated for display only — exact length/page checks remain Blood's 50 µm flatten). The
  ellipse step formula gives an analytic sagitta bound; spline subdivision is a midpoint/quarter
  flatness heuristic, not a proved convex-hull bound — tests check dense reference deviation on
  six-control open/closed cubics and on the 1024-control test wave (≤1.25× tolerance), but a
  pathological high-curvature 1024-control spline can still exceed the tolerance before the segment
  cap, and per-pointer-move flattening cost on such curves was not benchmarked. Text bbox/picking is
  approximate (unrotated box).
- **Pan modifiers.** Middle-drag and `PAN`/`P` work; Space-drag pan is not implemented because Space
  on an empty command line is Enter/repeat and Space inside arguments must stay typeable.
- **Drafting aids.** Running snaps are all-or-nothing behind OSNAP (no right-click settings dialog
  or per-snap sheet). Object-snap tracking is the simplified acquired-point alignment (up to four
  acquired points), not full multi-point AutoCAD tracking. F9 uses adaptive grid spacing. Dynamic
  input boxes are live readouts/highlighting while typing stays in the command line (no in-canvas
  field focus or Tab between boxes). Ortho Shift override is implemented/tested by unit logic, not
  a real held-Shift capture. Perpendicular snap requires a base point.
- **Layers.** Current layer + visibility/lock toggles use `layer.set` when present; creating a layer
  is typed `LAYER NEW name [color] [lineweight] [linetype]` (first optional colour, then optional
  lineweight, then optional linetype; trailing junk rejected). No palette new-layer form, rename or
  delete.
- **Selection.** Window/crossing marquee is idle-only; `SelectForModify` uses click pick + typed
  selectors. Selection-cycling rows are keyboard-reachable once the picker is open (Tab ring/Enter)
  and rendered from the same action closures; opening the picker itself is pointer-driven. Locked
  layers allow hover/pick and the backend refusal lands in the Inbox.
- **Command line.** IME composition is implemented (`replace_and_mark_text_in_range` underlines
  marked text) but no real IME session was available. Mouse drag-select/click-to-position caret are
  not implemented (keyboard editing, Ctrl+A, Ctrl+V paste path, Home/End are). History is
  session-only. Scripted `bulges_mdeg` syntax is not exposed for `PLINE` (interactive PLINE is
  straight segments; imported/exported bulge data renders/hits/picks correctly and the curves
  fixture covers it). Scripted `TEXT x,y [height_mm] text` treats a numeric token right after the
  point as height by design (help now says so); interactive TEXT asks separately. `F` aliases OFFSET
  because FILLET is not in this slice.
- **Error Inbox.** In-memory for the session (cleared on OPEN/NEW confirmation); no copy/export
  report, persistence, or `app.errors.list` agent query. PLOT render stderr is surfaced; stderr
  warnings from import/export/report/exec are surfaced only through `exec_chain` where present.
  `Info` severity is unused. Clicking a row without an affected plan entity only echoes a note.
- **Confirm strip / dialogs.** The unsaved-changes strip is inline and blocks every non-confirm
  action (see Review 004 P2-1 above). Allowed input while pending: Y discard, N/Esc cancel, Enter on
  the focused confirm control, the strip's Cancel / Discard / Save(-As)-then-continue buttons, typed
  `SAVE [path]`, and Ctrl+S (save-then-continue). QAT Save/Save As, File dialogs opened from other
  controls, HELP, F-keys and Ctrl shortcuts other than Ctrl+S are blocked. Save-then-continue
  without a doc path opens Save As and continues the pending action after a successful save;
  cancelling Save As or a failed save leaves the prompt pending because the plan is still dirty
  (tested with gpui's simulated path prompt). The real native Windows Save As dialog was not
  exercised in a desktop capture. Window-close guard was exercised via posted `WM_CLOSE` on a debug
  build (not in automated tests); `allow_close` state transitions are tested. There is no extra
  unsaved-changes prompt on app quit after `force_close`, and smoke mode intentionally bypasses it.
- **Boot fallback if the core cannot even create a blank plan.** Startup OPEN failure (missing,
  malformed, corrupt) falls back to a validated blank plan and is tested. If `import-sensed` itself
  fails (core missing/broken), the shell cannot create any valid working copy: it marks itself
  dirty, logs a `startup` Error Inbox row and every SAVE is refused with a typed error preserving
  the destination. That fully-unavailable-core path is covered at the save-guard level (empty
  working bytes) rather than by an automated test with a deliberately broken core binary.
- **File replace durability.** Windows uses `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)` after
  `sync_all`; it does not preserve explicit destination ACLs/attributes as `ReplaceFileW` would, and
  a hard crash mid-write can leave a hidden `.name.tmp-<pid>-<n>` sibling (destination intact). The
  POSIX fallback uses `rename` without a directory fsync and was not run here. SAVE re-validates the
  exact bytes through a temp candidate before replacing, so 0-byte or malformed working data cannot
  overwrite a destination.
- **Status/Properties scope.** Status View is the active sheet viewport scale (`View 1:N`) or `1:1`
  on Model/empty sheet; the ZOOM echo still reports camera zoom. Right-click toggle settings sheets,
  sheet rename/delete, and palette dock/auto-hide/close (beyond collapse) are not implemented.
  Properties shows provenance, `Space`, `DERIVED` display tags and a `Not claimed` count; per-field
  `DECLARED`/rule-id badges are deferred. Register chips show `not claimed: <clause count>` rather
  than the full clause text (full text is in the popover).
- **Density/typography.** Chrome still runs compact at 9–10.5 px labels and 17–24 px rows vs
  DESIGN's 11–13 px / 24–32 px guidance; headings are uppercase/semibold rather than using a numeric
  letter-spacing token (gpui 0.3.0 exposes no tracking helper used here). Raising the scale and
  tracking is UI-3 polish once layout budgets are measured.
- **Native dialogs / OS integration.** Open/Save As dialogs are wired via `prompt_for_paths` /
  `prompt_for_new_path`; Save As continuation is tested with gpui's simulated path prompt, but the
  real Windows file dialogs and Open-dialog selection were not exercised on the desktop. Copy
  register line uses gpui clipboard but was not verified against an external reader. Native OS
  titlebar is retained on Windows/macOS and where Linux server-side decorations are provided;
  the only app-drawn chrome is the 32 px Linux CSD fallback bar shown exclusively when
  `window.window_decorations()` is `Decorations::Client` (e.g. GNOME Wayland refusing SSD) —
  native Windows/macOS have no custom titlebar/drag region. No macOS/Linux window or app icon
  integration was executed on this Windows host; no Windows toast/taskbar integration.
- **Test-gate binary dependency.** `locate_core` requires `build/scarpa-loop.exe` (or
  `SCARPA_LOOP_EXE`); `scripts/loop-test.ps1` is outside this change's allowed files, so the UI
  tests still need the Blood binary built first (clear error message if missing). No skip was added
  to tests.
- **Fonts/symbols.** IBM Plex Sans/Mono only (OFL licence copied). Noto Sans Math/CJK fallback not
  bundled. Icons are words plus simple marks (`–`/`+`, `∠`, `·`), not a Phosphor/custom CAD glyph
  set.
- **Scale/perf.** No display-list tile cache; each frame rebuilds GPUI paths and text shaping for
  visible entities (adaptive flattening limits chord counts). Process-per-action round trips are
  tens of ms per edit. 10⁵+ budgets and frame-time bench are UI-3. Backend drift is handled at
  startup catalog level; the missing-command fallback is unit-tested at message/status level, not
  against an old binary. Windows 11 only was built/run.
