# scarpa-sense

Deterministic Rust sensor for the paper loop (`loop/sense`, package `scarpa-sense`, library
`scarpa_sense` + binary `scarpa-sense`). It turns a paper drawing into `scarpa.sensed/1`:
integer micrometre paper coordinates (origin bottom-left, +X right, +Y up, angles in signed
millidegrees, CCW positive) with per-entity `residual_um` and `confidence`, and an honest
`paper.calibration` (`known` | `unclaimed`).

Everything is measured by deterministic geometry. There is no LLM/VLM, no network or cloud
call, no OpenCV, no Python, no wall clock, no randomness except the fixed-seed speckle of the
synthetic generator, and no locale-dependent formatting. Same input → byte-identical
JSON/PNG.

Dependencies (exact pins in `Cargo.toml`, all from the local cargo registry cache):
`serde 1.0.230` (derive), `serde_json 1.0.157`, `png 0.18.1`, `sha2 0.10.9`.

## Layout

| File | Contents |
|---|---|
| `src/lib.rs` | `SenseError` (typed errors, exit-code mapping), SHA-256 hex, mm formatting |
| `src/schema.rs` | `scarpa.sensed/1` structs/enums (`SensedDrawing`, `Source`, `Paper`, `Entity`, …) |
| `src/geom.rs` | distances, RDP, convex hull, Gaussian elimination, 3×3 homography solve/inverse |
| `src/dxf.rs` | ASCII DXF parser |
| `src/synthetic.rs` | built-in A4 test sheet renderer + exact ground truth |
| `src/image.rs` | PNG → paper quad → homography → rectified ink → skeleton → line/polyline fit |
| `src/main.rs` | CLI and argument parsing |
| `src/atomic.rs` | all-or-nothing multi-file writes (stage temps, flush+sync, rename with backup rollback) |
| `tests/dxf_tests.rs` | DXF entity/units/error coverage, full-turn ARC → circle, bulge/ellipse/spline mapping, closed clamped semantics, spline caps/fallback/skip warnings, random malformed SPLINE robustness |
| `tests/property_tests.rs` | property-based JSON/schema/DXF robustness checks (added by the test/property pod) |
| `tests/roundtrip_tests.rs` | synthetic → image round-trip, calibration, determinism, malformed PNG |
| `tests/cli_tests.rs` | binary exit codes, typed stderr, rollback atomicity, warnings, curve JSON determinism, end-to-end subcommands |

## Build and test

```powershell
. .\scripts\env.ps1          # CARGO_TARGET_DIR etc. (worktree/caches on C:)
cd loop\sense
cargo test --offline
cargo build --release --offline
# binary: $env:CARGO_TARGET_DIR\release\scarpa-sense.exe
```

## CLI

```
scarpa-sense dxf IN.dxf OUT.json [--paper WxH_MM] [--units mm|cm|m]
scarpa-sense synthetic OUT.png OUT.truth.json [--skew DEG] [--noise N] [--paper WxH]
scarpa-sense synthetic --out-png OUT.png --out-truth OUT.truth.json [same options]
scarpa-sense image IN.png --out OUT.json [--paper WxH_MM] [--max-res PX]
scarpa-sense --help
```

* `--paper WxH` is in millimetres. `dxf` defaults to **assumed** A3 landscape 420×297;
  `synthetic` defaults to 297×210; `image` has no default size — omitting `--paper` makes
  `calibration: "unclaimed"` (the paper frame is then an assumed A3 frame and the note says so).
* `--units` (dxf): `mm` (default), `cm`, `m` → µm factor 1 000 / 10 000 / 1 000 000.
* `--skew DEG` (synthetic): rotation plus slight perspective, `|DEG| ≤ 10` (default 0).
* `--noise N` (synthetic): deterministic speckle intensity `0..255` (default 0).
* `--max-res PX` (image): rectified paper width in pixels, `200..4000` (default 1200); the
  rectified height follows the paper aspect ratio.
* Exit codes: `0` success; `1` typed failure with `scarpa-sense for <path>: <reason>` on
  stderr (no output written); `2` usage error with `scarpa-sense for usage: <reason>`.
