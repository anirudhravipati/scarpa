# Cut view token — status-bar clip line (RQ-037, RQ-142)

Defect pinned by the viewer tester on main `a4b36fcc` (brief `e5a9af23`, pin
PR #32): opening `scarpa view examples\ordinary-house.scarpa section:x:6000:-x`
(or `plan:ground:1200`) draws the cut and the beyond-cut fade correctly, but
the status bar shows only `units: m · cursor: not claimed · selection: none` —
no `clip:` line; the layout's `clip_active` is `false`, there is no
`clip.plane` text run and no `clip-control` region; the canonical window
state's `clip` is `null`.

## Root cause

`src/viewer_window.blood::state_of` always set `clip: .None`, and
`src/viewer_layout.blood` emits `clip.plane`, `clip-control` and
`clip_active` only from `input.state.clip`. The cut view token's plane lives
in the resolved `ViewDefinition.cut` (and draws through `scene.cut_active`),
so the window never described its own cut.

## Fix

The window's canonical state now carries the view token's cut plane: at
session open `WindowSession.clip = view_clip(scene.definition)` (section: by
its look side; plan: axis z keeping the negative side — the same mapping
`scarpa.viewer.effective_view` applies to a state clip), `state_of` returns
that clip, and `inject_state` refuses a clip that disagrees with it (exit 2;
the clip is fixed by the view token, the draw list and SCN1 bytes are cut once
at open). The layout code is unchanged: the same `state.clip` that gives the
capture path its clip line now exists in the window.

## Before / after (640x400, dpr 1, adapter cpu, ordinary-house)

Evidence was taken with the tester's scenario
(`cut-view-token-no-clip-text.scenario.json`: two ticks, one offscreen
shot). `before/` is the base binary `a4b36fcc`; `after/` is the fixed binary.

| | before | after |
| --- | --- | --- |
| section `state.clip` | `null` | `{ "axis": "x", "position_m": 6, "keep": "negative" }` |
| section layout `clip_active` | `false` | `true` |
| section `clip.plane` | absent | `clip: x = 6.000 m, keep negative` |
| section `clip-control` region | absent | `[440, 352, 192, 48]` |
| plan `state.clip` | `null` | `{ "axis": "z", "position_m": 1.2, "keep": "negative" }` |
| plan layout `clip_active` | `false` | `true` |
| plan `clip.plane` | absent | `clip: z = 1.200 m, keep negative` |
| plan `clip-control` region | absent | `[440, 352, 192, 48]` |

Picture: the before/after PNGs differ only inside the status bar —
section 801 pixels changed, plan 768 pixels, all with `y >= 352` (the
status-bar region `[0, 352, 640, 48]`); **0 pixels changed above it** (the
drawn model, legend, hover overlays and the rest of the chrome are
byte-identical in the picture). Status bar and viewport rects are unchanged
(`status-bar [0, 352, 640, 48]`, `viewport [0, 56, 640, 296]`).
The after `clip.plane` text runs at `[448, 363, 153, 12]`, 11 px.

## Files

- `before/section-v01-open.{state,layout}.json`, `before/section-v01-open.png`
- `before/plan-v01-open.{state,layout}.json`, `before/plan-v01-open.png`
- `after/section-v01-open.{state,layout}.json`, `after/section-v01-open.png`
- `after/plan-v01-open.{state,layout}.json`, `after/plan-v01-open.png`

PNG sha256: before section `90163acc…`, plan `a490e71f…` (the tester's pin
evidence bytes); after section `2d6fe13f…`, plan `ce3813c3…`.

## Pinned scenarios

- `examples/design-eval/viewer/scripts/cut-section-clip.scenario.json` —
  run with `examples/ordinary-house.scarpa section:x:6000:-x`; expects
  `clip {axis x, position_m 6.0, keep negative}`, `clip_active true`,
  `clip_plane "clip: x = 6.000 m, keep negative"` on the open tick and on the
  shot.
- `examples/design-eval/viewer/scripts/cut-plan-clip.scenario.json` — run
  with `examples/ordinary-house.scarpa plan:ground:1200`; expects
  `clip {axis z, position_m 1.2, keep negative}`, `clip_active true`,
  `clip_plane "clip: z = 1.200 m, keep negative"`.
- `tests/viewer_contract_tests.blood` ("window: a cut view token describes
  its clip plane in the canonical state and the status bar"): runs both
  scenarios through `scarpa.viewer_window.view_entry` and asserts exit 0, the
  canonical state and the measured layout (clip text, `clip_active: true`,
  `clip-control` region), the uncut positive control (axonometric: `clip`
  null, `clip_active: false`, no `clip.plane` / `clip-control`), three
  tampered expectations (clip_active, clip_plane, clip position → exit 1
  naming the field, nothing written) and the state-inject contract (the
  dumped cut state re-injects cleanly; a null clip into a cut view and a clip
  into an uncut view are refused exit 2).
- Pre-fix the two scenario files fail on the base binary (exit 2: `unknown
  expect key`, the fields did not exist); a scenario written against the old
  build shows the defect directly, as the `before/` observers do.

## Known limit (pre-existing layout behaviour, now reachable from a cut view token)

Below about 640 px wide the status bar's layout does not reserve the
`clip-control` region (192 px at ui_scale 1) when placing its other texts, so
a cut view's clip cell overprints them on both rows:

- row 1 (cursor readout): at 320 × 240 (the contract's minimum window width)
cursor `[76, 203, 93, 10]` against clip `[128, 203, 153, 12]` (41 px overlap);
with a live hover readout (`cursor: 6.000, 4.092, 5.450 m` `[76, 264, 137, 10]`
against `clip.plane` `[208, 263, 153, 12]`) 5 px at 400 × 300; the overlap
begins below about 412 px wide with a real hover readout. Clear at 640 × 400
(cursor ends at 213, clip starts at 448).
- row 2 (selection summary): at 400 × 300 with one item selected (legend
collapsed) `status.selection` `[16, 278, 299, 12]` against `clip-control`
`[200, 252, 192, 48]` — 115 × 12 px overlap, the clip text printing across the
selected id. Clear at 640 × 400 (selection `[16, 378, 344, 12]` ends at 360,
clip cell starts at 440).

It is not caused by this change — the capture path's S4 state at 320 × 240 and
400 × 300 on main `a4b36fcc` shows the identical overlaps — and fixing it is a
status-bar layout decision in `src/viewer_layout.blood` (reserve the clip
cell's width for both rows: wrap the selection at `w - 2*p16 - clip_w` when a
clip is active and cap the cursor slot before the clip cell; or give the clip
line its own row), which the chrome-overlap PR owns; recorded as a follow-up,
not changed here.

The bar's row count also depends on the view's clip at widths between about
740 and 946 px: at 800 × 240 the uncut view is one status row
`[0, 208, 800, 32]` (viewport `[0, 56, 800, 152]`) while a cut view is two
rows `[0, 192, 800, 48]` (viewport `[0, 56, 800, 136]`) because the
`clip-control` width (192 px) is reserved out of the single-row selection
slot. Contract §3 and viewer §10.1/§10.3 carry the corrected wording.

## Unchanged

- All 17 viewer capture goldens and the capture path: `state.clip` there is
  the capture state's own field; nothing in `viewer_state`, `viewer_layout`
  or `viewer.blood::effective_view` changed.
- Hover, selection and legend overlays: 0 pixels changed above the status bar;
  existing focused scenarios (axonometric, uncut) keep their expectations.
- The viewport rect: unchanged; the clip-control region overlays the right of
  the status bar exactly as in the capture path (S4 golden layout).
