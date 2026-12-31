# Chrome overlap in a short window — evidence (RQ-037, RQ-142, RQ-181)

Defect pinned by the viewer tester on main `a4b36fcc` (brief `a63cab8e-41bd-49ed-884a-5d6892b0a0bc`,
PR #31, `qa/viewer-survey/pins/min-window-320x200-chrome-overlap`): at the 320x200 `--size`
minimum (and any 200-px-tall window) the 4-line hover/pinned label was clamped to the window and
overprinted the top-strip header (320x200/360x200/400x200) or the status bar (640x200), and the
open legend panel drew `legend.more` outside its own clamped rect, across the keyline / status bar.
Fix: `src/viewer_layout.blood` (legend panel + tooltip placement), PR #34 branch
`fix/viewer-chrome-overlap`.

## Pictures (before = main a4b36fcc build, after = the fixed build)

| file | state |
| --- | --- |
| `320x200-selected-before.png` / `320x200-selected-after.png` | tester pin `m04-tiny-selected` (ordinary-house, one item selected, 320x200): label over the header + `legend.more` outside the panel → clean |
| `320x200-hover-before.png` / `320x200-hover-after.png` | tester pin `m05-tiny-hover` (ordinary-house, hover in the 64-px viewport, 320x200): `legend.more` outside the panel → clean |
| `640x200-hover-before.png` / `640x200-hover-after.png` | `min-window-chrome` `w18-short-wide-hover` (office-archetype, 640x200): tooltip over the top strip → tooltip inside the 96-px viewport (`[184,64,176,80]`, 8 px off both strips) |

## `chrome-overlap-evidence.json`

Machine-readable summary, regenerated at the final code head: for the tester pin (`tester_pin`) and
the recorded scenario (`scenario_min_window_chrome`) the regions, legend/tooltip texts and the
layout-invariant findings before (baseline `a4b36fcc` build) and after (fixed build), plus the
baseline-vs-fixed sweep (`sweep`: 16 window sizes × 6 states, layout JSON compared field for
field).

## Reading the sweep (`sweep`)

- **13 of 16 sizes are byte-identical** before and after: 640x200, 320x260, 320x300, 320x400,
  360x240, 400x300, 448x300, 480x360, 560x400, 640x400, 800x600, 1024x640, 1600x1000
  (78 of 78 layouts). "Clean" is a property of the cursor position at a size, not of the size
  alone: at 640x200 a hover whose window-clamped label already landed inside the viewport is
  unchanged (`a03-hover`, `a08-hover2`), while the `min-window-chrome` `w18` hover (label at
  y=40 over the top strip) moved into the viewport (`640x200-hover-before/after.png`).
- **320x200, 360x200 and 400x200 differ** (18 of their 18 layouts at the final rule: the open
  legend panel is hidden at those heights — the clamp is below its 40 px header block plus one
  20 px row — and the tooltip is hidden where the viewport is under 96 px; at 640x200 the
  tooltip moved inside the viewport). The **collapsed-legend state (`a10-collapsed`) also differs
  at those three sizes, but its layout is not changed by the fix**: it is a sequence effect — the
  sweep clicks at a point inside the viewport where the pre-fix legend panel used to be, so the
  baseline swallowed the click (no selection) while the fixed layout, with no legend region
  there, lets the click reach the viewport and selects an item (the status bar then shows the
  selection and the top strip re-wraps). The collapsed chip layout itself (`legend [216,8,96,24]`,
  `legend.chip`) is identical; the sweep does not re-base its pointer after the layout changes.
- The invariant failures in the fixed column are 0 at every size and state (no tooltip region over
  the top strip, status bar or legend; no open legend over the status bar; no legend text outside
  the legend region; no overlapping text runs).

## Not covered here (pre-existing, unrelated code)

`ui_scale` above 1 is only reachable through `--capture-png --state` (the window and scripted
modes fix `ui_scale` at 1.0). At `ui_scale` 1.5 and a 320x200 / 320x260 window the top strip
(184 px tall) and the status bar overlap on the baseline `a4b36fcc` build exactly as on this
branch — the strip/status geometry for large `ui_scale` in short windows is a separate,
pre-existing gap (adversarial review note N1). The collapsed legend at 320x200 with a wrapped
status bar leaves a 0–16 px viewport (pre-existing; the strip/status heights are unchanged here).
