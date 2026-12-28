# Phase 10 viewer goldens

Golden layout for the `scarpa view` capture contract (Design Consultant brief
`ac847b40` rev 1, §1.5 and P10-09). One triple per capture state under
`examples/design-eval/viewer/`:

- `<id>.png` — the captured frame at the state's `--size` x `--dpr`
  (1600 x 1000 px at DPR 1, 3200 x 2000 px at DPR 2), drawn by the Rust/wgpu
  backend from the same paint function as the window (chrome + viewport);
- `<id>.manifest.json` — the two-part manifest (`stable` byte-compared across
  runs, `measured` reported and never byte-compared);
- `<id>.layout.json` — the chrome DOM equivalent (regions, texts, swatches,
  hit targets, state).

States: S1 idle ortho (office-archetype) · S2 idle perspective
(ordinary-house, fov 45) · S3 zoomed top view (ordinary-house `top`) ·
S4 section clip active (ordinary-house, clip x = 6.0 m) · S5 hover ·
S6 selected single · S7 multi-select 3 · S8 legend expanded (many-materials,
18) · S9 legend collapsed · S10 empty scene (empty-building) · S11 error
state · S12 motion mid-transition (progress 0.5, long-names) · S13 DPR 2 of
S1 and S6 (two state files: `S13-dpr2-s1-idle-ortho-office` and
`S13-dpr2-s6-selected-single-office`). `L1-loading-office`, `B1-fit-families`
and `B2-zoom10-families` are preflight extras exercising the loading phase,
the big-fixture fit-all and the x10 detail zoom.

## Status pre-Rust

**No PNG golden exists in this directory yet.** The Rust/wgpu renderer and
its id buffer are not built (Rust is not installed on this workstation), so
`scarpa view --capture-png` validates the CLI, the state, the view, the
camera, the layout and the CPU picks and then refuses typed
`scarpa view for <path>: viewer backend not available (Rust/wgpu backend not
built)` (exit 1, nothing written).

The harness reports the frame checks `P10-01`..`P10-12` as
`NOT IMPLEMENTED (pre-Rust)` and passes only the artefact-only subset
(`P10-nn-artefacts`, `P10-CLI`, `P10-06`, `P10-08`): layout JSON, CPU picks
JSON and the preflight manifest written by the pure-Blood
`scarpa.viewer_emit` development entry — the same `scarpa.viewer.prepare`
code the capture command runs. The PNG goldens and P10-09 (PNG byte identity
or the declared `pixel-identical<=2` tolerance) land with the Rust backend.

Golden comparison budget: 0.10 % differing pixels at DPR 1, per-channel
tolerance 2; a state whose camera moves by 1 degree must exceed the budget.
Goldens are captured with `--adapter cpu` (software/WARP) as the deterministic
reference; performance is measured with `--adapter gpu`.
