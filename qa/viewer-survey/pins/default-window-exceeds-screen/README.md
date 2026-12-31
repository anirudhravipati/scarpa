# Pin: the real viewer window opens larger than the screen (chrome cut off on first open)

Found by the viewer tester on main `a4b36fcc` (2026-12-30, Windows 11 laptop, screen 1920x1080 physical at 125% scaling = 1536x864 logical, working area 1920x1020 physical).
Severity: **medium** — it is the very first thing a person sees when they type `scarpa view examples\ordinary-house.scarpa`: the status bar is not on screen and the legend is cut off by the screen edge.

## What I did (exact steps)

1. `build\scarpa-phase10.exe view examples\ordinary-house.scarpa axonometric` (no `--size`: the default window).
2. Waited until the window was up (`Scarpa viewer: ordinary-house`), then read its rectangle with a DPI-aware process (`GetWindowRect` after `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`), and captured the desktop.

Reproduce with the tool in this repo: `powershell -File qa\viewer-survey\tools\shot-window.ps1 -Out DIR\first-open-desktop.png -FullDesktop` (it starts the viewer, reads the window and screen rects, captures the screen DPI-aware, and closes the viewer).

`--window-smoke` also records the numbers without a screenshot: `build\scarpa-phase10.exe view examples\ordinary-house.scarpa axonometric --window-smoke 2 --capture-png build\qa\window\smoke2.png` → its sidecar has `"window_rect_px": [2000, 1250], "dpi_scale": 1.25` (evidence/smoke2.png.shot.json, smoke2.stdout.txt).

## What I saw

- Screen: 1920x1080 physical, working area 1920x1020 (`evidence/screen-bounds.txt`), scaling 125%.
- The window's client area: **2000x1250 physical** (1600x1000 logical / 1.25), plus the frame: `GetWindowRect` = **2018x1297** at L=96, T=96 (second run: L=64, T=64). Right edge at 96+2018 = 2114; bottom at 96+1297 = 1393.
- On the 1920x1080 screen that is **194 px past the right edge and 313 px past the bottom**.
- `evidence/first-open-desktop.png` — what a person sees on first open (full-screen, DPI-aware): the legend panel on the right is cut by the screen edge (the right part of the panel and its `Hide (L)` button are off-screen), and the **whole status bar** (`units: m · cursor: not claimed · selection: none`) is below the screen — not visible at all. The taskbar overlaps the bottom of the window.
- `evidence/first-open-window-only.png` — the window cropped to what is on screen: the status bar is simply absent; the legend's right edge is cut at x=1856 (the window continues past 1920).

The committed `docs/design-eval/phase10/window/window-evidence.png` (1614x1038 desktop capture) shows the same state without the bottom of the window: the status bar is not visible there either.

## What a person expects

The viewer opens **fully on screen**: the initial window fits the display's work area. On a laptop whose logical screen is smaller than 1600x1000 (1920x1080 at 125% is the common Windows default; 1366x768 and 1280x800 screens are entirely smaller), the default inner size should be clamped to the screen work area (e.g. `min(1600, work_w - margins) x min(1000, work_h - margins)`, or start maximized when it does not fit); the top strip, the viewport, the legend and the status bar should all be visible at first open.

## Lines it touches

- `docs/phase10-window-contract.md` §2: "`--size WxH` ... is the logical window size: in window mode the initial inner size of the window (1600x1000 default)". The declared default is not wrong on a big display; the defect is that it is applied without regard to the display the window opens on.
- RQ-037 (one viewer navigation contract) and RQ-142 (the status bar shows state): the status bar is the state read-out and is invisible on first open.
- `docs/phase10-viewer.md` §10.3: "DPI in the real window is `round(scale_factor)` to 1 or 2 (`>= 1.5` is 2); the UI is drawn at that dpr (on a 1.25 display the UI is smaller than the OS scale ...)" — at 1.25 the window is still 1:1 with the OS scale (2000x1250), so it is larger than the 1920x1080 screen, not smaller.

## Notes for the fixer

- `viewer/src/window.rs::create`: `WindowAttributes::default().with_title(...).with_surface_size(LogicalSize::new(size_px[0]/dpr, size_px[1]/dpr))` with the default 1600x1000 logical. There is no bounds against the monitor size/work area. winit can query the active monitor (`event_loop.primary_monitor()` / `monitor.size()`); the window's own `current_monitor()` after creation or `outer_size` could be used too.
- The window is also positioned at (96,96) / (64,64) — a default that assumes a larger screen; clamping the size (and centring in the work area) would fix both.
- `--window-smoke` on the same host also opens the 2000x1250 window, so the harness check P10-16 cannot notice this (it does not assert the window fits the screen).

## Files

- `evidence/first-open-desktop.png` — full desktop (1920x1080, DPI-aware) at first open.
- `evidence/first-open-window-only.png` — the window as visible on screen.
- `evidence/smoke2.png.shot.json`, `evidence/smoke2.stdout.txt`, `evidence/smoke2.stderr.txt` — `--window-smoke 2` run: window_rect_px [2000,1250], dpi_scale 1.25, host size_px, exit 0.
- `evidence/screen-bounds.txt` — physical screen 1920x1080, working area 1920x1020.
- `qa/viewer-survey/tools/shot-window.ps1` — reproduces the capture and prints the window/screen rects.
