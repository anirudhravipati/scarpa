# `loop/eval` — `scarpa-eval` (paper-loop eval/E2E harness)

Rust-only eval/E2E harness for the paper-loop v0 slice. It drives the frozen
`scarpa-sense` / `scarpa-loop` CLI contract (`docs/paper-loop/v0-contract.md`,
binary plan format `docs/paper-loop/plan-file-format.md`) end to end on
deterministic scenarios, asserts exact predicates, tolerances, honesty/register
rules, binary plan headers and byte determinism, records timings, and writes
`build/eval-report.json` (`scarpa.eval/1`). No Python, no network, no LLM in
the measurement path. Dependencies: `serde`, `serde_json` only.

**Authored plan files are binary `.scarpa`** (SCMB v1 envelope, plan
`schema_version = 8`, 7 sections, CRC-32C). Every scenario passes `.scarpa`
paths to `import-sensed`, `accept`, `move`, `add-line`, `trim`, `report` and
`render`. When the harness needs to inspect a plan it calls
`scarpa-loop export-json PLAN.scarpa OUT.json` and parses that debug view with
the strict `scarpa.plan/1` parser; exported JSON is never fed back as a plan
input (the negative tests prove it is refused). `scarpa.sensed/1` stays JSON as
the sensor → Blood interchange artifact.

## Usage

```powershell
. .\scripts\env.ps1              # CARGO_TARGET_DIR etc.
cd loop\eval
cargo test                       # harness self-tests (40 tests, fake data only)
cargo build --release
cd ..\..
# copy target\release\scarpa-eval.exe to build\, or use scripts\eval.ps1
.\scripts\eval.ps1               # build if needed, run all scenarios, exit 0/1
.\scripts\eval.ps1 -Build -Keep  # build product binaries first + keep artifacts
.\build\scarpa-eval.exe --only dxf_vector_loop
```

CLI (`scarpa-eval`):

| Flag | Meaning |
| --- | --- |
| `--build` | Build `scarpa-sense` (`cargo build --release` in `loop/sense`, copies exe to `build/scarpa-sense.exe`) and `scarpa-loop` (`blood --db $BLOOD_DB build -o build/scarpa-loop.exe` in `loop/`). Uses `BLOOD_DB` when set. Missing source dirs are skipped with a message. |
| `--keep` | Keep scenario artifacts under `build/eval/<scenario>/`. Without `--keep`, artifacts of **passing** scenarios are removed at the end; **failing** scenarios always keep their artifacts for debugging. |
| `--only <names>` | Run only selected scenarios (comma-separated or repeated). |
| `--help` | Print usage. |

Binary discovery (in order):

- `scarpa-loop`: env `SCARPA_LOOP_EXE`, else `<repo>/build/scarpa-loop.exe`.
- `scarpa-sense`: env `SCARPA_SENSE_EXE`, else `<repo>/build/scarpa-sense.exe`,
  else `E:\Projects\.scarpa-cache\cargo-target\release\scarpa-sense.exe`,
  else `$CARGO_TARGET_DIR/release/scarpa-sense.exe`, else
  `loop/sense/target/release/scarpa-sense.exe`.

An env override that points to a missing file is a typed error (no silent
fallback). Missing binaries fail the scenarios that need them with a clear
`missing binary <name>: ... (run scarpa-eval --build)` message, write the
report, and exit 1. `kernel_invariants` needs only `scarpa-loop`, so it still
runs when only the sensor is absent.

Exit codes: `0` all scenarios pass, `1` scenario or build failure (including
missing binaries), `2` usage error.

## Output

