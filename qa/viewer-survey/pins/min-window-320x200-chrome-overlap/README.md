# Pin: chrome overlaps in a short window (320x200 minimum, and any height-200 window)

Found by the viewer tester on main `a4b36fcc` (2026-12-30, Windows 11, 1920x1080 at 125% scaling).
Severity: **low-to-medium** — only in short windows; the 320x200 size is the declared minimum (`--size` range is 320x200 .. 4096x2560), so a person who makes the window as small as it goes sees chrome drawn on top of other chrome.

## What I did (exact steps)

```
build\scarpa-phase10.exe view examples\ordinary-house.scarpa axonometric ^
  --script qa\viewer-survey\pins\min-window-320x200-chrome-overlap\min-window-320x200-chrome-overlap.scenario.json ^
  --out DIR --size 640x400 --dpr 1 --adapter cpu
```

The scenario opens at 640x400, hovers and clicks an item (selection: `slab-roof/s0/end/gen/surface-face/concrete/0/0`), then resizes to **320x200** (`resize` event, dpr 1 — the same as starting with `--size 320x200`), takes a shot, hovers again, and collapses the legend with `L`.

Check the measured layouts with `qa\viewer-survey\tools\layout-invariants.ps1`:

```
powershell -File qa\viewer-survey\tools\layout-invariants.ps1 -LayoutJson DIR\m04-tiny-selected.layout.json
```

## What I saw (pictures, numbers)

- **`evidence/m04-tiny-selected-shot.png`** (and the `h20-tiny-direct-320x200.png` from a run started directly at `--size 320x200`):
  - the pinned `selected: slab-roof …` label (the `tooltip` region `[160, 8, 128, 80]`) is drawn **over the top strip** `[0, 0, 320, 88]`: its text overprints `top.line1` ("axonometric · ortho · ordinary-house · design 13be9e55ca69") and `top.register` — both the header and the label become partly illegible;
  - the legend text `legend.more` `"… 9 more not shown (9 materials)"` is laid out at rect `[56, 139, 162, 11]`, **outside** the legend panel region `[48, 96, 264, 32]` (ends at y=128): it is drawn below the panel's bottom keyline (see `m04-tiny-selected-shot.png`, the `⋯ 9 more not shown` line sits across the bottom border).
- `evidence/m05-tiny-hover-shot.png`: without a selection the legend overflow is still there (`[48, 96, 264, 48]` vs text at y=139); hover in the remaining 64-px viewport strip works.
- `evidence/m06-tiny-collapsed-shot.png`: with the legend collapsed (`L`) the layout is **clean** — so collapsing the legend is the workaround.

Layout facts at 320x200 (from `m04-tiny-selected.layout.json`): top-strip 88 px tall, status-bar 48 px, viewport 64 px, legend 264 px wide (panel spans x=48..312) covering most of the 64 px viewport.

**Where it happens** (size sweep, `resize` after selecting an item; same run, `layout-invariants.ps1`):

| window | result |
| --- | --- |
| 320x200 | tooltip over top-strip; legend.more outside its panel |
| 360x200 | tooltip over top-strip; legend.more outside its panel |
| 400x200 | tooltip over top-strip; legend.more outside its panel |
| 640x200 | tooltip over status-bar (by 128x32) |
| 320x260 | clean |
| 320x300 | clean |
| 320x400 | clean |
| 360x240 | clean |
| 400x300 | clean |
| 640x400 | clean |

So it is the **short window** (height 200) and the minimum width (320): the 80-px-tall 4-line label cannot fit in a viewport 64 px tall and is clamped to the window height (y >= 8) instead of the viewport, landing on the header or the status bar; the legend panel clamps its height to 32-48 px and draws its own `legend.more` line outside the clamped rect.

## What a person expects

Chrome never draws over other chrome. The tooltip / pinned label should clamp to the **viewport** (or hide, as it already does when it would cover the open legend panel), never over the top strip or the status bar. The legend panel should either grow to fit its rows or drop the row list / `legend.more` line when its clamped height cannot hold it.

## Lines it touches

- `docs/phase10-window-contract.md` §2: `--size WxH (within 320x200 .. 4096x2560)` — 320x200 is a legal window size, so the layout must hold there.
- §3, `Hover`/`Legend` rules: "The hover tooltip is never drawn over the open legend panel … when no room is left it is hidden" — the same shielding is missing for the top strip and the status bar.
- `docs/phase10-viewer.md` §4 (V0 interface): "the 4-line label … anchored at the cursor (+16 px, snapped to 8 px, never off-screen)"; the legend panel "sized to its content … clamped to the viewport inset".
- RQ-037 / RQ-142: the status bar and the header are the state read-out; overprinting them defeats them.

## Files

- `min-window-320x200-chrome-overlap.scenario.json` — the reproducing scenario (no `expect` — this pin documents a defect; the layout-invariants check is the assertion).
- `evidence/` — shots, layouts, event log, summary from the run above.
- `qa/viewer-survey/tools/layout-invariants.ps1` — the layout check (exit 1 on findings): text outside its own region, tooltip over top-strip / status-bar, legend over status-bar, tooltip over legend.