* Outputs are written all-or-nothing: bytes go to a sibling temp file, are flushed and synced,
  and targets are replaced by rename only after all temp writes succeeded. Existing regular-file
  targets are moved to sibling backups before replacement; if any rename fails, already-placed
  outputs are removed, pre-existing targets are restored from backups, and all temps/backups
  are deleted. A failed run never creates, truncates or removes an output that existed before
  it ran (`synthetic` stages both files before renaming either).

Examples:

```powershell
scarpa-sense synthetic sheet.png sheet.truth.json --skew -7 --noise 100
scarpa-sense image sheet.png --paper 297x210 --out sheet.sensed.json
scarpa-sense image sheet.png --out unclaimed.sensed.json            # calibration: unclaimed
scarpa-sense dxf plan.dxf plan.sensed.json --units mm --paper 420x297
```

## Output schema — `scarpa.sensed/1`

```json
{
  "schema": "scarpa.sensed/1",
  "source": { "kind": "dxf|image|synthetic", "name": "file-name", "sha256": "<hex of source bytes>" },
  "paper": { "width_um": 297000, "height_um": 210000, "calibration": "known|unclaimed", "note": "basis" },
  "entities": [
    { "sensed_id": "s1", "kind": "line", "layer": "0", "a_um": [0, 0], "b_um": [100000, 0],
      "residual_um": 0.0, "confidence": 1.0 }
  ]
}
```

Every entity always carries `sensed_id` (`s1..sn`, deterministic order), `kind`, `layer`,
`residual_um`, `confidence`; only the keys of its own kind are present:

| kind | extra keys |
|---|---|
| `line` | `a_um: [i64;2]`, `b_um: [i64;2]` |
| `polyline` | `points_um: [[i64;2]]`, `closed: bool`, optional `bulges_mdeg: [i64]` (signed millidegrees, one per vertex; omitted when all straight / empty) |
| `arc` | `center_um`, `radius_um`, `start_mdeg`, `sweep_mdeg` |
| `circle` | `center_um`, `radius_um` |
| `ellipse` | `center_um`, `major_radius_um`, `minor_radius_um`, `rotation_mdeg`, `start_mdeg`, `sweep_mdeg` (360000 = full ellipse) |
| `spline` | `control_points_um: [[i64;2]]`, `degree` (1..3), `closed: bool` (clamped uniform B-spline; closed = periodic wrap) |
| `text` | `position_um`, `height_um`, `rotation_mdeg`, `text` |

The `scarpa.sensed/1` extension is additive: older emitted JSON without `bulges_mdeg`, `ellipse` or
`spline` stays valid, and `bulges_mdeg: []` is accepted on input and omitted on output. `bulges_mdeg[i]`
is the included arc angle of the segment from vertex `i` to the next (wrapping last→first when
`closed`), 0 = straight chord, positive CCW, `|angle| < 360000`; it is AutoCAD's bulge expressed as an
exact integer angle (`bulge = tan(θ/4)` is derived, never stored).

* `source.sha256` is the SHA-256 of the raw input bytes (DXF/PNG); for `synthetic` it is the
  SHA-256 of the generated PNG, and `source.name` is the PNG file name.
* `paper.note` always states the calibration basis, including assumed paper sizes.
* `calibration` is `known` only when the paper scale is established from a declared basis
  (declared sheet size / units). For `image` it is `known` iff `--paper` was given **and** the
  paper quad was detected; otherwise `unclaimed` with the reason in `note`.
* Sensed entities are geometry only — no semantic labels (`wall`, `door`, …).
* `residual_um` is 0 for vector input and the fitted RMS error in µm. For the raster sensor it
  is the RMS distance of the original ink pixels to the fitted segment chain, so it includes
  the ink stroke half-width (clean sheet ≈200–380 µm, never 0).
* `confidence` is a bounded heuristic scale in `[0,1]`, not a probability: vector input uses
  `1.0`; the raster sensor uses `clamp(1 − residual_um / 2000 µm)`. `calibration` is
  `unclaimed` whenever the paper scale is not established from a declared basis.

## DXF reader (`src/dxf.rs`)

ASCII DXF (UTF-8; BOM, CRLF/LF/CR and whitespace around group codes/values are tolerated).
Group code/value pairs are parsed, other sections are skipped, and the `ENTITIES` section is
read until `ENDSEC`/`EOF`.