- `build/eval/<scenario>/` — artifacts: `sheet.png`, `truth.json`,
  `sensed.json`, binary plans `plan.scarpa`, `confirmed.scarpa`,
  `moved.scarpa`, `added.scarpa`, `trimmed.scarpa`, `k*.plan.scarpa`,
  `kx*.plan.scarpa`; their `export-json` debug views `plan.json`,
  `confirmed.json`, `moved.json`, `added.json`, `trimmed.json`,
  `k*.plan.json`, `kx*.plan.json`; SVGs `before.svg`, `after.svg`,
  `plan.svg`; DXF fixture `fixture.dxf`, `dxf.sensed.json`; negative-test
  inputs `malformed.json`, `garbage.scarpa`, `corrupted.scarpa`; and
  `transcript.txt` with every command, exit, stdout/stderr.
  Kept per `--keep` / failure rules above.
- `build/eval-report.json` — deterministic schema and ordering (fixed field
  order, registration order for scenarios, execution order for steps, no
  timestamps/hostnames/random ids). `duration_ms` values are measured wall
  time, so two runs differ only in those numbers:

```json
{
  "schema": "scarpa.eval/1",
  "ok": true,
  "scenarios": [
    { "name": "…", "ok": true, "duration_ms": 0,
      "steps": [{ "name": "…", "duration_ms": 0, "ok": true }],
      "failures": [] }
  ],
  "totals": {
    "scenarios": 3, "passed": 3, "failed": 0, "steps": 35,
    "duration_ms": 0, "sanity_ceiling_ms": 30000, "within_sanity_ceiling": true
  }
}
```

Timing policy: timings are recorded per step and per scenario, never asserted.
A generous per-scenario sanity ceiling (`30000 ms`) is reported in `totals`
(`within_sanity_ceiling`); it does not flip `ok` and cannot cause timing flakes.
`duration_ms` of a scenario includes its step wall time; failed scenarios stop
at the first failing step and list it in `failures`.

## Scenarios

Constants and tolerances live in `loop/eval/src/scenarios/*.rs` (this crate is
the eval oracle; product code cannot loosen them in the same diff).

### Plan-file determinism/contract checks used across scenarios

- **Binary header** (`read_scarpa_checked`): every produced `.scarpa` file is
  checked for the normative SCMB v1 plan header: magic `SCMB`,
  `format_version = 1`, `schema_version = 8`, `flags = 0`, `header_size = 32`,
  `section_count = 7`, and `file_length == actual byte length`.
- **Authored verb re-run**: every plan-producing verb (`import-sensed`,
  `accept`, `move`, `add-line`, `trim`) is run a second time on the same input
  to a separate output path and the two `.scarpa` files must be byte-identical.
- **`export-json` re-run**: every `export-json PLAN.scarpa OUT.json` is run
  twice and the two JSON byte streams must be identical before `OUT.json` is
  parsed with the strict `scarpa.plan/1` parser (`model.rs` unchanged).
- **Typed failure** (`check_typed_failure`): exit code 1, output file absent,
  stderr matches `scarpa-loop for <path>: <non-empty reason>`. JSON/garbage
  plan inputs additionally must mention `not a plan file` in the reason.

### 1. `synthetic_image_loop` (needs loop + sense, 13 steps)

`scarpa-sense synthetic sheet.png truth.json` → `scarpa-sense image sheet.png
--paper 297x210 --out sensed.json` → `import-sensed sensed.json plan.scarpa`
(then `export-json plan.scarpa plan.json`) → `report plan.scarpa` → re-import
determinism → `render plan.scarpa before.svg` → accept → `move confirmed.scarpa
e1 5000 -3000 moved.scarpa` → report → `render moved.scarpa after.svg`.

Asserts:

- Sensed JSON is valid `scarpa.sensed/1`: calibration `known` for declared
  `--paper 297x210`, paper `297000×210000 µm`, every entity `confidence` in
  `[0,1]`, residual finite ≥ 0 and ≤ `1000 µm` (clean-sheet bound), no semantic
  labels (kinds restricted to `line|polyline|arc|circle|text`).
