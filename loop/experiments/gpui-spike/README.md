# gpui spike — native shell + custom 2D plan viewport (Windows)

Timeboxed validation of **GPUI 0.3.0** (Zed Industries, Apache-2.0) for the Scarpa drafting
shell. It is a platform spike, **not** UI design and not the Scarpa document model: the plan
is a tiny authored studio plan in millimetres, drawn by a custom GPUI paint callback. The
research note is [`docs/research/gpui.md`](../../../docs/research/gpui.md).

![spike window](spike-screenshot.png)

## What it does

- Native Win32 window (GPUI's own title bar), dark **Tokyonight** tokens from `DESIGN.md`.
- Custom-painted 2D viewport (`src/viewport.rs`, `canvas` + `Window::paint_path` /
  `paint_quad`): adaptive 1 m grid, room fill, closed polyline walls, two partition
  polylines, door leaf + quarter-circle door swing (arc), two circles, one **PROPOSED**
  dashed purple ghost (never an issued style), selection halo + primary outline + square
  grips, hover highlight, and a cursor crosshair + pickbox tied to pointer movement.
- Wheel zoom anchored at the cursor (1.15 per scroll line, clamped), middle-button drag pan.
- Single-line command line (`src/command_line.rs`) built on `EntityInputHandler` /
  `Window::handle_input`: typed characters and IME commits arrive through the Windows text
  path, Enter submits via a context-scoped action (`ScarpaCommandLine`), Backspace/Delete/
  Left/Right/Home/End/Ctrl+A/Ctrl+V/Esc/Up/Down are bound; Enter on an empty line repeats
  the last command; the last two echo lines (command in, result/error out) sit above the
  line.
- Commands: `LINE x1,y1 x2,y2` (`L`), `CIRCLE x,y r` (`C`), `SELECT [id]` (`SEL`),
  `ZOOM E|IN|OUT` (`Z`), `GRID ON|OFF|TOGGLE`, `HELP` (`?`). Unknown or malformed input
  answers in the echo strip with the error colour and plain words.
- Status row: cursor world coordinates (mm, 3 dp), grid, selection, hover, scale
  (`1:34 (0.1112 px/mm)`), command-line focus, frame counter.
- Header: `ISSUED n`, `PROPOSED n · ghost, never issued`, and "spike, not an issued
  drawing" (north star: no output claims more than it is).
- Bundled **IBM Plex Sans** (400/500/600/700) and **IBM Plex Mono** (400/600) TTFs under
  `assets/fonts/` (OFL 1.1, unmodified files from <https://github.com/IBM/plex>; licence
  text beside them), registered with `cx.text_system().add_fonts(...)`.

## Layout

| File | Role |
| --- | --- |
| `src/main.rs` | CLI flags, font registration, key bindings, window open, smoke timer task |
| `src/theme.rs` | Tokyonight token table |
| `src/plan.rs` | Sample plan (segment, polyline, arc, circle, fill, proposed ghost), AABB, hit test, append helpers |
| `src/camera.rs` | f64 world-mm ↔ screen-px camera, fit, zoom-at-cursor, pan |
| `src/viewport.rs` | Paint callback: grid, fills, strokes, dashes, arc/circle paths, grips, crosshair, pickbox |
| `src/command_line.rs` | `CommandLine` entity, `EntityInputHandler`, shaping/caret/selection painting, actions, `CommandSubmitted` event, `bind_keys` |
| `src/shell.rs` | Root `Shell` view: command parsing/applying, observer subscription, pointer/wheel events, bench, status/echo rows |
| `capture/` | PowerShell capture helpers used for the screenshots (OS `CopyFromScreen` + posted `WM_CHAR`/`WM_KEYDOWN`/`WM_MOUSEWHEEL`/`WM_MOUSEMOVE`) |

## Run

```powershell
. .\scripts\env.ps1
cargo run --manifest-path loop/experiments/gpui-spike/Cargo.toml
cargo run --release --manifest-path loop/experiments/gpui-spike/Cargo.toml -- --demo
```

Flags: `--smoke <ms>` (open, wait, close, exit), `--bench <frames>` (force continuous
redraws, print frame-interval p50/p95/max, exit), `--demo` (pre-select `walls`, park the
pointer on the column ring after 1.1 s so hover/pickbox/selection are visible),
`--print-plan` (no window).

## Measured (2026-12-31, Ryzen 7 8845HS, 16 threads, RTX 4050 Laptop / Radeon 780M,
1920×1080 @ 144 Hz, rustc/cargo 1.101.0, gpui 0.3.0 pinned `=0.3.0`)

