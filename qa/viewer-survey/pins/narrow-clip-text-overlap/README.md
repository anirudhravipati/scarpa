# Narrow window with a cut token: the clip text prints over the cursor readout in the status bar

Confirmed on main `4814d26` (the clip-line merge, PR #35), 2026-12-31. **Severity: low-medium** — a
visible text collision in the status bar at narrow widths with a `section:` / `plan:` token (the
new clip line is the second text in that bar and is not reserved for). Found during the
human-side re-check of the clip-line fix; it is the recorded follow-up from that review, now
confirmed.

## What a person sees

`examples/ordinary-house.scarpa` with `section:x:6000:-x` at 320×240 (or 320×200): the status bar
prints `units: m`, then `cursor: not claimed` and `clip: x = 6.000 m, keep negative` in the same
row, and the two **overprint each other by 41 px** — the picture reads `cursor: notclaimed6.000
m, keep negative`. It clears at 368 px wide (a 1 px overlap remains at 360 px). At 400×300 it is
clean when the cursor says `not claimed`, but **once a hover shows coordinates** the longer cursor
readout (`cursor: 3.407, 2.308, 0.100 m`, 137 px) runs into the clip text by 5 px — the selected
shot shows `… 0.100 mclip: x = 6.000 m …`.

Pictures: `evidence/shot-320x240-clip.png` (garbled status row), `shot-320x200-clip.png`,
`shot-400x300-clip-hover.png` (cursor with coordinates touching the clip text).
On the same build at 640×400 (`shot-640x400-section-clip.png`, `shot-640x400-plan-clip.png`) and
1600×1000 the status bar is clean (the clip text is at the right of the bar, the cursor readout on
the left, no overlap).

## Measured (text rects from the layout JSONs in `evidence/`; `layout-invariants.ps1` rule 2b)

| window | token | status.cursor rect | clip.plane rect | overlap |
| --- | --- | --- | --- | --- |
| 320×200 | section:x:6000:-x | 76,163,93,10 | 128,163,153,12 | **41×10 px** |
| 320×240 | section:x:6000:-x | 76,203,93,10 | 128,203,153,12 | **41×10 px** |
| 360×240 | section:x:6000:-x | 76,203,93,10 | 168,203,153,12 | **1×10 px** |
| 368×240 | section:x:6000:-x | 76,203,93,10 | 176,203,153,12 | none |
| 400×300 | section:x:6000:-x, no hover | 76,263,93,10 | 208,263,153,12 | none |
| 400×300 | section:x:6000:-x, hover on the house | 76,264,137,10 | 208,263,153,12 | **5×10 px** |
| 448×300 | section:x:6000:-x | 76,263,93,10 | 256,263,153,12 | none |
| 640×400 | section / plan | 76,363,93,10 | 448,363,153,12 | none |
| 1600×1000 | office section:x:19000:-x | 76,979,93,10 | 1408,979,159,12 | none |

The clip cell is the `clip-control` region at the right of the bar (`x = snap8(w − 8 − 192)`), the
cursor text sits at `16 + 38 + 16 = 76` and is 93 px wide when it says `cursor: not claimed` (137
px with coordinates). The two collide whenever `snap8(w − 200) + 8 < 76 + cursor_width`, i.e.
below ~365 px wide on the idle readout and below ~413 px wide once a hover shows coordinates.
`layout-invariants.ps1` reports them as `text overlap` findings on the 320×200, 320×240,
360×240 and 400×300-with-hover layouts (`evidence/layout-invariants.txt`); all the other clip
layouts are CLEAN there.

## Where in the code

`src/viewer_layout.blood build_layout` — the status-bar layout: `status.cursor` at
`p16 + w_units + p16` (line ~417) and the clip text at the right of the bar inside the
`clip-control` region (`clip_x = snap8(w − p8 − mut_clip_region_w)`, lines ~428–432). The selection
slot reserves `right_reserve = mut_clip_region_w + p16` when a clip is active (line ~389) and wraps
to a second row when narrow, but the **cursor readout on row 1 has no such reservation** — it is
placed at a fixed x and its text can run under the clip cell. A fix could reserve the clip cell
for the cursor row (wrap/shorten the cursor text, or move it left of the clip cell / onto its own
row when `w` is too small), the way the selection already does.

## Lines it touches

- `docs/phase10-viewer.md` line ~300 ("**The knife**" … `clip: x = 6.000 m, keep negative` in the
  status bar) and the status-bar layout paragraph (~1269–1280): the bar is described as
  `units | cursor | selection` with a clip-control region at the right; no rule says the cursor
  readout yields to the clip cell.
- `docs/phase10-window-contract.md` §3 **Status bar** (line ~142): "units: m, the cursor
  coordinate … the selection summary and the clip text" — all four in one bar; at 320 px the
  cursor and clip texts share the same pixels.
- RQ-037, RQ-161/phase10 layout; the clip-line fix (PR #35).

## What a person expects

With a cut token open in a narrow window the status bar shows `units`, the cursor readout, the
selection and the clip text without any two of them sharing the same pixels; if they do not fit
the cursor readout should be placed so it does not collide with the clip cell (e.g. wrap it,
shorten it, or move it onto a second row), the same way the selection row already reserves the slot.

## Reproduce

```
.\build\scarpa-phase10.exe view examples\ordinary-house.scarpa section:x:6000:-x ^
  --script qa\viewer-survey\pins\narrow-clip-text-overlap\evidence\narrow.scenario.json ^
  --out OUT --size 320x240 --dpr 1 --adapter cpu
powershell -File qa\viewer-survey\tools\layout-invariants.ps1 -LayoutJson OUT\n01-open.layout.json
```

(400×300 with a hover: `evidence\narrow-select-hover.scenario.json`, `--size 400x300`.)

## Evidence (in this PR)

- `evidence/shot-320x240-clip.png`, `shot-320x200-clip.png`, `shot-400x300-clip-hover.png`,
  `shot-640x400-section-clip.png`, `shot-640x400-plan-clip.png`.
- `evidence/layout-320x240-clip.json`, `-320x200-clip.json`, `-360x240-clip.json`,
  `-368x240-clip.json`, `-400x300-clip.json`, `-400x300-clip-hover.json`, `-448x300-clip.json`,
  `-640x400-section-clip.json`, `-640x400-plan-clip.json`, `-1600x1000-office-section-clip.json`.
- `evidence/narrow.scenario.json`, `evidence/narrow-select-hover.scenario.json`,
  `evidence/layout-invariants.txt`.

No product source is changed in this PR.
North-star: not consulted — every choice was forced by the task.