- Ground-truth line comparison (truth JSON parsed as sensed-like `entities`
  lines, with fallbacks): endpoint tolerance `3000 µm` (3 mm, inclusive),
  direction angle `< 3°` (strict), one-to-one greedy matching, recall
  `≥ 0.70`, precision `≥ 0.70` on the clean sheet. Measured recall, precision,
  max endpoint error, max angle and max residual are printed in the note line.
- `import-sensed sensed.json plan.scarpa`: `.scarpa` header valid; `export-json`
  (run twice, byte-identical) parsed strictly; every sensed entity becomes a
  `proposed` plan entity with `provenance: "sensed"`, same kind/geometry/layer/
  `sensed_id`/residual/confidence, layer present in `plan.layers`, IDs
  `e1..eN`, `next_id = N+1`.
- `report plan.scarpa`: counts match exported plan (all proposed,
  `confirmed=0`), register line contains `FACTS 0`, `DERIVED`, `PROPOSED <n>`,
  `not claimed` non-empty, `PROPOSED <p>` equals entities proposed;
  `intersections <n>` equals printed intersection lines; `DERIVED` rule (below).
- Re-running `import-sensed` to `plan.rerun.scarpa` gives byte-identical
  `.scarpa`; `export-json plan.rerun.scarpa` is byte-identical to `plan.json`.
- `render plan.scarpa before.svg`: contains `<svg>`, plain text carries
  `PROPOSED`, plan name, `FACTS 0`, `DERIVED`, `ESTIMATES 0`, `not claimed`;
  raw SVG contains `#7C3AED` (case-insensitive) for the proposed ghost;
  re-render is byte-identical.
- `accept plan.scarpa --all confirmed.scarpa`: re-run byte-identical `.scarpa`;
  all entities `confirmed`, only `state` changes (ids, geometry, metadata,
  layers, paper, `next_id` unchanged); `confirmed.scarpa` header valid;
  `export-json` deterministic; report `confirmed=n`, `proposed=0`, register
  `PROPOSED 0`.
- `move confirmed.scarpa e1 5000 -3000 moved.scarpa`: re-run byte-identical
  `.scarpa`; e1 shifted exactly by `(+5000, -3000) µm` for its kind (line
  endpoints, polyline points, arc/circle center, text position); all other
  entities and plan header unchanged; states stay `confirmed`; report counts
  consistent.
- `render moved.scarpa after.svg`: content checks + byte-identical re-render.

### 2. `dxf_vector_loop` (needs loop + sense, 12 steps)

Writes an ASCII DXF fixture (mm; converted to µm by the sensor) with layers
`0`, `WALLS`, `ARCS`, `COLUMNS`, `TEXT`:

| Entity | Layer | Geometry (mm) | Expected (µm) |
| --- | --- | --- | --- |
| LINE rail | WALLS | (10,10)–(110,10) | length 100000; proper crossing with riser at (60000,10000) |
| LINE riser | WALLS | (60,0)–(60,100) | length 100000 |
| LINE edge | WALLS | (110,10)–(110,40) | length 30000; endpoint touch with rail at (110000,10000) |
| LWPOLYLINE closed | WALLS | (150,20),(210,20),(210,70),(150,70) | perimeter 220000, area 3 000 000 000 |
| ARC | ARCS | center (150,120), r=30, 0°→90° | length ≈ 47123.890 |
| CIRCLE | COLUMNS | center (250,60), r=15 | area ≈ 706858347.057 (circumference checked if printed) |
| TEXT | TEXT | (150,100), h=3.5, 0°, `KITCHEN` | `KITCHEN` |

Asserts:

- Sensed JSON: `source.kind == "dxf"`, exactly 7 entities
  (3/1/1/1/1 by kind), layers preserved, exact geometry values (tolerance
  `1e-6 µm`), residual 0 and confidence 1 for vector input.
- `import-sensed dxf.sensed.json plan.scarpa` (re-run byte-identical) → all
  proposed, header valid, `export-json` deterministic.