| Entity | Group codes used | Notes |
|---|---|---|
| `LINE` | 10/20, 11/21 | zero-length lines are refused |
| `LWPOLYLINE` | 90 count, 70 flags (bit 1 = closed), repeated 10/20 and per-vertex 42 bulge | each bulge `b` becomes `θ = 4·atan(b)` rounded to signed millidegrees (`b = ±1` → `±180000`; `|θ| < 360000`, saturated values clamp to `±359999`); missing 42 → 0; `bulges_mdeg` is omitted when every bulge rounds to 0; declared count must match; repeated closing vertex (and its bulge) of a closed polyline is dropped |
| `ARC` | 10/20 centre, 40 radius, 50 start°, 51 end° | `start_mdeg` normalised to `[0, 360000)`; `sweep_mdeg` positive CCW: `end ≤ start` adds 360°. A full-turn ARC (`start == end` after normalisation, e.g. `0/0`, `45/45`, `450/90`, `360/0`, `180/-180`) is emitted as a `circle` `{center_um, radius_um}`, never as an `arc` with `sweep_mdeg ≥ 360000` |
| `CIRCLE` | 10/20, 40 | radius must be positive |
| `ELLIPSE` | 10/20 centre, 11/21 major-axis endpoint vector (relative to centre), 40 minor/major ratio, 41/42 start/end parameter (radians) | major radius = vector length in µm (rounded, must be > 0); minor radius = `round(major × ratio)` (ratio in `(0, 1]`, minor > 0 and ≤ major); `rotation_mdeg = atan2(y, x)` normalised to `[0, 360000)`; parameters are CCW, `end ≤ start` adds 360°, defaults are `0..2π`, and equal parameters (including `0..2π`) yield `sweep_mdeg = 360000` (full ellipse) |
| `SPLINE` | 70 flags (bit 1 = closed), 71 degree (default 3), 72/73 knot/control counts, 40 knots, 10/20 control points, 41 weights | emitted as **open** `spline` (`closed: false`) when degree is 1..3, all weights are 1, and the knot vector is clamped uniform for the control count within tolerance (`1e-6 × knot span`, any affine parameter scaling). A clamped knot vector defines the open clamped curve over its control points; `scarpa.plan/1`'s `closed` means periodic control-polygon wrap, so a DXF closed flag on clamped knots is cleared (kept open, exact clamped geometry) and counted with a warning. Other splines of degree 1..8 (non-uniform knots, rational weights supported in homogeneous form, degree 4..8) are flattened with de Boor to a `polyline` with an approximated warning; clamped splines are flattened open (never with a spurious closing chord). Fit-point-only splines, degrees > 8, > 1024 control points and > 2048 knots are skipped with deterministic warnings |
| `TEXT` | 10/20, 40 height, 50 rotation (default 0), 1 text | alignment/justification ignored |
| `MTEXT` | 10/20, 40 height, 50 rotation (default 0), 3 chunks + 1 text | code-3 chunks are concatenated before code 1; formatting codes are kept verbatim; direction vector 11/21 is ignored |

Layer = group code 8 (trimmed, default `"0"`). Valid plan tokens (`[A-Za-z0-9_\-.#]`, ≤ 64
bytes) pass through unchanged; any other layer name is deterministically sanitised (invalid
characters → `_`, truncated to 64 bytes, empty → `"0"`) and counted with a warning so
`import-sensed` can accept the file. Coordinates and radii are converted from the declared
drawing units to integer micrometres (rounded); angles/ratios are unitless. Unsupported entity
types (`INSERT`, `HATCH`, `DIMENSION`, `POINT`, …) are skipped, never guessed. Only unsupported
entities inside the `ENTITIES` section are counted (other sections are skipped wholesale). On
success the CLI prints deterministic warning lines to stderr in fixed order:

1. unsupported entities, sorted by upper-case type with counts, e.g.
   `scarpa-sense: skipped 3 unsupported entities (HATCH=2, INSERT=1)`;
2. sanitised layer names, e.g. `scarpa-sense: sanitised 1 layer name to an ASCII token`
   (plural: `sanitised N layer names to ASCII tokens`);
