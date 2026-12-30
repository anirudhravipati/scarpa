# evalkit — native kernels for the design-eval harness (RQ-182)

`tools/evalkit` is a small Rust binary crate that ports the hot numeric
kernels of `scripts/design-eval.py` (PR #26 head `1147d48`). Every kernel is
**bit-identical** to the Python code it ports: same counts, same boxes, same
floats, same PIL semantics (Pillow 12.3.0, Python 3.14). No thresholds, no
rounding, no tolerance changes — the Python harness keeps every pass/fail
decision; evalkit only replaces the pixel loops and gives back the numbers.

The harness is expected to call the binary as:

```
evalkit <subcommand> <request.json> <response.json>
```

It reads one UTF-8 JSON request, writes one UTF-8 JSON response (compact, no
pretty requirement) and exits 0. On any error (missing file, bad JSON, an
input that makes Pillow itself raise, …) it writes a message on stderr,
writes **no** response file and exits nonzero (1 for a kernel/request error,
2 for a usage error). `evalkit --version` prints `evalkit 0.1.0` and exits 0.

## Build and test (offline)

```
cargo build --release --offline --manifest-path tools/evalkit/Cargo.toml
cargo test  --offline --manifest-path tools/evalkit/Cargo.toml
```

Dependencies are only `png = "0.18"` and `serde_json = "1"` (feature
`preserve_order`) — the versions already in the local cargo registry cache
from `viewer/` (resolved: png 0.18.1, serde_json 1.0.157, serde_core 1.0.230,
indexmap 2.15.0, flate2 1.2.0, miniz_oxide 0.8.9/0.9.1, fdeflate 0.3.7,
crc32fast 1.5.6, … see `tools/evalkit/Cargo.lock`). No network is needed.

The Python-vs-Rust comparison runner (needs Python 3.14 + Pillow 12.3.0, the
harness environment):

```
python tools/evalkit/tests/compare.py                 # synthetic fixtures + committed goldens/docs
python tools/evalkit/tests/compare.py --out-dir DIR   # synthetic + a harness output dir (DIR/viewer/run1, DIR/regen)
python tools/evalkit/tests/compare.py --synthetic     # synthetic fixtures only
python tools/evalkit/tests/compare.py --real          # real artefacts only
python tools/evalkit/tests/compare.py --exe PATH      # evalkit binary (default tools/evalkit/target/release/evalkit.exe)
```

`tests/py_reference.py` is the oracle: it contains the Python code copied
from `scripts/design-eval.py` wrapped to take the same request JSON evalkit
takes and return the same response JSON. `compare.py` runs evalkit and the
Python reference on every case and diffs the JSON responses by exact value
equality (plus any written `diff_out` / `grey_out` PNG pixel for pixel against
what Pillow wrote).

## Shared PNG decode semantics

Every kernel that takes a PNG decodes it with `PIL.Image.open(path).convert('RGB')`
semantics:

- colour type 0 (greyscale) 8-bit → `(g, g, g)`; 1/2/4-bit greyscale is
  expanded by bit replication (`v * 255 / max`), same as Pillow
  (`gray2` value 1 → 85, `gray4` value 1 → 17, `gray1` 1 → 255);
- colour type 2 (RGB) → as stored;
- colour type 3 (palette) → the PLTE entry (PLTE shorter than 256 entries:
  missing entries are black);
- colour type 4 (grey + alpha) → `(g, g, g)`; colour type 6 (RGBA) → first
  three channels, **alpha dropped without premultiplying**;
- tRNS is ignored after RGB conversion (verified: Pillow's `convert('RGB')`
  keeps the colour of transparent pixels, for greyscale, RGB and palette
  sources);
- interlaced (Adam7) PNGs are de-interlaced by the `png` crate;
- 16-bit PNGs are **not supported** — evalkit exits with an error naming the
  bit depth (the harness never writes or reads 16-bit PNGs in these kernels).

Original pixel colours are what the kernels compare; the harness PNGs are
8-bit RGB.

## Subcommands

### 1. `png-diff`

Port of `viewer_png_diff(a_path, b_path, tol=2, exclude=None)` and
`diff_png_pure(a_path, b_path, out_diff)` (`scripts/design-eval.py`
~978–1000 and ~729–748).

Request:

```json
{
  "a": "path/to/a.png",
  "b": "path/to/b.png",
  "tol": 2,                         // optional, default 2 (number; int() semantics)
  "exclude": [[x0, y0, x1, y1]],    // optional, device-px rects, [x0,y0,x1,y1]
  "diff_out": "path/to/mask.png"    // optional; written only when changed > 0
}
```

Response:

```json
{
  "size_mismatch": false,
  "size_a": [1600, 1000],
  "size_b": [1600, 1000],
  "changed": 123,
  "total": 1600000,
  "pct": 0.0076874999999999999,
  "boxes": [[4, 60, 1490, 940]]
}
```

Semantics (Pillow 12.3.0):

- `worst = max(|a_r-b_r|, |a_g-b_g|, |a_b-b_b|)` per pixel;
  `mask = 255 where worst > tol else 0`; `changed` = number of 255 pixels.
- `boxes` = `[mask.getbbox()]` (the smallest `[left, upper, right, lower]` box
  containing every non-zero pixel, right/lower exclusive) if any non-zero
  pixel, else `[]`.
- `total = w*h`; `pct = 100.0 * changed / total`.
- Size mismatch: `changed = -1`, `total = -1`, `pct = 100.0`,
  `boxes = [size_a, size_b]`, `size_mismatch = true` (the union of what
  `viewer_png_diff` returns — `(-1, -1, 100.0, [size_a, size_b])` — and what
  `diff_png_pure` returns for its dict).
- `exclude` rects are painted to 0 on the mask exactly as Pillow's
  `ImageDraw.rectangle([max(0,int(x0)), max(0,int(y0)), min(w-1,int(x1)-1),
  min(h-1,int(y1)-1)], fill=0)`: the **inclusive** pixel rect
  `x0..x1-1, y0..y1-1` clipped to the image, afterwards `changed` is recounted
  and `boxes` is the bbox of what remains.
- **Degenerate rect = error.** Pillow 12.3.0's `ImageDraw.rectangle` raises
  `ValueError: x1 must be greater than or equal to x0` (or `y1 … y0`) when the
  clamped rect is inverted — i.e. a rect wholly outside the image on the left/
  right/top/bottom, or an inverted rect. The Python harness would crash there
  too; evalkit therefore exits nonzero with a message saying so, rather than
  silently painting nothing. (The harness's own `exclude` lists are layout
  overlays inside the image, so this only happens for bad input.)
- `diff_out`: when `changed > 0` (after exclusions), writes the mask as an
  8-bit greyscale `L` PNG, whole image size, 255 where changed, 0 elsewhere —
  the exact pixel content of `mask.save(diff_out)` (the PNG encoder bytes are
  not required to match Pillow's). Not written when `changed == 0`, like
  Python (`if changed > 0 and out_diff`).

### 2. `highlight-count`

Port of the P10-05 highlight pixel section (`scripts/design-eval.py`
~2257–2360): the element mask over S1 and the differing-pixel classification
between S1 and S5.

Request:

```json
{
  "a": "S1-idle-ortho-office.png",
  "b": "S5-hover-office.png",
  "want": [r, g, b],                  // expected_colour_for(hover building_json, pick)
  "edge_ink": [32, 38, 44],           // viewer_rgb(VIEWER_EDGE_INK) = #20262C
  "viewport": [vx0, vy0, vx1, vy1],   // device px ints, vx1/vy1 exclusive
  "excluded": [[x0, y0, x1, y1]],     // overlay_rects_phys(s1) + overlay_rects_phys(s5)
  "excluded_rects": [[...]]           // optional alias used when "excluded" is absent
}
```

The caller computes `want`, `viewport` and `excluded` exactly as the Python
does (`int(round(vp[0]*dpr))`, `floor(rx*dpr)-1 … ceil((rx+w)*dpr)+1`).

Response:

```json
{
  "mask_px": 93297,
  "differing": 1596,
  "inside_colour_mask_plus1": 1574,
  "outside_mask_plus2": 0,
  "inside_share": 98.62155388471177,
  "size_mismatch": false
}
```

Semantics (verbatim port):

- A pixel `(xx, yy)` is excluded iff `not (vx0 <= xx < vx1 and vy0 <= yy < vy1)`
  or `x0 <= xx < x1 and y0 <= yy < y1` for some excluded rect (half-open on
  both axes). (The Python also has an early row skip
  `if excluded_px(0, yy) and (yy < vy0 or yy >= vy1): continue` — equivalent
  to the per-pixel test, which is what is implemented.)
- Mask (over S1 pixels not excluded):
  `c == want` exactly → hit; else if `max_channel|want - c| > 2` and
  `denom = sum((want_k - edge_ink_k)^2) > 0`, compute
  `cov = sum((want_k - c_k) * (want_k - edge_ink_k)) / denom` in f64 and hit
  iff `0.15 <= cov <= 1.04` and for every channel
  `|c_k - (want_k*(1.0 - cov) + edge_ink_k*cov)| <= 4`.
- For every pixel not excluded where `pa != pb` (RGB tuple inequality):
  `differing++`; if any mask pixel within Chebyshev radius 1 (`dy, dx` in
  `-1..1`, bounds-checked) → `inside_colour_mask_plus1++`; else if **no**
  mask pixel within Chebyshev radius 2 → `outside_mask_plus2++`.
- `inside_share = 100.0 * inside / differing` if `differing != 0` else `0.0`.
- If the two PNGs differ in size the Python block is skipped and the highlight
  record keeps its zero defaults; evalkit returns the zeros with
  `size_mismatch: true` so the caller can do the same (`get('outside_mask_plus2', 1) == 0`
  and `get('differing', 0) > 0` then fail the Python predicate as today).

Checked on the real S1/S5 pair: `want = [118, 183, 178]` (palette colour of
`precast-concrete`), `differing = 1596`, `inside_colour_mask_plus1 = 1574`,
`outside_mask_plus2 = 0`, `inside_share = 98.62 %` — the numbers recorded in
the eval-final4 report.

### 3. `palette-counts`

Port of the P10-04 palette interior pixel loop (`scripts/design-eval.py`
~2023–2058).

Request:

```json
{
  "png": "path/to/capture.png",
  "viewport": [vx0, vy0, vx1, vy1],     // device px ints (crop box)
  "exclusions": [[x0, y0, x1, y1]],     // device-px overlay rects (ex, as Python computes them)
  "materials": [["material-id", r, g, b]]
}
```

Response: `{"counts": {"material-id": n, ...}}` in material order.

Semantics:

- `crop = im.crop((vx0, vy0, vx1, vy1))`; pixels outside the image come back
  black `(0, 0, 0)` (Pillow crop padding), and an empty crop (width or height
  0) is valid and yields all-zero counts (Pillow `getcolors()` returns `[]`).
- Each exclusion rect is painted `(255, 0, 255)` on the crop with Pillow's
  `ImageDraw.rectangle([max(0, x0-vx0), max(0, y0-vy0), min(crop_w-1, x1-1-vx0),
  min(crop_h-1, y1-1-vy0)], fill=(255, 0, 255))` — inclusive rectangle, clipped
  to the crop. A rect that is inverted after that clamping raises `ValueError`
  in Pillow; evalkit exits nonzero with that message too.
- Counts are over the whole crop after painting: each pixel adds 1 to every
  material whose `|c_k - want_k| <= 2` on all three channels. The painted
  magenta pixels are counted like any other crop pixel (so a material within
  ±2 of `(255, 0, 255)` counts them — replicate the Python exactly).
- Duplicate material ids: Python's `want_by_mat` dict keeps the **last** rgb
  for the id; `counts` has one entry per id (first-insertion order).

### 4. `grey-indicator`

Port of the P10-10 indicator-pixel loop (`scripts/design-eval.py`
~2925–2955) plus Pillow's `im.convert('L')` greyscale PNG.

Request:

```json
{ "png": "path/to/capture.png", "want": [r, g, b], "tol": 6, "grey_out": "path/to/out.grey.png" }
```

(`tol` optional, default 6; `grey_out` optional.)

Response: `{"count": n, "grey_written": true}`.

Count = number of pixels with `viewer_diff_rgb(c, want) <= tol`, i.e.
`max(|c0-w0|, |c1-w1|, |c2-w2|) <= tol`. When `grey_out` is given, evalkit
writes Pillow 12.3.0's RGB→L conversion:

```
L = (R * 19595 + G * 38470 + B * 7471 + 0x8000) >> 16
```

verified bit-exactly against Pillow on every pixel of the committed viewer
PNGs (1.6 M pixels each) and on 16 777 216 random RGB triples (0 mismatches;
the other candidate formulas `(R*299+G*587+B*114)/1000` and `(R*19595+… )>>16`
without rounding were rejected with 9 704 / 8 388 630 mismatches). The written
PNG is 8-bit greyscale `L` with those sample values; its compressed bytes are
not required to match Pillow's encoder.

### 5. `text-ink`

Port of the `text_ink_problems` pixel counting (`scripts/design-eval.py`
~1645–1670).

Request:

```json
{
  "png": "path/to/capture.png",
  "items": [
    {"id": "top.line1", "x0": 16, "y0": 8, "x1": 160, "y1": 40,
     "bg": [241, 238, 231], "col": [27, 34, 42]}
  ]
}
```

The caller has already computed the box exactly as Python:
`x0 = max(0, floor(rect_px[0]*dpr) - 1)`, `y0 = max(0, floor(rect_px[1]*dpr) - 1)`,
`x1 = min(W, ceil((rect_px[0]+rect_px[2])*dpr) + 1)`, `y1 = min(H, …)`, and
only includes text runs with non-blank text and `rect_px[2], rect_px[3] >= 0.5`.

Response: `{"ink": {"top.line1": n, ...}}` in item order.

For each item, `ink` = count of pixels in `[x0, x1) × [y0, y1)` with
`max|px - bg| > 16` **and** `max|px - col| > 16` (strictly greater; a channel
difference of exactly 16 is not ink). A box with `x1 <= x0` or `y1 <= y0` has
ink 0 (Python skips the crop). Pixels of a box extending outside the image are
black `(0, 0, 0)` like Pillow's crop padding (the harness never passes such a
box).

### 6. `svg-colour-scan`

Port of the EV-C contrast-token scan (`scripts/design-eval.py` ~3645–3653).

Request: `{"files": ["path/to/a.svg", ...]}`

Response:

```json
{
  "fill_colours": ["#1B222A", "#4B5560"],
  "stroke_counts": {"#4B5560": 12, "#857F72": 3}
}
```

For every file (read as UTF-8 — invalid UTF-8 is an error, as Python's
`open(..., encoding='utf-8').read()` raises), every match of
`(?:fill)="(#[0-9A-Fa-f]{6})"` adds the uppercased `#RRGGBB` to
`fill_colours` (a sorted unique list), and every match of
`stroke="(#[0-9A-Fa-f]{6})"` increments `stroke_counts[UPPER]`. Leftmost
non-overlapping search over the whole text, exactly like Python
`re.finditer` on the literal byte sequences: `data-fill="#AABBCC"` and
`fill="#aAbBcC"` match (no word boundary, case-insensitive hex);
`fill-colour="#123456"`, `fill="#1234567"` and `stroke="#12345"` do not.
`stroke_counts` is in first-seen order (serde_json `preserve_order`).

## Python harness integration sketch

For each call the harness writes a small JSON request to a temp file, runs

```
tools/evalkit/target/release/evalkit.exe <subcommand> <request.json> <response.json>
```

and reads the response JSON. Suggested replacements:

| Python code | evalkit call | response keys |
|---|---|---|
| `viewer_png_diff(a, b, 2, exclude)` / `diff_png_pure(a, b, out)` | `png-diff` with `a`, `b`, `exclude`, `diff_out` | `changed`, `total`, `pct`, `boxes` |
| P10-05 highlight block | `highlight-count` with `want`, `viewport`, `excluded` | `mask_px`, `differing`, `inside_colour_mask_plus1`, `outside_mask_plus2`, `inside_share` |
| P10-04 palette loop | `palette-counts` with `viewport`, `exclusions`, `materials` | `counts` |
| P10-10 indicator loop + grey save | `grey-indicator` with `want`, `grey_out` | `count`, `grey_written` |
| `text_ink_problems` counting | `text-ink` with precomputed boxes | `ink` |
| EV-C fill/stroke scan | `svg-colour-scan` with `files` | `fill_colours`, `stroke_counts` |

All predicates and thresholds stay in Python.

## Not ported (deferred)

- `pdf-vector-equality` (`pdf_vector_equality` + `svg_arc_expect`,
  ~486–602): deferred. The Python cost is ~1.6 s and the port needs float
  formatting parity for `round(..., 3)`/`round(..., 4)` — not needed for the
  60 s budget if the other kernels plus W1's parallelism get there; can be
  added later behind the same JSON interface.

## Tests

- `tests/kernels.rs` — unit tests per kernel on hand-built fixtures, expected
  values derived by hand from the Python code (and cross-checked with
  `py_reference.py`).
- `tests/cli.rs` — CLI contract: `--version`, argv form, response file, exit
  codes and stderr on error.
- `tests/py_reference.py` — the Python oracle (functions copied from
  `scripts/design-eval.py` wrapped in the same request/response shape).
- `tests/compare.py` — runs the binary on synthetic fixtures and on real
  artefacts (committed goldens `docs/design-eval/goldens/viewer/*`, committed
  `docs/renders/*.svg`, `docs/schedules/*.svg`, or a harness output dir via
  `--out-dir`), diffing JSON responses and written PNGs against the oracle.

### Comparison results

Results below are recorded on this machine (shared host).

Run on 2026-12-30 (Windows, Python 3.14.5, Pillow 12.3.0, evalkit 0.1.0
release build), all comparisons **equal** (exact JSON value equality; written
`diff_out` / `grey_out` PNGs pixel-identical to Pillow's):

| Run | Cases | Passed | Failed |
|---|---|---|---|
| `python tests/compare.py` (synthetic + committed goldens & docs) | 69 | 69 | 0 |
| `python tests/compare.py --real --out-dir <rf-eval harness output>` | 20 | 20 | 0 |

Breakdown of the 69-case run (49 synthetic + 20 real):

| Kernel | Synthetic | Real (committed goldens) |
|---|---|---|
| `png-diff` | 25 | 6 (`S1`×`S1/S2/S5`, `S1`×`S13-dpr2`, `S4`×`S6`, `S1`×`S5` with overlay excludes) |
| `highlight-count` | 7 | 1 (`S1` vs `S5`, want `[118, 183, 178]`) |
| `palette-counts` | 8 | 4 (`S1`, `S2`, `S4`, `S8`) |
| `grey-indicator` | 4 | 3 (`S4`, `S5`, `S6`, with `grey_out`) |
| `text-ink` | 1 | 4 (`S1`, `S5`, `S14`, `S13-dpr2`) |
| `svg-colour-scan` | 4 | 2 (all committed `docs/renders/*.svg`, `docs/schedules/*.svg`, `examples/**/*.svg`; and first half) |

The real S1/S5 highlight result (both the committed goldens and the fresh
harness output `rf-eval`): `mask_px = 93297`, `differing = 1596`,
`inside_colour_mask_plus1 = 1574`, `outside_mask_plus2 = 0`,
`inside_share = 98.62155388471177` — the numbers recorded in the eval-final4
report (1596 differing, 1574 within mask+1 = 98.6 %, 0 outside mask+2).

`cargo test --offline`: 16 kernel tests (`tests/kernels.rs`) + 4 CLI tests
(`tests/cli.rs`), all pass.

Known limits (stated plainly):

- 16-bit PNGs are rejected (error), not decoded. All harness PNGs are 8-bit.
- `pdf-vector-equality` is not ported (see above).
- The comparison was made against the Python code copied into
  `tests/py_reference.py` from `scripts/design-eval.py` at PR #26 head
  `1147d48`, and against the committed goldens and a harness output directory
  (`rf-eval`) on this machine; it was not yet run inside a live harness run.

## Measured timings (indicative; shared host)

Measured with `python tools/evalkit/tests/bench.py --runs 3 --python` on
2026-12-30, committed goldens (`docs/design-eval/goldens`), shared host —
**indicative only** (wall clock per call: process start, PNG decode, kernel,
JSON I/O; Python column is one run of the reference function on the same
input, in-process, no subprocess):

| Workload | evalkit min / med / max ms | Python reference ms |
|---|---|---|
| `png-diff` S1 vs S5, 1600×1000 | 39.2 / 53.7 / 61.0 | 45.9 |
| `png-diff` hapco sheets a101 vs a201, 2245×1587 | 52.1 / 53.0 / 66.8 | 81.1 |
| `png-diff` S13-dpr2 S1 vs S6, 3200×2000 | 86.1 / 99.8 / 112.6 | 171.4 |
| `highlight-count` S1 vs S5, 1600×1000 | 38.2 / 42.6 / 50.5 | 4400.9 |
| `palette-counts` S1, 1600×1000, 7 materials | 35.5 / 45.4 / 46.4 | 175.2 |
| `palette-counts` S8, 1600×1000, many materials | 69.0 / 79.8 / 85.4 | 187.6 |
| `grey-indicator` S5, 1600×1000, with `grey_out` PNG | 35.6 / 37.4 / 50.9 | 587.0 |
| `text-ink` S1, 1600×1000, all text runs | 17.1 / 22.1 / 22.2 | 16.1 |
| `svg-colour-scan` all committed SVGs | 120.3 / 126.2 / 131.5 | 291.7 |

Notes: the host was shared while these ran (min/med/max spread is mostly
process start-up jitter). `text-ink` is at parity with Python — its Python
cost is tiny (the pixel crops are small): moving it behind a subprocess only
pays off if the harness batches all text runs of a state into one call, as
the interface does. `png-diff` at 1600×1000 is dominated by PNG decode +
process start-up, not the pixel loop.

## North star

Not consulted — every choice in this crate is forced by the task (bit-exact
port of the named Python functions and their Pillow 12.3.0 semantics).