- `accept plan.scarpa --all confirmed.scarpa` (re-run byte-identical) → all
  confirmed, only state changes, header valid, `export-json` deterministic.
- Report on `confirmed.scarpa`: exact counts, line/polyline/arc lengths and
  polyline/circle areas (tolerance `0.01 µm` / `0.05 µm²`), 2 intersections
  (1 `proper` rail×riser at `(60000,10000)`, 1 `endpoint` rail×edge at
  `(110000,10000)`), no text length/area, DERIVED ≥ 7 and exact rule.
- `add-line confirmed.scarpa WALLS 10000 50000 110000 50000 added.scarpa`
  (re-run byte-identical): existing entities unchanged, exactly one new
  confirmed `e8` line, `next_id` advances, new length 100000, DERIVED strictly
  increases (`9 → 11`), intersections become 3 (2 proper: rail×riser and
  new×riser at `(60000,50000)`; 1 endpoint), header valid.
- `trim` (v0.1 optional): if supported, `trim added.scarpa rail riser 10000
  10000 trimmed.scarpa` (re-run byte-identical) trims rail at riser keeping the
  `(10000,10000)` side → rail `(10000,10000)–(60000,10000)`, length 50000,
  others unchanged, intersections 2 (rail×riser endpoint at `(60000,10000)`,
  new×riser proper at `(60000,50000)`), header valid. If the verb is absent
  (exit 2 or an unknown/unsupported/unimplemented diagnostic, no output file),
  the step records a skip note and passes.
- `render added.scarpa plan.svg`: honesty markers + plan name; re-render
  byte-identical.
- Bad input rejection:
  - malformed sensed JSON (`import-sensed malformed.json ...`) and missing
    sensed input exit 1 with typed stderr and no output `.scarpa`;
  - unknown entity id on `move confirmed.scarpa e999 ...` exits 1 typed, no
    output; missing arguments exit 2;
  - **JSON plan paths refused**: `report confirmed.json`, `render
    confirmed.json bad-json-render.svg`, and `accept confirmed.json --all
    bad-json-accept.scarpa` (where `confirmed.json` is a valid `scarpa.plan/1`
    debug export) each exit 1 with typed stderr mentioning `not a plan file`
    and produce no output file;
  - **garbage file refused**: `garbage.scarpa` (non-SCMB text/bytes) is
    refused typed by `report` and `accept` with no output file;
  - **corrupted `.scarpa` refused**: one byte in the middle of a copy of
    `confirmed.scarpa` is flipped (`corrupted.scarpa`); `accept` and `report`
    exit 1 typed with no output file.

### 3. `kernel_invariants` (needs loop only, 10 steps)

All geometry stays inside the A3 paper bounds (out-of-paper lines are refused
by the CLI). Plans are `.scarpa`; base lines come from a harness sensed doc.

- Base line (20000,100000)–(120000,100000) imported (`k0.plan.scarpa`) and
  accepted (`k1.plan.scarpa`) with byte-identical re-runs and deterministic
  `export-json`; report shows 1 length, 0 intersections.
- `add-line k1.plan.scarpa ... k2.plan.scarpa` crossing:
  (70000,50000)–(70000,150000) → 1 `proper` at (70000,100000), 2 confirmed
  lines; each `add-line` is re-run for byte-identical `.scarpa` and exported
  for parsing.
- `add-line` endpoint touch: (120000,100000)–(120000,150000) → adds 1
  `endpoint` at (120000,100000); kinds proper=1 endpoint=1.
- `add-line` parallel disjoint: (20000,120000)–(40000,120000) → no new
  intersection; the new id appears in none.
- `add-line` collinear overlap: (20000,100000)–(60000,100000) → adds 1
  `overlap` with base; kinds proper=1 endpoint=1 overlap=1, total 3.