3. skipped fit-point-only splines, e.g. `scarpa-sense: skipped SPLINE (no control points)`;
4. skipped splines by reason, sorted, e.g. `scarpa-sense: skipped SPLINE (unsupported degree)`
   (`too many control points`, `too many knots`);
5. closed clamped splines kept open, e.g.
   `scarpa-sense: imported SPLINE (closed clamped spline kept open)`;
6. splines flattened to polylines, sorted by reason and counted, e.g.
   `scarpa-sense: approximated SPLINE (non-uniform knots) as polyline` (plural:
   `scarpa-sense: approximated 2 SPLINE entities (non-uniform knots) as polyline`).

Clean input is silent, stdout stays empty and the emitted `scarpa.sensed/1` JSON is unchanged
(unsupported entities simply do not appear). The `DxfReport` returned by
`parse_dxf_with_report` carries `skipped`, `approximated` (reason → count), `skipped_splines`,
`skipped_spline_reasons` (reason → count), `closed_clamped_splines` and `sanitised_layers`.

Assumptions / limits: 2D WCS only (extrusion 210/220/230 and OCS are ignored); `INSERT`/blocks
are not exploded; binary DXF, UTF-16 DXF and invalid UTF-8 are typed errors; the paper frame
is assumed A3 landscape unless `--paper` is given (the note says "assumed"); `calibration` is
`known` because the drawing units are declared and vector input has no measurement error.
Malformed pairs, non-numeric codes/values, missing required codes, zero-length lines, negative
or zero radii, invalid ellipse vectors/ratios, spline degree < 1 or > control points − 1,
non-positive weights, non-finite/degenerate knot domains and mismatched
vertex/knot/control-point counts are typed errors with the line number. Hostile-input caps:
input ≤ 64 MiB (`MAX_DXF_BYTES`), ≤ 2,000,000 group/value pairs, ≤ 200,000 entities; SPLINE
direct import accepts degree 1..3 and ≤ 1024 control points / ≤ 2048 knots (matching the plan
spline contract); degree 4..8 is flattened; degree > 8 and larger counts are skipped with a
warning. Flattened splines are sampled deterministically over the knot domain
(`clamp(32·(n + degree), 64, 4096)` steps, rounded to integer µm, consecutive duplicates
removed, repeated closing point dropped when a periodic closed spline repeats its start) — they
are approximations, not exact spline geometry, and carry `residual_um: 0`, `confidence: 1`.
SPLINE fit points (11/21) are ignored when control points exist.

## Synthetic generator (`src/synthetic.rs`)

Canvas 1600×1200 RGB PNG: dark background `#1C2026`, paper quad `#F6F6F2`, ink `#121212`
(hard edges, no anti-aliasing). The paper is rendered through a homography from paper mm to
image pixels; `--skew` rotates the paper quad about the canvas centre and adds a small
perspective trapezoid (top/bottom width factors `1 ± 0.003·skew`). The built-in test plan is
drawn in a 297×210 mm design frame (scaled uniformly and centred if `--paper` differs):

| # | Primitive | Geometry (mm, origin bottom-left) |
|---|---|---|
| 1–4 | `line` ×4 (room walls) | (32,30)–(265,30), (267,32)–(267,178), (265,180)–(32,180), (30,178)–(30,32) |
| 5–6 | `line` ×2 (partition with gap) | (148,30)–(148,90), (148,110)–(148,180) |
| 7 | `polyline` (open, L-shaped) | (40,155) → (100,155) → (100,125) → (65,125) |
| 8 | `arc` | centre (210,110), r = 40, start 30°, sweep 110° |
| 9 | `circle` | centre (185,62), r = 20 |

Plan strokes are 0.9 mm wide. A decorative 0.5 mm border frame at 7 mm inset and four corner
registration crosses centred 11 mm from the corners are drawn inside the outer 14 mm band
that the raster sensor ignores; they are sheet furniture and are **not** part of the truth.

The wall lines have 2 mm gaps at the four corners on purpose: the v0 sensor never splits a
closed loop into lines, so connected walls would be sensed as one closed polyline. With the
gaps, every wall is recovered as a line, while the circle is recovered as the single closed
polyline.

