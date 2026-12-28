# Phase 10 viewer goldens

Golden captures for the `scarpa view` capture contract (Design Consultant
brief `ac847b40` rev 2, §1.5 and P10-09). One triple per capture state under
`examples/design-eval/viewer/`, captured through the Rust/wgpu backend
(`scarpa_viewer.dll`) with `--adapter cpu` (Windows WARP — the deterministic
reference; the exact adapter is recorded in every manifest):

- `<id>.png` — the captured frame at the state's `--size` × `--dpr`
  (1600 × 1000 px at DPR 1, 3200 × 2000 px at DPR 2): viewport + chrome
  (top strip, status bar, hover/pinned label, clip text), flat material
  colours + feature edges, rendered by the same paint function as the
  (not yet built) window;
- `<id>.manifest.json` — `scarpa.view.manifest/1`; the `measured` part is
  timing and is never byte-compared, `stable` everything else;
- `<id>.layout.json` — `scarpa.view.layout/1` with **measured** text boxes
  (`fontdue` Segoe UI metrics at the capture DPR, converted to logical px).

States: S1 idle ortho (office-archetype) · S2 idle perspective
(ordinary-house, fov 45) · S3 zoomed top view (ordinary-house `top`) ·
S4 section clip active (ordinary-house, clip x = 6.0 m) · S5 hover ·
S6 selected single (pinned label) · S7 multi-select 3 · S8 many-materials (no legend in V0) · S9 many-materials (no legend in V0) · S10 empty scene (empty-building) · S11 error
state · S12 motion mid-transition (progress 0.5, long-names) · S13 DPR 2 of
S1 and S6 (two states: `S13-dpr2-s1-idle-ortho-office` and
`S13-dpr2-s6-selected-single-office`). `L1-loading-office`,
`B1-fit-families` and `B2-zoom10-families` are preflight extras and have no
committed goldens (they are captured by the harness ephemerally).

The picks JSON (`<id>.picks.json`) is regenerated and byte-compared by the
harness rather than committed here.

Golden comparison budget (enforced by `P10-09`): 0.10 % differing pixels at
DPR 1, per-channel tolerance 2; a state whose camera moved by 1° exceeds the
budget (the harness control moves S1's yaw by 1° and measures ~6.3 %). The
goldens are valid only on the adapter recorded in their manifest; re-baseline
with `scripts/design-eval.ps1 -UpdateGoldens` on a different machine.

```powershell
# Re-capture every golden (needs Rust + Blood + the built viewer DLL)
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\design-eval.ps1 -Out design-eval-out -UpdateGoldens
```