- X pattern in a fresh plan (`kx0`/`kx1` `.scarpa`): diagonals
  (50000,50000)–(150000,150000) and (50000,150000)–(150000,50000) → exactly 1
  `proper` at (100000,100000), diagonal lengths ≈ 141421.356.
- `move k5.plan.scarpa` crossing line by `(-60000, 0)` (re-run byte-identical):
  x=10000, exact shift, other entities/states untouched, proper intersection
  removed: intersections `3 → 2` (only endpoint + overlap), no intersection
  involves the moved line, length preserved.
- `move k6.plan.scarpa` it again by `(+90000, 0)` (re-run byte-identical):
  x=100000, proper intersection created at (100000,100000): intersections
  `2 → 3` (proper=1 endpoint=1 overlap=1).
- Register line on `k7.plan.scarpa`: starts with `register `, contains
  `FACTS 0`, `DERIVED <n>`, `ESTIMATES 0`, `PROPOSED 0`, `not claimed:
  <non-empty>`; report has `plan`, `paper`, `entities`, `layer`, `register`
  lines; DERIVED equals printed numeric values.
- Unknown id `move k7.plan.scarpa e999 ...` exits 1, typed stderr, no output.

## Cross-cutting checks

- **Report parser invariants** (`src/report.rs`): required lines present,
  `confirmed + proposed == total`, kind counts sum to total, `intersections`
  equals printed intersection records, register `PROPOSED` equals entities
  proposed, intersection kind ∈ `endpoint|proper|overlap`, and for all-confirmed
  plans `DERIVED == #length_um + #area_um2 + #intersections` (every printed
  numeric geometric value counts once; proposed entities contribute nothing).
- **Plan JSON invariants** (`src/model.rs`, unchanged): strict `scarpa.plan/1`
  decoding of `export-json` debug output (common keys + the entity's
  kind-specific keys; unused flat zero/empty fields are ignored), unique `e<n>`
  ids, layer references, `next_id == max suffix + 1`, states
  `confirmed|proposed`.
- **SCMB binary header** (`src/scenarios/mod.rs`): magic/version/schema 8/
  flags/header size/section count/file length per
  `docs/paper-loop/plan-file-format.md`.

## Self-tests

`cargo test` runs 40 unit tests with fake data only (no product binaries
needed): line matching/tolerances (3 mm inclusive, angle `< 3°` strict,
reversed lines, recall/precision), truth/sensed/plan JSON parsing and
invariants (`check_shift` for all five kinds, `check_accept_only`,
`check_add_line`, import mapping), report and register parsers (including
malformed/contradictory inputs and DERIVED rule), SVG text/register markers,
DXF fixture structure, binary discovery precedence/fallbacks, typed-failure
checks (incl. `not a plan file` reason wording), re-run argument rewriting
and single-byte corruption helper, process runner, eval-report schema/ordering,
CLI parsing.

## Place in the tiered test plan

See `docs/research/testing-harness.md` and `docs/paper-loop/team-process.md`:

- **Unit tier** (`cargo test` in `loop/eval`, Blood tests in `loop/`): seconds,
  no binaries needed for the harness self-tests.
- **PR / fast regression gate** (`scripts/eval.ps1` or `build/scarpa-eval.exe`,
  also invoked by `scripts/loop-test.ps1`): all three scenarios, well under
  the 30 s budget, exit 0 + `build/eval-report.json`. This is the fast
  end-to-end regression gate for sense → import → report → accept → move →
  render on binary `.scarpa` plans.
- **Full / nightly tier**: add property sweeps, sensor skew/noise grids,
  flake repeat and benchmarks outside the PR gate; this harness records
  timings so regressions are visible without gating on noisy wall clocks.

Frozen-oracle note: thresholds, expected geometry and register rules in this
crate are the eval oracle. Adding checks/scenarios is welcome; changing or
loosening an existing threshold/expectation must be a separate reviewed change
(see `AGENTS.md` and `docs/testing/oracle-guard.md`).