`--noise N`: fixed-seed SplitMix64 stream over all 1 920 000 canvas pixels; each pixel is
replaced by a random grey with probability `(N/255)·0.03` (N = 100 → 1.18 % of pixels;
N = 255 → 3 %). It is applied after rasterisation to the whole canvas (paper, ink and
background).

Truth JSON = `scarpa.sensed/1` with `source.kind = "synthetic"`, `calibration = "known"`,
the nine primitives above converted exactly to integer µm, `residual_um = 0.0`,
`confidence = 1.0`, layer `"0"`.

## Raster image sensor (`src/image.rs`, `src/geom.rs`)

Input: PNG (8/16-bit grey, grey+alpha, RGB, RGBA, palette; expanded to 8-bit luma, alpha
composited over white; 16..20000 px per side, ≤ 100 MP). Header dimensions are validated
before any frame-sized buffer is allocated; the decoder uses an explicit
`png::Limits { bytes: 400 MiB }` and rejects frames over 400 MiB (`MAX_PIXELS × 4`, worst-case
normalised RGBA). Worst-case allowed peak allocation is ~500 MB (400 MB normalised frame +
100 MB luma); all smaller images allocate proportionally. Output: `scarpa.sensed/1` with
`source.kind = "image"`.

1. **Paper quad.** Otsu threshold on luma (requires a luma gap ≥ 25 between class means and a
   bright fraction of 5–95 %). All 4-connected bright components with area ≥ max(64 px,
   0.3 % of image) contribute their boundary pixels (so a closed border frame that splits the
   sheet white into an outer ring and an interior does not shrink the paper); small bright
   speckle is ignored. The convex hull is reduced to four corners: vertices within 2 px of
   their chord are trimmed, then the maximum-area quadrilateral is chosen (brute force up to
   28 hull vertices). Corners are ordered top-left → top-right → bottom-right → bottom-left
   and the quadrilateral is validated (convex, area ≥ 3 % of image, every edge ≥ 20 px).
2. **Rectification.** 3×3 homography from the detected quad to a rectified paper raster of
   `--max-res` width (default 1200 px) and aspect-derived height, solved as an 8×8 linear
   system by Gaussian elimination with partial pivoting in `f64`; inverted via the adjugate;
   bilinear sampling of luma at pixel centres.
3. **Ink.** A 14 mm band around the paper edge is excluded. Paper white level is the 85th
   luma percentile inside the usable area (must be ≥ 80, else typed error "too dark"). Ink =
   luma < 0.5 × paper white level. A 3×3 morphological closing fills pinholes. Ink components
   are 8-connected; those smaller than 40 px scaled by `(width/1200)²` (min 12 px) are dropped.
4. **Skeleton & tracing.** Zhang–Suen thinning per component. Skeleton graph = 8-neighbours,
   skipping a diagonal edge when an orthogonal common neighbour is alive (removes
   staircase-triangle false junctions). Short terminal branches at junctions (< 2.5 mm) are
   pruned unless they continue a long branch straight (within 25°); tracing repeats after each
   pruning round. Pure cycles are traced as closed chains. Short pinhole "bubble" chains
   (self-loops < 14 px; duplicate chains between the same two junctions shorter than 14 px) are
   dropped. At junctions, chains whose outgoing directions are within 25° of a straight
   continuation are merged (look-ahead 10 px), so e.g. a wall split by a partition T-junction
   becomes one line.
5. **Simplification & classification.** Chains are mapped to paper millimetres
   (`x = (px+0.5)·W/width`, `y = H − (py+0.5)·H/height`, i.e. raster y is flipped, origin
   bottom-left) and simplified with Ramer–Douglas–Peucker (ε = 0.9 mm; closed loops split at
   the point farthest from the start). 2 points → `line`; 3+ points → `polyline`
   (`closed: true` only for traced cycles). Consecutive points closer than 0.2 mm are merged;
   entities shorter than 2.0 mm are discarded.
6. **Residual & confidence.** For each kept entity, every original ink pixel of its component
   is assigned to the nearest fitted entity of that component; `residual_um` is the RMS
   distance (µm, rounded to 0.1 µm) of the pixels assigned to it, and
   `confidence = clamp(1 − residual_um / 2000 µm, 0, 1)` (rounded to 4 decimals). All entities
   get layer `"0"`.

## Limitations and honesty

