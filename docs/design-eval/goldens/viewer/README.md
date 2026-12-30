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
  (not yet built) window. **S1–S13 were captured before the legend returned
  (V0) and carry no legend pixels**; S14 is a full V1 golden (legend included);
- `<id>.manifest.json` — `scarpa.view.manifest/1`; the `measured` part is
  timing and is never byte-compared, `stable` everything else;
- `<id>.layout.json` — `scarpa.view.layout/1` with **measured** text boxes
  (`fontdue` Segoe UI metrics at the capture DPR, converted to logical px).
  The 16 V0 `.layout.json` goldens remain legend-free: the harness compares
  the capture layout with the legend additions stripped (`legend` region,
  swatches, `legend.*` texts, `legend-toggle` hit target) against the V0
  golden, and the legend itself is pinned by the 16 crops below and by the
  P10-06 layout checks.

States: S1 idle ortho (office-archetype, legend open) · S2 idle perspective
(ordinary-house, fov 45) · S3 zoomed top view (ordinary-house `top`) ·
S4 section clip active (ordinary-house, clip x = 6.0 m) · S5 hover ·
S6 selected single (pinned label) · S7 multi-select 3 · S8 many-materials
(legend open, 18 swatches) · S9 many-materials (legend collapsed, the
`Materials (18)` chip) · S10 empty scene (empty-building — no legend at all) ·
S11 error state (no legend at all) · S12 motion mid-transition (progress 0.5,
long-names) · S13 DPR 2 of S1 and S6 (two states:
`S13-dpr2-s1-idle-ortho-office` and `S13-dpr2-s6-selected-single-office`) ·
S14 long material name (60-char id wrapped over 2 lines; V1 golden, legend
open, 36 px rows). `L1-loading-office`, `B1-fit-families` and
`B2-zoom10-families` are preflight extras and have no committed full-frame
goldens (they are captured by the harness ephemerally); L1 has no legend
(loading), B1/B2 have a committed legend crop.

**Legend-region goldens** (`legend/<state>.legend.png`, 16 crops: S1–S9, S12,
S13 ×2, S14, E1, B1, B2): the device-pixel crop of the layout's `legend`
region from each capture, compared exactly (tolerance 2, 0 changed px
allowed) by P10-06 — S9's crop is the collapsed chip; states with no loaded
materials (S10, S11, L1, E2) have no legend region and no crop. **Masking:**
the S1–S13 PNG goldens are the V0 captures made before the legend returned;
the harness masks the legend rect (from the capture's own layout) in that
full-frame comparison — changed pixels must be 0 outside it — and pins the
region by its own `legend/` golden; S14 is a full V1 golden. The legend
panel is content-height: `rows_y + shown_rows × row_h + 8`, snapped to the
8 px grid and clamped to the viewport inset, `row_h` 20 px (36 px when a
label wraps) — so the masked rect follows each state's panel.

The picks JSON (`<id>.picks.json`) is regenerated and byte-compared by the
harness rather than committed here.

**Viewer v1b:** the 17 golden PNGs are unchanged (0 px); 7 of them draw
instanced types (S1, S5, S6, S7, both S13 states, E1; the other 10 have
`instanced_types: 0`) — the instanced renderer is pixel-identical to the
merged reference on every state that uses the instanced path (P10-09). LOD
shells are an approximation and not golden-covered (no golden state selects
a coarser shell: every instanced type in office-archetype is a 2-triangle
quad with one exact shell). Only the compared `counts` block was re-pinned
for the instanced path (draw calls: S1 34 = 30 instanced draws + 4 shared
passes; S5/S6/S7 and the DPR-2 S6 state 36 = S1's 34 + 2, a hover or
selection tint and edge; S4 4; `instanced_types` 15,
`instanced_visible_instances` 930 on S1/S6).
The manifests also differ in
`binary_sha256` (16 of 17) and `measured` (17 of 17) — both excluded from
the golden comparison (see `docs/phase10-viewer.md`, Artefacts as built).

**Linework card golden** (`linework-card-v1.png`, 720 × 480, 40 351 bytes,
sha256 `09904a0c…84bf`): not a capture state — the RQ-172 synthetic linework
card rendered on WARP through the viewer DLL bench mode `linework`
(`viewer/src/linework.rs`), good path only (single-pass analytic coverage).
P10-14 compares it with the same **0.10 % / tolerance 2** budget as P10-09
and additionally requires two WARP bench runs in the same harness run to be
byte-identical. It was added as a new file without touching or re-pinning any
state golden or legend crop; `-UpdateGoldens` re-pins it only when the card
definition changes on purpose.

Golden comparison budget (enforced by `P10-09`): 0.10 % differing pixels at
DPR 1, per-channel tolerance 2; a state whose camera moved by 1° exceeds the
budget (the harness control moves S1's yaw by 1° and measures 10.62 % of
pixels in the committed report — `golden_control_pct` 10.617). The
goldens are valid only on the adapter recorded in their manifest; re-baseline
with `scripts/design-eval.ps1 -UpdateGoldens` on a different machine.

```powershell
# Re-capture every golden (needs Rust + Blood + the built viewer DLL)
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\design-eval.ps1 -Out design-eval-out -UpdateGoldens
```
