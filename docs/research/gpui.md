# GPUI research — Zed's Rust UI framework for the Scarpa drafting shell (gpui 0.3.0, Windows)

**Scope and method (2026-12-31).** Can Zed Industries' GPUI carry the native AutoCAD-convention
shell of [DESIGN.md](../../DESIGN.md) and [ui-plan.md](../paper-loop/ui-plan.md): window, 2D plan
viewport, command line (text/IME/clipboard), palettes, Error Inbox, Accessibility? Sources:
[gpui.rs docs](https://gpui.rs/docs/), [crates.io](https://crates.io/crates/gpui/0.3.0), the
[zed-industries/gpui](https://github.com/zed-industries/gpui) repo, the **0.3.0 crate source**
(`gpui`, `gpui_platform_windows`, `gpui_renderer_d3d11`) and
[`loop/experiments/gpui-spike/`](../../loop/experiments/gpui-spike/README.md). gpui.rs docs track
`main` and sometimes outrun 0.3.0; "verified" = built and run here.

## 1. Version, licence, status

| Item | Value |
| --- | --- |
| Crate / version | `gpui` **0.3.0**, published 2026-12-09; prior line 0.2.0/0.2.2 (Oct 2025) |
| Licence / status | Apache-2.0; **pre-1.0**, active, breaking changes per release; **no MSRV**, tracks latest stable (edition 2024; built with rustc 1.101.0) |
| Repository | Separate repo `zed-industries/gpui` (~9.4k stars, 521 open issues, pushed 2026-12-31) |
| 0.3.0 crate split | `gpui` (UI types) + `gpui_platform` (OS selector) → `gpui_platform_windows` + `gpui_renderer_d3d11` on Windows; wgpu/Metal renderers elsewhere; upgrade together |
| Platforms | macOS (Metal), **Windows** (Win32 + Direct3D 11 + DirectWrite), Linux/FreeBSD (X11/Wayland), web (WASM; multithreaded default needs nightly), iOS experimental |

**Windows (verified in source and the spike).** `gpui_platform_windows` owns Win32 windows and
the message loop, a DirectWrite text system (`IDWriteFactory5`), IME (`WM_IME_*`,
`ImmSetCompositionWindow`), Win32 clipboard and `IFileOpenDialog`/`IFileSaveDialog`. It needs
MSVC build tools + Windows SDK; a **release** build compiles HLSL shaders with the SDK's
`fxc.exe` (debug builds do not; override via `GPUI_FXC_PATH` or `GPUI_SHADERS_DIR`; found
automatically here). Rendering is Direct3D 11 with DirectComposition and device-lost recovery.

## 2. Core API model, mapped to the shell

- **Application / window.** `gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed).run(|cx: &mut App| …)`;
  `cx.open_window(WindowOptions { … }, |window, cx| cx.new(|cx| Shell::new(…)))` returns a
  `Task<Result<WindowHandle<V>>>`; `Window` sits alongside `App`/`Context<T>`.
- **Entities, contexts, invalidation.** `cx.new(|cx| …)` → `Entity<T>`; `read`/`read_with`,
  `update(cx, |state, cx| …)`; `WeakEntity` breaks cycles. `cx.notify()` invalidates only
  dependents and runs `cx.observe`; `cx.emit(event)` + `EventEmitter` feed `cx.subscribe` after
  the outermost update (spike: `CommandSubmitted`). **GPUI is reactive, not a game loop:** it
  paints on invalidation, or continuously while `window.request_animation_frame()` is called.
- **Views and elements.** `Render` for retained views (root `Shell`), `RenderOnce` for builder
  components; `div()` with Tailwind-like `Styled` methods (`.flex()`, `.gap_3()`, `.px_3()`,
  `.bg(hsla)`, `.font_family(…)`, `.overflow_hidden()`), `.child`, `.children`, `.when`.
  Low-level painting is `canvas(prepaint, paint)` or a custom `Element`
  (`request_layout`/`prepaint`/`paint`) calling `window.paint_path`, `paint_quad`,
  `paint_image`.
- **Actions, key bindings, focus.** `actions!(scarpa_command_line, [Submit, Backspace, …])`;
  `cx.bind_keys([KeyBinding::new("enter", Submit, Some("ScarpaCommandLine"))])`; widgets declare
  `.key_context(…)` and `.on_action(cx.listener(Self::submit))`. Two 0.3.0 traps:
  **`KeyBinding::new("secondary-a", …)` panics** (`secondary-` resolves only in dynamic
  `KeyBinding::load(…, cx)` — spell `ctrl-` on Windows), and unregistered bindings fail
  silently. Focus: `cx.focus_handle()`, `.track_focus(&handle)`, `window.focus(&handle, cx)`,
  `handle.is_focused(window)`; focus gates key dispatch and text input.
- **Mouse, wheel, pointer.** `.on_mouse_move/down/up/exit`, `.on_scroll` (0.3.0 renamed
  `on_scroll_wheel`), `.on_click`, `.on_hover`, `.cursor(CursorStyle::…)`. `ScrollEvent { position,
  delta: ScrollDelta::Lines|Pixels, … }`; `MouseMoveEvent { position, pressed_button, modifiers }`;
  positions are logical window pixels. Verified: crosshair tracking, cursor-anchored wheel zoom,
  middle-drag pan.
- **Text input, IME, clipboard.** No stock text field: implement `EntityInputHandler` and call
  `window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx)` in paint; shape the
  line with `window.text_system().shape_line(…)`; paint caret/selection.
  Typed characters, paste and IME commits arrive in `replace_text_in_range(range_utf16, text)`;
  `replace_and_mark_text_in_range` + `marked_text_range` handle composition (spike underlines
  marked text); `bounds_for_range` places the candidate window. Clipboard:
  `cx.read_from_clipboard()/write_to_clipboard(ClipboardItem::…)`. Windows `WM_CHAR` →
  `replace_text_in_range` verified; a real IME session was not available.
- **Menus and file dialogs.** `cx.set_menus([Menu::new(…).items([MenuItem::action(…), …])])` with
  `cx.on_action`; `cx.prompt_for_paths(PathPromptOptions { files, directories, multiple, prompt })`
  → oneshot `Result<Option<Vec<PathBuf>>>`; `prompt_for_new_path` for Save. Not exercised — the
  design prefers its own ribbon/command line.
- **Accessibility.** AccessKit 0.24 (`accesskit_windows` 0.34 → UI Automation): `.id()`,
  `.role(Role::Button|…)`, `.aria_label()`, `.aria_toggled()`, `.tab_stop(true)`,
  `.on_a11y_action(…)`; custom Elements add `Element::a11y_synthetic_children`. Roles add no
  keyboard behaviour — Tab order and focus rings are ours. Not yet verified with Narrator/UIA;
  the Error Inbox needs a real UIA test.
- **Theming.** No theme engine: plain `Hsla`/`Background` values, inherited text styles and
  `window.appearance()` for OS dark/light. Tokyonight maps 1:1 to a `Theme` struct
  (`src/theme.rs`); Catppuccin light is a second table.
- **Fonts.** `cx.text_system().add_fonts(vec![Cow::Borrowed(include_bytes!(…).as_slice()), …])`
  registers TTFs with DirectWrite; `.font_family("IBM Plex Sans")` / `font("IBM Plex Mono")`
  select them (`all_font_names()` confirmed both; six unmodified OFL TTFs, 1.18 MB, embedded by
  the spike). **Rotated / paper-scale drawing text** with SVG/PDF metric parity is not a UI-text
  job: Blood keeps the metric source and the viewport needs its own glyph-run paint path
  (skrifa/parley outlines or a size-indexed atlas), as [rendering.md](rendering.md) requires.
- **Viewport painting.** `PathBuilder::fill()` / `PathBuilder::stroke(px(w))`, `.dash_array(&[px(6.), px(4.)])`,
  `move_to/line_to/curve_to/arc_to/close`, fed to `window.paint_path(path, colour)`;
  `paint_quad(quad(…))` for crosshair arms, pickbox, grips, bars. GPUI bins monotone curves into
  device-pixel tiles and both D3D11 and wgpu renderers rasterise tiles in a GPU pass computing
  per-pixel winding/coverage from curve crossings (Slug-style; `path_tile_fragment` in
  `shaders.hlsl`) — analytic coverage, not MSAA triangles. Promising for ISO pens, but
  **accuracy against the linework card (0.0075 px / 1/255 on 0.49–1.32 px pens) is unmeasured**.
  No pixel-snap API; coordinates are `f32` logical px (`Pixels::as_f32()`), so the f64-world →
  subtract origin → f32-pixel camera, culling, clipping (`overflow_hidden` content mask) and
  retention are ours.
- **Async and background work.** `cx.spawn(async move |this, cx: &mut AsyncApp| …)` with
  `cx.background_executor().timer(Duration)` and `cx.spawn_in(window, …)`; `Task` is awaitable
  or detached (the spike's smoke auto-close and delayed demo pointer are tasks).
- **Testing.** `#[gpui::test]` with `TestAppContext` drives entities/events without a window;
  `VisualTestContext::from_window(handle, cx)` wraps a simulated window with
  `simulate_input`/`simulate_keystrokes`/`run_until_parked`; `capture_screenshot` calls
  `Window::render_to_image()`. Tests own their app, so register fonts and bindings in setup. The
  spike's 15 tests pass in ~0.2 s, including a simulated window that types
  `line 100,100 500,100` + Enter, checks `line-1` is added and selected, then tests Backspace
  and Enter-repeat. Simulated input does not exercise native text services or screen readers.
- **Hot reload.** Opt-in `hot-reload` feature (`subsecond` + Dioxus devtools) that only
  activates under `dx serve --hot-patch`; experimental, not used.

## 3. Spike results (measured)

`loop/experiments/gpui-spike` (gpui `=0.3.0`): Tokyonight window; 8 m × 5 m sample plan (polyline
walls/partitions, segment, quarter-circle door arc, two circles, fill, one PROPOSED ghost);
selection halo + grips; hover; crosshair + pickbox; wheel zoom; middle-drag pan; command line
with echo/history and six commands; status row. Machine: Ryzen 7 8845HS, RTX 4050 Laptop /
Radeon 780M, 1920×1080 @ 144 Hz, Windows 11, rustc 1.101.0.

| Measure | Result |
| --- | --- |
| `cargo fetch` | 46.8 s; 634 lockfile packages, **241 crates** in the Windows normal tree |
| Clean debug build | ≈ 2 min (deps 110 s); ~8–11 s incremental |
| Clean release build | **227 s** (thin LTO, fxc shaders); 45–52 s per one-file edit; exe 12.4 MB |
| `cargo test` | first run 51.5 s (builds `test-support`); 15 tests in ~0.2 s |
| Window open (release) | 195–349 ms from process start, including font registration |
| Forced-redraw benchmark | 600 frames: p50 **6.95 ms**, p95 **7.55 ms**, max 14.23 ms — paced at 144 Hz for a 12-entity scene; not a 10⁵-entity test |
| Real input | posted `WM_CHAR`/`WM_KEYDOWN` ran `LINE`, `SELECT`, `CIRCLE`, `HELP` via Enter: `ISSUED 8 → 10`, selection/echo updated; posted wheel (2 notches → 1:34 → 1:15) and middle-drag panned correctly |

Screenshots in the spike folder: `spike-screenshot.png` (demo state),
`spike-typed-commands.png`, `spike-zoom-pan.png`. Not exercised: IME composition, clipboard
paste, DPI-change drag, device loss, menus/dialogs, Narrator/UIA, hot reload, other platforms,
path AA accuracy, large-scene budgets.

## 4. Recommendations for the Scarpa shell

**Module layout** (`loop/shell/`, beside `loop/sense` and `loop/eval`): `theme` · `core_link`
(transport, envelope and display-list decoding) · `document` (revision, display list, selection,
inbox) · `command_line` · `viewport` (custom `Element`, camera, retained tiles, pick/hover) ·
`overlays` (palettes, Error Inbox, proposals, register chip) · `shell` (root view, keymap,
window) · `main`.

**Blood ↔ gpui.** Blood remains the only authority for geometry, commands, register, undo and
files. Two transports fit existing repo patterns: a **long-lived child process** (length-prefixed
`scarpa.command/1` + `ChangeRecord` + `scarpa.plan.draw/1` chunks over pipes; restart on crash)
or the **embedded C ABI** already used by the Phase 10 viewer `cdylib`. The child process buys
crash isolation, independent rebuilds and a single-writer model; the embedded library removes
serialisation and gives microsecond calls. Hide both behind `trait CoreClient`, start with the
child process, measure submit→display-list round trip, and move interactive drawing to the C ABI
only if p95 exceeds a few milliseconds. The command line sends the raw typed line and renders
Blood's prompt/options/echo; rubber-band previews stay local and uncommitted. Blocking IPC runs
on the background executor and returns via `AsyncApp::update` + `cx.notify`.

**Viewport: custom Element + gpui paths, not an offscreen texture.** The spike uses `canvas` +
`paint_path`/`paint_quad`; the real viewport should be a custom `Element` (prepaint selects
tiles, paint emits paths, `a11y_synthetic_children` exposes a summary).
Rasterising on the CPU and handing GPUI a bitmap via `RenderImage` + `paint_image`/`img()` is
simpler but flows through GPUI's **sprite atlas** (CPU→GPU tile copies, eviction for large
images) and loses sharpness across zoom/DPR — a placeholder at best. gpui paths keep
zoom-independent geometry, but the 0.0075 px linework bar is stricter than a UI toolkit's
default: gate UI-0 on a coverage comparison for 0.13–0.35 mm pens at 1×–3× DPR; if it falls
short, plan a dedicated GPU stroke pass (painter hook or sibling wgpu surface).

**Widgets and overlays.** Reuse the spike's command-line pattern (`EntityInputHandler` + actions
+ shaping); production adds grapheme-aware editing, mouse selection, scrolling, IME underline,
option lists, history. Palettes dock in a flex row beside the viewport; overlays
sit absolutely inside the viewport; Error Inbox and proposals are scrollable lists (virtualise
when long). Every colour comes from the Tokyonight/Catppuccin `Theme` tables, including the
fixed `#7C3AED` ghost and marquee hues.

**Performance.** Redraw is cheap and explicit. Keep pointer/crosshair state in a small entity so
moves do not re-render panels; never clone the plan per frame (spike shortcut) — keep a
revision-keyed tiled display list and rebuild only dirty chunks; drive frames with
`request_animation_frame` during pan/zoom/fades and stay idle otherwise (frame counter stays at
4 without input). Re-measure the 60 fps budget with 10⁵–10⁶ entities; gpui exposes no GPU timing
hooks, so keep our own tracing.

**Pre-1.0 risks, pinning, build weight.** Pin `gpui = "=0.3.0"` and `gpui_platform = "=0.3.0"`
with a committed `Cargo.lock`; expect breakage each minor (0.2 → 0.3 moved platform/renderer
crates, renamed `on_scroll_wheel`, reworked menus; unreleased notes already bump `accesskit` and
clipboard signatures). Keep gpui types inside a few modules and viewport paint code almost
gpui-free (`PathBuilder`/`Window` only), so a swap touches the shell, not the drawing core. 241
crates and a ~4 min cold release build (45–52 s incremental) are fine for CI; add `fxc.exe`
(Windows SDK) to CI images or ship `.cso` files via `GPUI_SHADERS_DIR`.

## 5. Verdict and fallback

**Go** for UI-0 on Windows with gpui `=0.3.0`: the spike verified the risky platform pieces —
native window, DirectWrite text with bundled IBM Plex, real typed input and key bindings,
AccessKit-backed widget model, reactive invalidation and a 144 Hz-capable custom 2D paint path —
in a day. Two gates before the viewport design is settled: **(1) path quality** — gpui path
coverage against the linework card for ISO pens; **(2) frame budget** — pan/zoom/pick at 10⁵
entities with the retained list.

**Fallback if a gate fails** (or gpui churn becomes unmanageable): a `winit 0.31` + `wgpu 31`
custom shell reusing the repo's Phase 10 window, camera and analytic-coverage linework code,
with AccessKit wired directly. That is the proven path for linework quality and 10⁶-entity
scale, at the cost of building text input/IME, menus, clipboard, focus and widgets ourselves
(weeks, not a spike). A hybrid (gpui chrome plus a wgpu child surface for the plan) is a last
resort only if gpui fails path quality while still saving chrome work.

## Sources

- GPUI docs: <https://gpui.rs/docs/> (concepts, app/accessibility, platforms/windows,
  reference/versioning, release-notes, migrations).
- Repository and 0.3.0 source: <https://github.com/zed-industries/gpui> — examples
  `crates/gpui/examples/{hello_world,painting,input,paths_bench,testing,set_menus}.rs`; renderer
  `crates/gpui_renderer_d3d11/src/{build.rs,directx_renderer.rs,shaders.hlsl}`; Windows platform
  `crates/gpui_platform_windows/src/{direct_write.rs,events.rs,clipboard.rs,platform.rs}`.
- Crates: <https://crates.io/crates/gpui/0.3.0> · <https://crates.io/crates/gpui_platform> ·
  <https://crates.io/crates/gpui_platform_windows> · <https://crates.io/crates/gpui_renderer_d3d11> ·
  <https://docs.rs/gpui/0.3.0>
- Fonts: <https://github.com/IBM/plex> (IBM Plex Sans 3.6 / Mono 2.5, OFL 1.1).
- In-repo: [rendering.md](rendering.md), [fonts.md](fonts.md), [DESIGN.md](../../DESIGN.md),
  [ui-plan.md](../paper-loop/ui-plan.md),
  [`loop/experiments/gpui-spike/`](../../loop/experiments/gpui-spike/README.md).