* **No arc/circle/text understanding in raster v0.** The image sensor emits only `line` and
  `polyline`: arcs become open polylines, circles closed polylines, text strokes are sensed as
  tiny polylines or missed. There is no text recognition, no arc/circle fitting, no semantic
  labelling.
* **14 mm border band is never sensed.** Geometry within 14 mm of any paper edge (border
  frames, registration marks, plans near the sheet edge) is ignored by design.
* **Upright paper only.** The image top-left corner is assumed to be the paper top-left
  corner; sheets rotated ~90°/180°/270° are not re-oriented. Synthetic `--skew` is limited to
  ±10°.
* **Paper detection is a bright-convex-quad heuristic.** It assumes a bright sheet on a dark
  background with four visible corners. If the quad is not found (blank image, low contrast,
  cut-off corner, non-convex occlusion), the sensor falls back to the full image frame,
  forces `calibration: "unclaimed"`, and records the reason in `paper.note` (it errors with
  "too dark" if no bright paper exists in the rectified frame). It does not use EXIF/DPI.
* **Declared paper is trusted.** With `--paper` and a detected quad, `calibration` is
  `known`; declaring the wrong paper size yields correspondingly wrong coordinates. Without
  `--paper`, the frame is an assumed A3 420×297 mm and `calibration` is `unclaimed` (note
  says so) — no silent scale assumption.
* **`residual_um` includes the ink stroke half-width.** It is the RMS distance of *original
  ink pixels* (not centreline samples) to the fitted segment chain; for the 0.9 mm synthetic
  strokes it is ~200–440 µm even on a perfect sheet. `confidence` is the bounded heuristic
  `clamp(1 − residual_um / 2000 µm)` (2000 µm nominal), not a probability.
* **Approximation tolerances.** RDP ε = 0.9 mm means corners can be cut by up to ~0.9 mm
  (measured worst point-to-truth deviation ≤ 0.93 mm). Morphological closing can fill
  pinholes ≤ 2 px and bridge gaps of ~1–2 px (≈0.25–0.5 mm at A4/1200 px). Junction merging
  only handles straight-through continuations (within 25°): two non-collinear strokes meeting
  at a junction stay separate entities ending at the junction, and a closed loop is never
  split into individual lines (a closed room rectangle would come out as one closed polyline).
* **Resolution guidance.** Default 1200 px gives ~4 px/mm on A4 (297 mm). For A3 (420 mm)
  use `--max-res 1600` or more: measured on the A3 synthetic sheet, 1200 px made one rounded
  wall corner a 3-point polyline (still within geometry tolerance), while 1600 and 2000 px
  recovered all 6 lines.
* **Synthetic is a clean-room test fixture.** Hard-edged raster, uniform speckle, no camera
  blur, lens distortion, shadows, paper grain or perspective beyond `--skew`'s mild
  trapezoid. Passing the synthetic round-trip is not a claim about photographs of hand
  sketches. The synthetic plan's 2 mm wall-corner gaps are a deliberate accommodation of the
  v0 loop rule, not a property of real drawings.
* **DXF is a strict ASCII subset** (see above): no binary DXF, no blocks/INSERT expansion, no
  OCS, no text alignment; unsupported `ENTITIES` types are skipped with a counted stderr
  warning; full-turn arcs become circles; the paper frame is assumed A3 unless `--paper` is
  given. LWPOLYLINE bulges become exact integer millidegrees (`|θ| < 360000`, clamped at
  `±359999` near a full turn); ELLIPSE arcs are CCW parametric ranges only; SPLINE knots outside
  clamped-uniform/degree 1..3/unit-weight are flattened to a sampled polyline with a counted
  warning, and fit-point-only splines, degree > 8 and oversized splines are skipped with a
  warning — never silently guessed. A DXF closed flag on clamped SPLINE knots is kept open
  (with a warning): the plan spline's `closed` means periodic control-polygon wrap, not a
  clamped curve; closed periodic/non-clamped splines flattened to polyline keep the closed
  flag and repeat-drop their coincident start/end sample.
* **Determinism** holds for the same binary and platform: no clock, randomness (only the
  fixed-seed synthetic speckle), hash-map iteration order (chains/components are sorted or
  indexed deterministically), locale or network. `f64` transcendental functions
  (`atan2`, `sin`, `cos`, `hypot`) are used for distances, angles and rasterisation, so
  byte-identity across different libm/CPU implementations is not claimed, only for the same
  build.

