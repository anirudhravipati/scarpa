# Curve trace tool — fit, verify and overlay a curve on the reference paper

The worker runs showed the gap: a worker looking at a plan can read labels and rough geometry,
but has no deterministic way to turn "this curved stroke on the sheet" into exact Scarpa curve
parameters and confirm the fit. This tool is the agent's **curve sensor**. The worker still
chooses what to trace and confirms the commit; the tool measures, fits, reports residual and
draws an overlay so the worker can see whether its equation really lies on the paper.

## What it does

Given a reference raster image (a sheet, a crop, later a camera frame) and a region of interest
(ROI), the tool:

- **`fit`** — extracts the ink points in the ROI, fits a requested curve model (from a seed the
  worker supplies or a deterministic initialisation), and returns the fitted parameters ready
  to be committed as a `drawing.*.create` command, plus fit statistics and an overlay image.
- **`check`** — takes an already-authored Scarpa curve (or command args) in paper coordinates
  and compares it against the reference image: distance from ink pixels to the curve, support
  coverage, residual, and the same overlay. This closes the worker's loop: author → check →
  refine → commit without guessing.

Neither operation mutates a plan. The worker commits with `scarpa-loop exec`, preserving actor,
preview/commit and the register.

## Interface (v0: `scarpa-trace`, Rust, offline, deterministic)

CLI: `scarpa-trace fit --spec SPEC.json --out DIR` / `scarpa-trace check --spec SPEC.json --out DIR`.
`SPEC.json` (`scarpa.trace/1`):

```json
{
  "schema": "scarpa.trace/1",
  "op": "fit|check",
  "image": { "path": "crop.png", "roi_px": [x0, y0, x1, y1] },
  "calibration": { "kind": "pixel", "px_per_mm": 3.7795, "origin_px": [0, 0] }
              | { "kind": "paper_rect", "px": [x0, y0, x1, y1],
                  "paper_um": [0, 0, 420000, 297000] },
  "model": "line|circle|arc|ellipse|bezier|bspline",
  "seed": { ...model-specific... },
  "entity": { ...for op=check: Scarpa command args or entity JSON... },
  "options": { "sagitta_um": 50, "max_residual_px": 2.0, "min_support_px": 40 }
}
```

Model seeds / outputs (paper µm, angles CCW mdeg):
- **line**: seed `{a_um,b_um}` → output `drawing.line.create` args.
- **circle**: seed `{center_um, radius_um}` or `{points_um:[p1,p2,p3]}` → `drawing.circle.create`.
- **arc**: seed `{points_um:[...]}` (≥3 on the arc) or `{center_um,radius_um,start_mdeg,sweep_mdeg}`
  → `drawing.arc.create`.
- **ellipse**: seed `{center_um, major_radius_um, minor_radius_um, rotation_mdeg, start_mdeg?,
  sweep_mdeg?}` or bounding box + rotation → `drawing.ellipse.create`.
- **bezier**: seed `{control_points_um:[p0..p3]}` (cubic; cubic Bézier fit) → spline degree 3
  control points (exact cubic Bézier = degree-3 clamped B-spline with 4 control points? Use
  our spline entity representation; document conversion).
- **bspline**: seed `{control_points_um, degree, closed}` → `drawing.spline.create`.

Fitting method: extract ink pixels in ROI (threshold/binarise), keep the skeleton/points near
the seed curve (association radius), fit by deterministic least squares (line/circle closed-form
or Gauss-Newton; ellipse conic/Algebraic-to-geometric refinement; Bézier/B-spline control-point
least squares with chord-length parameterisation and a few deterministic reparameterisation
iterations). Iterate until stable; no randomness; same inputs → same bytes.

Result `DIR/result.json` (`scarpa.trace.result/1`):
```json
{
  "schema": "scarpa.trace.result/1",
  "op": "fit",
  "ok": true,
  "model": "arc",
  "command": { "name": "drawing.arc.create", "version": 1, "args": { ... } },
  "statistics": {
    "ink_points": 0, "support_points": 0, "coverage": 0.0,
    "rms_px": 0.0, "rms_um": 0.0, "max_px": 0.0,
    "within_tolerance": true, "confidence": 0.0
  },
  "overlay": "overlay.png",
  "notes": ["..."]
}
```
- `fit` with too little ink/support returns `ok:false` with a typed reason, no command;
  "cannot fit" is honest, not a guess.
- `check` outputs the same statistics for the supplied entity/curve (projected/transformed to
  pixel space with calibration), and `within_tolerance`.
- `overlay.png`: the reference crop with the fitted/authored curve in a distinct colour
  (green if within tolerance, orange/red if not), residual whiskers to ink points, ROI box,
  and a small legend with the statistics. Deterministic.
- Calibration: `pixel` maps pixels to paper µm by scale+origin; `paper_rect` maps a pixel
  rectangle to a paper rectangle (affine/rectilinear; homography optional later). If no
  calibration, parameters are in pixel space and the caller is told so; the tool never assumes
  a scale.

## Honesty and scope

- The tool measures the fit it actually achieved: `rms_px`/`rms_um`/coverage are reported, not
  asserted; a curve that fits badly says so and the overlay shows why. No semantic labels; no
  automatic conversion of the whole sheet; one curve chain per call in v0.
- Raster only in v0 (PNG/JPEG/TIFF decode via cached Rust crates or accept PNG); later the same
  tool runs on camera frames and on vector PDF/DXF geometry.
- Skills: not applicable (sensor/geometry engineering, not UI design).
