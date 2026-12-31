# A cut view (section:/plan: token) loses the model when the camera orbits: the frame goes blank

Confirmed on main `de97ffc`, 2026-12-31, from the principal's orbit defect seen from the other
half of the same class (the 3D/GPU Engineer's finding). **Severity: medium** — the same
vanishing-building experience as the orbit-faces defect this PR queue is fixing, but for a
`section:` / `plan:` view token: open a section, drag, the building is gone.

## What a person sees

`office-archetype` opened with the section token `section:x:19000:-x` (the engineer's view) at its
home pose yaw 90: the frame draws the sectioned building (13.07 % of the viewport is non-field).
Drag the camera one quarter turn (orbit +90°, yaw 180): only a thin strip of edges (4.55 %).
Drag another quarter turn (yaw 270): **the viewport is completely empty — 0 of 189,440 viewport
pixels differ from the field colour (0.00 %)**. At yaw 360 also 0.00 %; reset (back to yaw 90)
returns 13.07 %. Orbit to 450° (the home direction modulo 360) returns 13.07 % too — so the model
only exists at the cut direction.

Pictures: `evidence/office-sec19k-o01-home.png` (home: section drawn),
`evidence/office-sec19k-o02-yaw180.png` (a few edge lines left),
`evidence/office-sec19k-o03-yaw270.png` (blank), `evidence/office-sec19k-reset-settled.png`
(returns after reset), `evidence/office-sec19k-yaw450-frame-returns.png`.

## Measured (640×400, dpr 1, `--adapter cpu`, viewport rect 0,56 640×296; `measure-nonfield.ps1` —
share of viewport pixels that are not the field `#F1EEE7`)

| view token | example | home | +90° | +180° | +270° | reset |
| --- | --- | --- | --- | --- | --- | --- |
| `section:x:19000:-x` | office-archetype | 13.07 % (yaw 90) | 4.55 % (yaw 180) | **0.00 %** (yaw 270) | 0.00 % (yaw 360) | 13.07 % |
| `section:x:19000:-x` | office-archetype | 13.07 % | — | — | — | 13.07 % at yaw 450 (home direction) |
| `section:x:6000:-x` | ordinary-house | 14.20 % (yaw 90) | 4.97 % (yaw 180) | **0.00 %** (yaw 270) | 0.31 % (yaw 360, one timber strip) | — |

Plan token: `plan:l2` on office-archetype opens at pitch 89 (looking down −Z). Tilt the camera
down by orbit (`dy_px −120` twice = pitch 59, 29; a third = pitch −3):

| pose | pitch | non-field share |
| --- | --- | --- |
| home | 89 | 29.52 % |
| tilt 1 | 59 | 28.65 % |
| tilt 2 | 29 | 19.68 % |
| tilt 3 | −3 | **0.00 %** |

So the plan token draws the cut while the camera looks down at it and goes blank once the camera is
at or below the cut plane's horizon.

## Real window (same on the merged build)

`evidence/orbit-window-probe.ps1` starts the real interactive window on
`examples\office-archetype.scarpa section:x:19000:-x`, raises it, takes a screenshot, delivers a
real left-drag orbit (+90° over six `WM_MOUSEMOVE`s with `MK_LBUTTON`), screenshots again.
`evidence/real-window-section-open.png`: the sectioned building drawn (window 2018×1297, the known
window-size pin #30). `evidence/real-window-section-after-drag90-blank.png`: after the drag the
viewport is blank field with only the legend/chrome — **the same vanishing building a person hits
when they open a section and drag**.

## Why in the code

- `src/viewer_window.blood::window_scene` packs one face list at open: for a cut token it uses
  `scarpa.scene.view_draw(scene, definition)` — the 2D drawing view's fixed-direction visible-face
  selection (`facing_viewer`: `dot(normal, view.direction) > 0`) with the cut's kept side. Every
  face in the cut product faces the cut direction (`+X` for `section:x:…:-x`, looking toward −X
  from +X), so orbiting the camera to the other side leaves only faces whose back is now toward
  the eye; the renderer discards back faces per fragment against the live eye
  (`viewer/src/render.rs fs_tri` / `to_eye_at`) → nothing is drawn.
- PR #43 (`fix/viewer-orbit-faces`, open, not merged at `de97ffc`) fixes the **uncut** views by
  packing `outward_view_draw(scene)` (every outward face) when `definition.cut is .None`, and keeps
  `view_draw(scene, definition)` for cut tokens — its body says so as a "declared limit: a cut window
  view is fixed to its cut direction and does not re-cut on orbit", and the PR adds a doc sentence.
  This pin is that same defect class, unfixed by #43: a cut view still loses the model on orbit.
- This is not a regression: `a4b36fc` behaves the same (the face list was fixed at open for all
  views); the orbit-faces defect for uncut views was fixed by #43's design; cut tokens were left
  out.

## Lines it touches

- `docs/phase10-viewer.md` §10 "Window: what the scripted mode claims" — "the clip is fixed by the
  view token" (line ~1209): the cut plane is fixed, which is right, but the model the camera looks
  at must still be drawn from every side (see the orbit-faces requirement in brief `7b9c8480`,
  "the picture must match the solid from every side").
- `docs/phase10-viewer.md` §7 "Face-set rule" (line ~1537): the drawn set is the Scene's
  `view_draw` selection for the view token's `ViewDefinition` … the camera pose only projects that
  set — the rule is what makes a cut-view orbit blank; it is already being corrected for uncut
  views by #43, and must be corrected for cut tokens too (the cut's kept solids' outward faces, or
  the cut product re-selected per camera direction).
- `docs/phase10-viewer.md` line ~300 "**The knife**": one clip plane (the state's `clip`, or a
  `section:`/`plan:` view token) — a cut view is a view of the building, not of one direction only.
- RQ-037 (interactive window), RQ-181 (scripted mode).

## What a person expects

Opening a section or plan token and orbiting shows the sectioned model from any side (its kept
solids' outward faces for the camera direction; the cut plane stays fixed), the way the uncut
views do after #43. A cut view that goes blank the moment the camera passes the cut direction is
the same vanishing-building defect the principal reported for uncut views.

## Reproduce

```
# office section token, orbit +90 twice
.\build\scarpa-phase10.exe view examples\office-archetype.scarpa section:x:19000:-x ^
  --script qa\viewer-survey\pins\cut-view-orbit-goes-blank\evidence\orbit.scenario.json ^
  --out OUT --size 640x400 --dpr 1 --adapter cpu
# then measure each shot
powershell -File qa\viewer-survey\pins\cut-view-orbit-goes-blank\evidence\measure-nonfield.ps1 ^
  -Png OUT\o03-yaw270.png -Layout OUT\layout.json -Summary
# plan token tilt
.\build\scarpa-phase10.exe view examples\office-archetype.scarpa plan:l2 ^
  --script qa\viewer-survey\pins\cut-view-orbit-goes-blank\evidence\plan-tilt.scenario.json ^
  --out OUT2 --size 640x400 --dpr 1 --adapter cpu
# the real window
powershell -File qa\viewer-survey\pins\cut-view-orbit-goes-blank\evidence\orbit-window-probe.ps1 -OutDir OUT3
```

## Evidence (in this PR)

- `evidence/office-sec19k-o01-home.png`, `-o02-yaw180.png`, `-o03-yaw270.png`, `-o04-yaw360.png`,
  `-o05-reset.png`, `office-sec19k-reset-settled.png`, `office-sec19k-yaw450-frame-returns.png`.
- `evidence/house-sec6k-o01-home.png`, `-o03-yaw270.png`, `-o04-yaw360.png` — second section
  position on ordinary-house.
- `evidence/office-plan-l2-p01-home.png`, `-p03-tilt60.png`, `-p04-tilt0.png` — the plan token.
- `evidence/real-window-section-open.png`, `real-window-section-after-drag90-blank.png` — the real
  window before and after a drag.
- `evidence/orbit.scenario.json`, `orbit-extended.scenario.json`, `plan-tilt.scenario.json`,
  `measure-nonfield.ps1`, `orbit-window-probe.ps1`.

No product source is changed in this PR.
North-star: not consulted — every choice was forced by the task.