## Measured results

Host: Windows, worktree on C:, cargo target dir on C: (`scripts/env.ps1`), cargo/rustc
1.101.0, offline build from the local registry cache.

### Tests (debug, `cargo test --offline`)

100 tests pass, 0 failed (measured 2026-12-31, review-001 fixes):

| target | tests | time |
|---|---|---|
| unit tests in `src/` (atomic, schema, geom, dxf, synthetic, image) | 39 | 0.02 s |
| `tests/dxf_tests.rs` (incl. closed clamped semantics, high degree/caps, layer tokens, random SPLINE fuzz) | 29 | 0.04 s |
| `tests/property_tests.rs` | 11 | 0.16 s |
| `tests/roundtrip_tests.rs` | 11 | 18.33 s |
| `tests/cli_tests.rs` (incl. curves JSON determinism and spline warnings) | 10 | 6.85 s |
| **test execution total** | **100** | **~25.5 s** (budget < 30 s debug); incremental recompile ~5 s; release build ~5 s |

Round-trip thresholds asserted in `tests/roundtrip_tests.rs`: every one of the 6 truth lines
matched one-to-one with endpoints ≤ 2.0 mm and line angle < 2.0°; precision/recall of all
entities by 0.25 mm point sampling ≤ 1.5 mm deviation; every entity residual ≤ 1000 µm;
confidence equals `clamp(1 − residual/2000)`; 9 sensed entities (6 lines, 3 polylines, 1
closed) on every scenario; determinism (two synthetic runs byte-identical PNG and truth JSON;
two sensor runs byte-identical JSON; CLI re-run byte-identical files).

Measured sensor accuracy on the synthetic scenarios (debug test run, same assertions):

| scenario | truth lines matched | max endpoint error | max line angle | entity precision / recall (worst deviation) | residual range | min confidence |
|---|---|---|---|---|---|---|
| clean (skew 0, noise 0) | 6 / 6 | 0.363 mm | 0.000° | 9/9, 9/9 (0.631 / 0.930 mm) | 203.3–377.7 µm | 0.811 |
| skew +6° | 6 / 6 | 0.493 mm | 0.203° | 9/9, 9/9 (0.658 / 0.658 mm) | 266.1–395.4 µm | 0.802 |
| skew −7° | 6 / 6 | 0.569 mm | 0.238° | 9/9, 9/9 (0.423 / 0.794 mm) | 284.8–331.8 µm | 0.834 |
| noise 100 | 6 / 6 | 0.363 mm | 0.000° | 9/9, 9/9 (0.631 / 0.930 mm) | 208.2–381.4 µm | 0.809 |
| skew −7° + noise 100 | 6 / 6 | 0.569 mm | 0.238° | 9/9, 9/9 (0.423 / 0.794 mm) | 290.5–333.5 µm | 0.833 |

("worst deviation" = worst sensed→truth / truth→sensed sample distance; line precision and
recall are both 1.00 in all rows.) In the same manual sweep, noise 150 with skew −8° and noise
255 with skew 0° also produced 6 lines + 3 polylines (1 closed); those are not separate CI
scenarios.

### Release timings (`cargo build --release --offline`, 5 runs each, wall clock incl. process start)

| command | min | avg | max | budget |
|---|---|---|---|---|
| `scarpa-sense synthetic clean.png clean.truth.json` | 0.069 s | 0.071 s | 0.073 s | — |
| `scarpa-sense image clean.png --paper 297x210 --out …` | 0.072 s | 0.078 s | 0.083 s | < 2 s reported, 20 s ceiling |
| `scarpa-sense image sn.png --paper 297x210 …` (skew +7°, noise 150) | 0.084 s | 0.097 s | 0.110 s | < 2 s reported, 20 s ceiling |

A3 sheet (`--paper 420x297`, skew +5°, noise 80) with `image --max-res 1600` and `2000`:
9 entities, 6 lines + 3 polylines (1 closed); at `--max-res 1200` the right wall came out as a
3-point polyline due to a rounded corner at 2.86 px/mm.
