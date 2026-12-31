# ui_scale > 1 in a short window: top strip and status bar overprint; ui_scale 2.0 panics at 320x260

Confirmed on main `a4b36fcc`, 2026-12-31 (reported by the adversarial reviewer's sweep of PR #34; measured here from the human side).

## What happens

The viewer chrome scales by `ui_scale` (font sizes, padding, 8/16 px grid). In a narrow window the
title line and the register clause wrap to more lines, so the top strip grows in 16 px steps; the
status bar is pinned to the bottom and is two rows tall in a narrow window. Nothing checks that the
two strips still fit in the window:

- when `top_h + status_h > window_h` the status bar is drawn **over** the top strip and the viewport
  collapses to 0 px;
- when `top_h >= window_h` the capture **panics** in the renderer (a scissor rect is set at
  `y = top_h`, outside the render target).

Measured at width 320 (capture, `--dpr 1 --adapter cpu`, state = `evidence/state-ui_scale-*.json`
derived from ordinary-house's open camera):

| window | ui_scale | example | top-strip | status-bar | overlap | viewport | result |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 320x200 | 1.0 | ordinary-house | 0,0,320,88 | 0,152,320,48 | 0 | 0,88,320,64 | OK (the 1.0 minimum-size pin #31) |
| 320x200 | 1.25 | ordinary-house | 0,0,320,128 | 0,144,320,56 | 0 | 0,128,320,16 | OK, 16 px viewport |
| 320x200 | 1.5 | ordinary-house | 0,0,320,184 | 0,120,320,80 | **64 px** | 0 | overlap |
| 320x260 | 1.0 | ordinary-house | 0,0,320,88 | 0,212,320,48 | 0 | 0,88,320,124 | OK |
| 320x260 | 1.25 | ordinary-house / families-materials / archdetail / long-names | 0,0,320,128 | 0,204,320,56 | 0 | 0,128,320,76 | OK |
| 320x260 | 1.25 | hapco-house-26-4 (longest register clause) | 0,0,320,200 | 0,204,320,56 | 0 | 0,200,320,**4** | 4 px viewport |
| 320x260 | 1.5 | ordinary-house | 0,0,320,184 | 0,180,320,80 | **4 px** | 0 | overlap (also legend over status bar, legend.more off-window — the pin #31 family, now at 1.5) |
| 320x260 | 1.5 | hapco-house-26-4 | 0,0,320,248 | 0,180,320,80 | **68 px** | 0 | overlap |
| 320x260 | 2.0 | ordinary-house | — | — | — | — | **PANIC** (exit 1): `Scissor Rect { x: 0, y: 336, w: 320, h: 1 } is not contained in the render target (320, 260, 1)` |
| 320x300 | 2.0 | ordinary-house | — | — | — | — | **PANIC** |
| 320x335 | 2.0 | ordinary-house | — | — | — | — | **PANIC** |
| 320x337 | 2.0 | ordinary-house | 0,0,320,336 | 0,241,320,96 | **95 px** | 0 | succeeds, overlap |
| 320x360 | 2.0 | ordinary-house | 0,0,320,336 | 0,264,320,96 | **72 px** | 0 | succeeds, overlap |
| 320x400 | 2.0 | ordinary-house | 0,0,320,336 | 0,304,320,96 | **32 px** | 0 | succeeds, overlap |
| 640x480 | 2.0 | ordinary-house | 0,0,640,168 | 0,384,640,96 | 0 | 0,168,640,216 | OK |
| 640x400 | 2.0 | ordinary-house | — | — | — | — | OK |

So the panic threshold at ui_scale 2.0 is exactly `window_h <= 336` (the strip height): 320x335
panics, 320x337 does not.

## Reproduce

```
# panic
.\build\scarpa-phase10.exe view examples\ordinary-house.scarpa --capture-png build\qa\uis\x.png ^
  --state qa\viewer-survey\pins\ui-scale-short-window\evidence\state-ui_scale-2_0.json ^
  --size 320x260 --dpr 1 --adapter cpu
#   exit 1, stderr in evidence/panic-320x260-ui2_0.stderr.txt (RUST_BACKTRACE=1)

# overlap at 1.5 (picture evidence/shot-320x260-ui_scale-1_5.png)
.\build\scarpa-phase10.exe view examples\ordinary-house.scarpa --capture-png out.png ^
  --state qa\viewer-survey\pins\ui-scale-short-window\evidence\state-ui_scale-1_5.json ^
  --capture-layout out.layout.json --size 320x260 --dpr 1 --adapter cpu
```

The three state files differ only in `ui_scale` (1.25, 1.5, 2.0); the camera is ordinary-house's
open camera. `evidence/layout-invariants.txt` is
`qa/viewer-survey/tools/layout-invariants.ps1` over the saved layouts: 6 findings at 1.5,
10 findings at 2.0 320x400, 9 at 320x337 (top-strip × status-bar is a pair the checker gained this
round); the 1.25 layouts are clean except the pin #31 `legend.more` overflow.

## Where in the code

- `src/viewer_layout.blood` `build_layout`: `top_h` comes from the wrapped title + register lines
  (lines ~312-342); `status_h` is `snap8(p8 + lines * lh + p8)` (line 414) and `status_y = h -
  status_h` (415); the viewport is `h - top_h - status_h` clamped to 0 (435-436). There is no check
  that `top_h + status_h <= h` and no cap on `top_h`, and no layout clamp of the scissor to the
  window.
- The renderer sets the viewport scissor from the layout rect; when `top_h >= h` the rect starts
  outside the target and wgpu refuses (`viewer/src/render.rs` frame encoder).
- **Real window:** `src/viewer_window.blood` `state_of()` line 359 hardcodes `ui_scale: 1.0`, and
  `inject_state` ignores a state's `ui_scale`, so today a person on this 125% display sees only the
  ui_scale 1.0 layout — this reproduces in `--capture-png` captures only, until the window uses a
  layout scale (or a scripted state is allowed to set it). That is why the reviewer's sweep found
  it in captures.

## Contract lines

- `docs/phase10-viewer.md` lines 1269-1277: "**top strip** (56 px at `ui_scale` 1; grows in 16 px
  steps when the model name or the register clause needs a second line)" and "**status bar** (32 px,
  grows in 16 px steps …)" — both are described as regions that grow without a stated bound.
- `docs/phase10-viewer.md` line 1300: "**viewport** (content region between the strips)" — at 1.5
  and 2.0 it is 0 px tall and the strips overlap.
- `docs/phase10-window-contract.md` line 142-155: the status bar's shape depends only on the window
  width; the viewport rect is derived from the same layout — both hold, but the layout lets the
  strips collide.
- `docs/phase10-viewer.md` line 1177: `ui_scale` is a validated 0.75..2.0 state field.

## What a fix must deliver (suggestion, not a design)

- When the chrome does not fit the window, either the top strip/status bar must shrink or clamp
  (e.g. cap `top_h` at `h - status_h`, ellipsis/omit a wrapped line with an honest marker), or the
  window minimum height must scale with `ui_scale`; and the renderer must never set a scissor
  outside the target (clamp to the window, or fail typed instead of panicking).
- Layout-invariants' `top-strip × status-bar` pair (added in `9060100`) is the checker for it;
  a template capture at 320x260 with ui_scale 1.5 and 2.0 fails now and must pass after the fix.

## Files

- `evidence/panic-320x260-ui2_0.stderr.txt` — the Rust panic text (wgpu validation error).
- `evidence/state-ui_scale-1_0.json`, `-1_25.json`, `-1_5.json`, `-2_0.json` — the capture states.
- `evidence/layout-*.json` — the layouts quoted in the table.
- `evidence/shot-320x260-ui_scale-1_5.png`, `evidence/shot-320x400-ui_scale-2_0.png` — what the
  overlapping strips look like (status text drawn over the register line; legend title over the
  status row).
- `evidence/layout-invariants.txt` — checker output.
