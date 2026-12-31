# Pin: a cut view token in the window draws the cut but shows no clip line in the status bar

Found by the viewer tester on main `a4b36fcc` (2026-12-30). Severity: **low** — a contract-consistency gap (the cut itself draws correctly).

## What I did (exact steps)

```
build\scarpa-phase10.exe view examples\ordinary-house.scarpa section:x:6000:-x ^
  --script qa\viewer-survey\pins\cut-view-token-no-clip-text\cut-view-token-no-clip-text.scenario.json ^
  --out DIR-section --size 640x400 --dpr 1 --adapter cpu

build\scarpa-phase10.exe view examples\ordinary-house.scarpa plan:ground:1200 ^
  --script qa\viewer-survey\pins\cut-view-token-no-clip-text\cut-view-token-no-clip-text.scenario.json ^
  --out DIR-plan --size 640x400 --dpr 1 --adapter cpu
```

(the scenario is two frames + one offscreen shot; the view token comes from the CLI, as a person opens a section or plan in the window: `scarpa view BUILDING section:x:6000:-x` or `plan:ground:1200`.)

## What I saw

- `evidence/section-background-v01.png` — the section is drawn (cut poche, beyond-cut fade). Status bar: `units: m`, `cursor: not claimed`, `selection: none` — **no `clip:` line**.
- `evidence/section-v01-open.layout.json` — `"clip_active": false`; no `clip.plane` text; no `clip-control` region.
- `evidence/section-v01-open.state.json` — `"view": "section:x:6000:-x"`, **`"clip": null`**.
- `evidence/plan-v01.png`, `plan-v01-open.layout.json`, `plan-v01-open.state.json` — same for `plan:ground:1200` (`"clip": null`, no clip text).

Compare the capture path (`--state`): the S4 golden state carries `"clip": {"axis":"x","position_m":6.0,"keep":"negative"}` and its layout has `"id": "clip.plane"` text `clip: x = 6.000 m, keep negative` with `"clip_active": true` (`docs/design-eval/goldens/viewer/S4-section-clip-house.layout.json`). So the clip text works when the canonical `state.clip` is set; it is never set in the window.

## Cause (as read in the source)

- `src/viewer_window.blood::state_of` (line ~346): `clip: .None` — the window's canonical state never carries a clip.
- `src/viewer_layout.blood` (line ~381): the `clip.plane` text and the `clip-control` region are emitted only when `input.state.clip` is `Some(_)`; `clip_active: input.state.clip is .Some(_)` (line 710).
- The view token's cut (`scene.cut_active` / `draw.cut_active`, `src/viewer.blood::effective_view`) draws the cut and the beyond-cut fade, but the layout never derives a clip description from the token.

## What a person expects (the contract)

- `docs/phase10-window-contract.md` §3 **Status bar**: "`units: m`, the cursor coordinate …, the selection summary **and the clip text**."
- `docs/phase10-viewer.md` §4 **The knife**: "one clip plane (the state's `clip`, **or a `section:`/`plan:` view token**); the cut cap is drawn from the Scene's cut data with the clip indicator outline `#7C3AED`; **`clip: x = 6.000 m, keep negative` in the status bar**; beyond-cut geometry keeps the Scene's 55 % fade role colour."

Opening a section or a plan in the window is the state's clip (its token form) — the status bar should name the cut plane (axis, position, keep side) and `clip_active` should be true; the state could also carry the derived clip spec (it is a canonical, validated field).

## Lines it touches

- `docs/phase10-window-contract.md` §3 (status bar: "the clip text")
- `docs/phase10-viewer.md` §4 ("The knife": clip text in the status bar for the state's clip or a section:/plan: view token)
- RQ-037 (viewer navigation contract: clip plane), RQ-142 (status bar shows state)

## Files

- `cut-view-token-no-clip-text.scenario.json` — the reproducing scenario (run with a `section:` or `plan:` token; no `expect`, this pin documents a defect)
- `evidence/section-background-v01.png`, `section-v01-open.layout.json`, `section-v01-open.state.json`, `section-event-log.json`, `section-summary.json`
- `evidence/plan-v01.png`, `plan-v01-open.layout.json`, `plan-v01-open.state.json`, `plan-event-log.json`, `plan-summary.json`