| Step | Result |
| --- | --- |
| `cargo fetch` | 46.8 s (634 packages in `Cargo.lock`; 241 crates in the Windows normal tree) |
| Clean debug build | ≈ 2 min (deps 110 s, own crate 11.5 s after fixes) |
| `cargo test` (first run, builds `test-support`) | 51.5 s; 15 tests pass in ~0.2 s |
| `cargo build --release` | 227.4 s cold; 45–52 s per one-file edit (`lto = "thin"`, `codegen-units = 1`); release exe 12.4 MB |
| `--smoke 1500` (release) | window opened after 195–349 ms; IBM Plex Mono + IBM Plex Sans reported by `all_font_names()`; exit 0, no window left open |
| `--bench 600 --demo` (release) | 600 forced-redraw frames: p50 **6.95 ms**, p95 **7.55 ms**, max 14.23 ms, mean 6.97 ms (144 Hz panel; 12-entity scene — not a 10⁵-entity test) |
| `cargo test` `#[gpui::test]` | Simulated window, `simulate_input("line 100,100 500,100")` + `simulate_keystrokes("enter")` adds `line-1`; `select walls`; Backspace edit `grix`→`grid`; empty Enter repeats `GRID` |

## Screenshots (all from the release binary)

- `spike-screenshot.png` — `--demo`: walls selected (halo, primary outline, corner grips),
  pointer parked on the column ring showing the cyan hover ring, info-hued pickbox and
  crosshair, status `x 6850.000 y 2500.000 mm · SEL walls · HOVER column-1`.
- `spike-typed-commands.png` — real `WM_CHAR`/`WM_KEYDOWN` messages posted to the window
  typed `LINE 4000,500 7600,500`, `SELECT walls`, `CIRCLE 4600,3500 350`, `HELP`, each
  followed by Enter: new line and circle are drawn, `ISSUED 10`, the new circle is selected
  (halo + grips), echo shows `> HELP` and the help text, status `SEL circle-1`.
- `spike-zoom-pan.png` — posted two wheel notches at logical (620, 400) then a middle-drag
  of (+140, +50): scale 1:34 → 1:15 (0.2572 px/mm = 2.31× = 1.15⁶), pan applied, crosshair
  follows the pointer, status readout recomputed.

## Verified / not verified

Verified on this machine: window open/close, D3D11 rendering, Tokyonight colours, bundled
Plex registration and rendering (DirectWrite path), path fills/strokes/dashes/arcs/circles,
quads, clipping by the viewport's `overflow_hidden`, hover/selection/crosshair redraw on
pointer moves, wheel zoom + middle-drag pan, real typed characters + Enter + key bindings,
echo/error handling, async timer task, `#[gpui::test]` simulated typing.

Not exercised here: IME composition (`replace_and_mark_text_in_range` is implemented and
underlines marked text, but no IME was active), clipboard paste via Ctrl+V (bound, same
code path as typed insertion), mouse click-pick through a real click (hit-test + selection
are unit-tested; the demo selects through the same function), DPI-change drag across
monitors, device-loss recovery, native menus and IME composition windows, accesskit/UIA
tree with Narrator, hot reload, Linux/macOS/web, path AA quality against the linework card
(0.0075 px / 1/255) and 10⁵–10⁶-entity frame budgets.

## Notes found during the spike

- gpui 0.3.0 splits `gpui` from `gpui_platform`; pin both together (`=0.3.0`). Bundled fonts
  total 1.18 MB (1.13 MiB).
- `KeyBinding::new("secondary-a", ...)` panics (`InvalidKeystrokeError`) — `secondary-`
  only resolves through the dynamic `KeyBinding::load(..., cx)`. Use `ctrl-` on Windows.
- Bindings must be registered (`bind_keys`) before Enter/Backspace do anything; the
  simulated-window test starts from a fresh app with its own keymap, so it calls
  `bind_keys` + `load_fonts` itself.
- The gpui crate ships no IBM Plex; its examples load them from the Zed workspace.
  Release builds on Windows need `fxc.exe` from the Windows SDK (GPUI finds it; override
  with `GPUI_FXC_PATH` or point `GPUI_SHADERS_DIR` at precompiled `.cso` files).
- `Pixels` keeps its `f32` private: use `.as_f32()` / `f32::from(px)`.
- `on_scroll_wheel` is deprecated in favour of `on_scroll`; `on_mouse_exit` delivers
  `MouseExitEvent`; `open_window` returns a `Task<Result<WindowHandle<V>>>`.
