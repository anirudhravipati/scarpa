# `loop/eval` — `scarpa-eval` (paper-loop eval/E2E harness)

Rust-only eval/E2E harness for the paper-loop v0 slice. It drives the frozen
`scarpa-sense` / `scarpa-loop` CLI contract (`docs/paper-loop/v0-contract.md`,
binary plan format `docs/paper-loop/plan-file-format.md`) end to end on
deterministic scenarios, asserts exact predicates, tolerances, honesty/register
rules, binary plan headers and byte determinism, records timings, and writes
`build/eval-report.json` (`scarpa.eval/1`). No Python, no network, no LLM in
the measurement path. Dependencies: `serde`, `serde_json` only.

**Authored plan files are binary `.scarpa`** (SCMB v1 envelope, plan
`schema_version = 10`, 8 sections, CRC-32C; section 8 is `sheets`, and
schema-8/9 files remain readable and migrate on read to the default
`layout1`/`vp1` full-page 1:1 sheet; writes are always schema 10). Every
scenario passes `.scarpa` paths to `import-sensed`, `accept`, `move`,
`add-line`, `trim`, `report` and `render`. When the harness needs to inspect
a plan it calls `scarpa-loop export-json PLAN.scarpa OUT.json` and parses that
debug view with the strict `scarpa.plan/1` parser (model `entities` plus
schema-10 `sheets` with paper `entities` and `viewports`); exported JSON is
never fed back as a plan input (the negative tests prove it is refused).
`scarpa.sensed/1` stays JSON as the sensor → Blood interchange artifact
(additive optional `bulges_mdeg` and `ellipse`/`spline` kinds).

## Usage

```powershell
. .\scripts\env.ps1              # CARGO_TARGET_DIR etc.
cd loop\eval
cargo test --offline             # harness self-tests (75 tests: 72 lib + 3 CLI, fake data only)
cargo build --release --offline
cd ..\..
# copy target\release\scarpa-eval.exe to build\, or use scripts\eval.ps1
.\scripts\eval.ps1               # build if needed, run all scenarios, exit 0/1
.\scripts\eval.ps1 -Build -Keep  # build product binaries first + keep artifacts
.\build\scarpa-eval.exe --only dxf_vector_loop
.\build\scarpa-eval.exe --only sheets_loop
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
  `k*.plan.json`, `kx*.plan.json`; curves plans `p01..p13.scarpa`,
  `final.json`, `schema8.scarpa`, `schema9.scarpa` (re-encoded schema-10
  bytes); sheets plans
  `blank.scarpa`, `s1..s3.scarpa`, `m1..m6.scarpa`, `p1..p6.scarpa`,
  `scaled.scarpa`, `final.json`, `scaled.json`, `schema9.scarpa`,
  `schema10.scarpa`; SVGs `before.svg`, `after.svg`, `plan.svg` (curves:
  `curves.svg`, `curves.rerun.svg`; sheets: `sheet-layout1.svg`,
  `sheet-default.svg`, `sheet-a4.svg`, `sheet-layout1-scale50.svg`,
  `schema9.svg`); DXF fixture `fixture.dxf`, `dxf.sensed.json`; negative-test
  inputs `malformed.json`, `garbage.scarpa`, `corrupted.scarpa`,
  `err-*.json`; and `transcript.txt` with every command, exit, stdout/stderr.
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
      "failures": [],
      "metrics": {} }
  ],
  "totals": {
    "scenarios": 9, "passed": 9, "failed": 0, "steps": 106,
    "duration_ms": 0, "sanity_ceiling_ms": 30000, "within_sanity_ceiling": true
  }
}
```

**`metrics` map** (per scenario, `BTreeMap<String, Value>` serialised in sorted
key order; empty `{}` for scenarios without metrics). The `perf_budgets`
scenario publishes exactly these keys:

| Key | Value |
| --- | --- |
| `report_100_ms` | median of 3 process-wall samples of `report` on 100 entities |
| `render_500_ms` | median of 3 process-wall samples of `render` on 500 entities |
| `budget_report_ms` | `50` (v0 budget, `team-process.md`) |
| `budget_render_ms` | `100` (v0 budget) |
| `within_report` | bool: `report_100_ms <= budget_report_ms` |
| `within_render` | bool: `render_500_ms <= budget_render_ms` |
| `within` | bool: `within_report && within_render` |
| `entities_100` | `100` (confirmed lines in the 100-line plan) |
| `entities_500` | `500` (confirmed lines in the 500-line plan) |

Key set and ordering are deterministic; the two `*_ms` values are measured
wall times and therefore differ between runs. Over-budget timing never fails
the scenario: it sets the corresponding `within*` false and emits a `WARNING`
note (printed by `scarpa-eval` and recorded in the scenario transcript).

Timing policy: timings are recorded per step and per scenario, never asserted.
A generous per-scenario sanity ceiling (`30000 ms`) is reported in `totals`
(`within_sanity_ceiling`); it does not flip `ok` and cannot cause timing flakes.
The `perf_budgets` budget flags are likewise reported in `metrics`, not gating.
`duration_ms` of a scenario includes its step wall time; failed scenarios stop
at the first failing step and list it in `failures`.

## Scenarios

Constants and tolerances live in `loop/eval/src/scenarios/*.rs` (this crate is
the eval oracle; product code cannot loosen them in the same diff).

### Plan-file determinism/contract checks used across scenarios

- **Binary header** (`read_scarpa_checked`): every produced `.scarpa` file is
  checked for the normative schema-10 SCMB v1 plan header: magic `SCMB`,
  `format_version = 1`, `schema_version = 10`, `flags = 0`, `header_size = 32`,
  `section_count = 8`, and `file_length == actual byte length`. The schema-8
  fixture (curves) and schema-9 fixture (sheets) are checked for header schema
  versions 8/9 before reading; migrators re-encode schema 10.
- **Authored verb re-run**: every plan-producing verb (`import-sensed`,
  `accept`, `move`, `add-line`, `trim`) is run a second time on the same input
  to a separate output path and the two `.scarpa` files must be byte-identical.
- **`export-json` re-run**: every `export-json PLAN.scarpa OUT.json` is run
  twice and the two JSON byte streams must be identical before `OUT.json` is
  parsed with the strict `scarpa.plan/1` parser (`model.rs`, schema 10:
  model `entities` + `sheets[{id,name,paper,entities,viewports}]` with the
  schema-9 flat curve fields/kinds `bulges_mdeg`, full/partial `ellipse`,
  `spline`, and `viewports` `{id,center_um,width_um,height_um,
  model_center_um,scale_denominator,rotation_mdeg,locked}`).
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
  lines, with fallbacks), tightened per gap-audit P1-6: endpoint error
  `≤ 1500 µm` (inclusive), direction angle `< 1.0°` (strict), one-to-one greedy
  matching, recall `≥ 0.90`, precision `≥ 0.90`, max residual `≤ 1000 µm`.
  Measured on this host: max endpoint `362.6 µm` (margin 1137.4 µm), max angle
  `0.000°` (margin 1.0°), recall/precision `1.000/1.000` (margin 0.10), max
  residual `377.7 µm` (margin 622.3 µm). Measured recall, precision, max
  endpoint error, max angle and max residual are printed in the note line.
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

### 2. `synthetic_skew_noise_loop` (needs loop + sense, 10 steps)

`scarpa-sense synthetic sheet.png truth.json --skew -7 --noise 100 --paper
297x210` → `scarpa-sense image sheet.png --paper 297x210 --out sensed.json` →
`import-sensed sensed.json plan.scarpa` (then `export-json plan.scarpa
plan.json`, re-run byte-identical inside `export_plan_json`) → report proposed →
`render plan.scarpa before.svg` (+ byte-identical re-render) → `accept
plan.scarpa --all confirmed.scarpa` (re-run byte-identical `.scarpa`) → report
confirmed → `render confirmed.scarpa after.svg` (+ byte-identical re-render).

Asserts:

- Sensed JSON valid `scarpa.sensed/1` with calibration `known` for declared
  `--paper 297x210`, paper `297000×210000 µm`, residual bound `≤ 1000 µm`,
  confidence in `[0,1]`.
- Ground-truth line comparison uses the same tightened thresholds as the clean
  sheet: endpoint `≤ 1500 µm`, angle `< 1.0°`, recall/precision `≥ 0.90`, max
  residual `≤ 1000 µm`. Measured on this host: max endpoint `569.4 µm` (margin
  930.6 µm), max angle `0.238°` (margin 0.762°), recall/precision `1.000`,
  max residual `333.5 µm` (margin 666.5 µm). Measured stats printed in the note.
- `import-sensed` maps every sensed entity to a proposed plan entity (same
  geometry/layer/metadata); `export-json` deterministic and header valid.
- Proposed report: all proposed (`confirmed=0`), register honesty (`FACTS 0`,
  `DERIVED`, `PROPOSED <n>`, non-empty `not claimed`), DERIVED rule.
- Proposed render: `<svg>`, `PROPOSED`, plan name, register markers, `#7C3AED`
  ghost; byte-identical re-render.
- Accept: `.scarpa` byte-identical re-run, only state changes, all confirmed;
  `export-json` deterministic; report `confirmed=n`, `proposed=0`.
- Confirmed render: content/register checks + byte-identical re-render.

### 3. `dxf_vector_loop` (needs loop + sense, 15 steps)

Writes an ASCII DXF fixture (mm; converted to µm by the sensor) with layers
`0`, `WALLS`, `ARCS`, `COLUMNS`, `TEXT`:

| Entity | Layer | Geometry (mm) | Expected (µm) |
| --- | --- | --- | --- |
| LINE rail | WALLS | (10,10)–(110,10) | length 100000; proper crossing with riser at (60000,10000) |
| LINE riser | WALLS | (60,0)–(60,100) | length 100000 |
| LINE edge | WALLS | (110,10)–(110,40) | length 30000; endpoint touch with rail at (110000,10000) |
| LWPOLYLINE closed | WALLS | (150,20),(210,20),(210,70),(150,70) | perimeter 220000, area 3 000 000 000 |
| ARC | ARCS | center (150,120), r=30, 0°→90° | length ≈ 47123.890 |
| CIRCLE | COLUMNS | center (250,60), r=15 | length `2πr` ≈ 94247.780, area ≈ 706858347.057 |
| TEXT | TEXT | (150,100), h=3.5, 0°, `KITCHEN` | `KITCHEN` |

Asserts:

- Sensed JSON: `source.kind == "dxf"`, exactly 7 entities
  (3/1/1/1/1 by kind), layers preserved, exact geometry values (tolerance
  `1e-6 µm`), residual 0 and confidence 1 for vector input.
- **Skipped-DXF warning**: a fixture with one supported LINE and one
  unsupported INSERT exits 0, leaves the LINE in the sensed JSON, and writes
  the exact deterministic stderr warning `scarpa-sense: skipped 1 unsupported
  entities (INSERT=1)` (byte-identical stderr and sensed JSON on re-run).
- `import-sensed dxf.sensed.json plan.scarpa` (re-run byte-identical) → all
  proposed, header valid, `export-json` deterministic.
- `accept plan.scarpa --all confirmed.scarpa` (re-run byte-identical) → all
  confirmed, only state changes, header valid, `export-json` deterministic.
- Report on `confirmed.scarpa`: exact counts, line/polyline/arc lengths,
  **circle circumference `length_um` required = `2πr`**, polyline/circle areas
  (tolerance `0.01 µm` / `0.05 µm²`), 2 intersections (1 `proper` rail×riser at
  `(60000,10000)`, 1 `endpoint` rail×edge at `(110000,10000)`), no text
  length/area, DERIVED ≥ 8 computed values (3 line lengths + polyline length +
  arc length + circle circumference + polyline area + circle area) and exact
  printed-value rule (DERIVED 10 including 2 intersections).
- `add-line confirmed.scarpa WALLS 10000 50000 110000 50000 added.scarpa`
  (re-run byte-identical): existing entities unchanged, exactly one new
  confirmed `e8` line, `next_id` advances, new length 100000, DERIVED strictly
  increases (`10 → 12`), intersections become 3 (2 proper: rail×riser and
  new×riser at `(60000,50000)`; 1 endpoint), header valid.
- **Full-turn ARC → circle**: a fixture with ARC start == end (45°/45°,
  sweep 360°) senses as exactly one `circle` on ARCS (center 150,120 mm,
  r=30 mm, residual 0, confidence 1, no arc), imports/accepts as a confirmed
  circle, and reports circle circumference `2πr` and area `πr²` with DERIVED
  ≥ 2.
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

### 4. `kernel_invariants` (needs loop only, 10 steps)

All geometry stays inside the A3 paper bounds (the kernel fixture exercises
in-page geometry; the contract allows geometry anywhere in the bounded ±1e15 µm
domain, with an explicit `render --paper` override validating fit). Plans are
`.scarpa`; base lines come from a harness sensed doc.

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

### 5. `calibration_and_sensor_edges` (needs loop + sense, 7 steps)

Generates a clean A4 sheet and an A3 sheet with `scarpa-sense synthetic`, then:

- **Sensor determinism**: two `scarpa-sense image sheet.png --paper 297x210
  --out ...` runs produce byte-identical JSON; parsed `scarpa.sensed/1` has
  calibration `known` and paper `297000×210000 µm`.
- **Honest uncalibrated image**: `scarpa-sense image sheet.png --out ...`
  without `--paper` exits 0 with `paper.calibration == "unclaimed"` and a
  non-empty `paper.note` stating the basis.
- **A3 + `--max-res 1600`**: `image a3.png --paper 420x297 --max-res 1600`
  recovers `6/6` truth lines within the tightened tolerances (endpoint
  `≤ 1500 µm`, angle `< 1.0°`, recall/precision `≥ 0.90`, residual `≤ 1000 µm`,
  calibration `known`, paper `420000×297000 µm`).
- **Corrupt PNG**: `image corrupt.png --out ...` exits 1 with typed stderr
  `scarpa-sense for corrupt.png: <reason>` and leaves no output file.
- **Structured catalog**: `scarpa-loop commands --json` is valid JSON,
  byte-identical on re-run, and contains all 9 expected command names
  (`import-sensed`, `accept`, `move`, `add-line`, `trim`, `report`, `render`,
  `export-json`, `commands`) in a JSON array or an object with a `commands`
  array of objects carrying string `name`.
- **Help**: `scarpa-loop --help`, `scarpa-loop help` and `scarpa-sense --help`
  all exit 0 with non-empty help text naming the binary.

### 6. `perf_budgets` (needs loop only, 5 steps)

Generates deterministic harness `scarpa.sensed/1` fixtures (100 and 500
parallel non-overlapping horizontal lines inside A3), imports and accepts each
via `import-sensed`/`accept` on binary `.scarpa`, validates every entity via
`export-json`, then records the median of 3 process-wall samples (ms) for:

- `report` on the confirmed 100-line plan (each sample parsed and checked for
  100 confirmed lines, DERIVED rule);
- `render` on the confirmed 500-line plan (three outputs checked non-empty,
  SVG root, byte-identical).

Publishes `metrics` (`report_100_ms`, `render_500_ms`, `budget_report_ms=50`,
`budget_render_ms=100`, `within_report`, `within_render`, `within`,
`entities_100=100`, `entities_500=500`). Measured on this host earlier:
`report` on 100 lines ≈ 15 ms (budget 50 ms), `render` on 500 lines ≈ 47–53 ms
(budget 100 ms); actual medians are recorded in each run. Timing never fails
correctness: over-budget emits `WARNING perf over budget: ...` notes and sets
the corresponding `within*`/`within` false.

### 7. `command_envelope_loop` (needs loop only, 20 steps)

Drives `scarpa-loop exec PLAN.scarpa COMMAND.json [--preview | --out OUT.scarpa]`
(`scarpa.command/1`) and the command-slice document commands on binary
`.scarpa` plans. All plans start from a harness-written `scarpa.sensed/1` JSON
imported via `import-sensed`; JSON plans are never inputs. Stdout is parsed as
`scarpa.command.result/1` (`src/command.rs`): schema, `ok`, name/version,
actor, mode, `result`, `change` (command, args echo, actor, mode,
`affected_ids`, `before_sha256`, `after_sha256`) and register honesty
(`FACTS 0`, `ESTIMATES 0`, `PROPOSED <n>`, non-empty `not claimed`). SHA-256
values are checked against actual `.scarpa` file bytes. A minimal SCMB v1
fixture encoder (`src/command.rs`, self-tested header/CRC/string table) builds
a plan with a locked layer because this slice has no command that sets
`locked`.

Steps:

1. `setup.base_plan` — write `base.sensed.json` (one proposed line on layer
   `0`) → `import-sensed base.sensed.json base.scarpa` (byte-identical
   re-run) → `export-json` (deterministic) → `report` (proposed=1).
2. `exec.layer_create` — `layer.create` `walls` (defaults: `#1B222A`,
   0.25 mm, continuous, visible, unlocked) and a custom-styled `annotation`
   layer (`#FF3B30`, 0.5 mm, dashed); plan delta, hashes, actor and register
   checked.
3. `exec.preview_line_create` — `exec with-walls.scarpa line-create.json
   --preview`: exit 0, result `mode=preview`, `ok=true`, predicted
   `result.entity_id=e2`, `affected_ids=["e2"]`, before hash equals input
   sha256, candidate after hash differs and is 64-hex; directory snapshot is
   unchanged (no OUT or temp file) and input `.scarpa` bytes/sha256 are
   unchanged.
4. `exec.commit_matches_preview` — commit the same envelope `--out
   step-line.scarpa`: created id equals predicted `e2`, output sha256 equals
   preview `after_sha256`, before hash equals input; entity is a confirmed
   declared line on `walls` (`sensed_id=""`, residual 0, confidence 1),
   `next_id` advances 2→3 and only the one entity is added; report matches.
5. `exec.human_agent_parity` — same command/args from the same starting plan
   with actor `human:architect` and `agent:agent-42`: both `.scarpa` outputs
   byte-identical, both export-json outputs byte-identical, results identical
   after masking top-level `actor` and `change.actor`, actors recorded.
6. `exec.create_polyline` — `drawing.polyline.create` (agent) 3-point open
   polyline, default `closed=false`, id `e3`.
7. `exec.create_arc` — `drawing.arc.create` (script) center (250000,100000),
   radius 20000, start 0°, sweep 90°, id `e4`.
8. `exec.create_circle` — `drawing.circle.create` (human `surveyor`) center
   (300000,100000), radius 15000, id `e5`.
9. `exec.create_text` — `drawing.text.create` (agent) `KITCHEN` at
   (10000,200000), height 3500, default rotation 0, id `e6`.
10. `verify.report_and_export` — final plan: 6 entities (1 proposed sensed
    `e1` on layer `0`, 5 confirmed declared on `walls`), counts, layer counts,
    line/polyline/arc/circle lengths and circle area within 0.01 / 0.05, text
    has no length, 0 intersections, report/register consistency.
11. `exec.move_all_kinds` — `drawing.move` shifts line, polyline, arc, circle
    and text exactly (`check_shift`); hashes, `affected_ids`, header checks.
12. `exec.accept_idempotent` — `drawing.accept` ids `["e1"]` confirms (state
    only); identical repeat exits 0 and is a byte-identical no-op; `all:true`
    confirms all proposed.
13. `exec.erase_known` — `drawing.erase` removes proposed `e1` and confirmed
    `e2` (other entities, layers and `next_id` untouched); reports consistent.
14. `exec.trim_and_move_intersections` — create intersecting confirmed lines
    via exec (`e2` horizontal, `e3` vertical cutter) → `drawing.trim` keeps the
    pick side: `e2` becomes (10000,120000)–(60000,120000), length 50000, cutter
    unchanged, endpoint intersection at (60000,120000); then
    `drawing.move e2 (0,+10000)` moves the intersection to (60000,130000).
15. `exec.base_sha256` — envelope with input file sha256 commits; wrong
    64-hex hash exits 1 typed `stale base revision`, no output, input
    untouched.
16. `exec.envelope_errors` — 27 negative cases, each exit 1 typed
    `scarpa-loop for <path>: <reason>`, stdout empty, no output file, input
    bytes unchanged: unknown command, wrong version, unknown arg, missing arg,
    wrong schema, bad actor kind/id, bad mode, unknown top-level key, unknown
    erase id, duplicate layer, unknown layer, degenerate line, circle/arc bad
    radius, arc sweep 0 / +full / −full turn, polyline <2 points, closed
    polyline with 2 points, empty/control text, zero text height, accept with
    no selection, accept unknown id, move unknown id, move outside the
    ±1e15 µm bounded domain.
17. `exec.usage_errors` — preview envelope + `--out` without `--preview` exits
    2 with no output/input change; `--preview --out X` on a commit envelope
    exits 2; preview envelope + `--preview` exits 0 as preview with predicted
    `e2`, no files and input unchanged.
18. `catalog.new_commands` — `commands --json` deterministic and includes all 9
    v0 commands + all 10 new commands; each new entry has `version` 1,
    `summary`/`description`, `mutates="document"`, `undoable=false`,
    `requires_confirm` bool, `aliases` strings, and typed arg objects
    `{name,type,required}` matching the slice's arg sets and required flags.
19. `exec.locked_layer_blocked` — harness SCMB fixture with unlocked `0` and
    locked `locked` layers (decoded/validated via `export-json` + `report`);
    `drawing.line.create`, `drawing.move`, and `drawing.erase` (confirmed and
    proposed) on the locked layer each exit 1 typed with a reason naming
    `layer`/`locked`, no output.
20. `determinism.rerun_commit` — two commits of the same envelope from the
    same input to different outputs produce identical stdout JSON and
    byte-identical `.scarpa`; hashes match actual bytes and input is untouched.

### 8. `curves_loop` (needs loop only, 11 steps)

Drives the schema-9 curves slice (now written in schema-10 `.scarpa`, with
the default migrated sheet/viewport) on binary plans: blank plan +
`layer.create`, all entity kinds via `exec` (`drawing.polyline.create` with
`bulges_mdeg`, `drawing.ellipse.create` full + arc, `drawing.spline.create`
open + closed, plus line/arc/circle/text), report measurements/intersections,
SVG curve elements, schema-8 migration, invalid curve args, and catalog
entries.

Steps:

1. `setup.blank_plan` — write an empty `scarpa.sensed/1` document → 
   `import-sensed` (byte-identical re-run, header schema 10) → `export-json`
   (deterministic) + `report`: name `curves-blank`, 0 entities, layer `0`,
   `next_id=1`, `intersections 0`, `DERIVED 0`.
2. `exec.layer_create` — `layer.create` `curves` on the blank plan; layer
   appended (visible/unlocked, defaults), next_id unchanged, header valid.
3. `exec.preview_line_create` — preview `drawing.line.create` (standalone line
   `(20000,250000)–(80000,250000)`): exit 0, mode preview, predicted `e1`,
   `affected_ids=["e1"]`, before hash = input sha256, after hash differs;
   directory snapshot and input bytes unchanged.
4. `exec.commit_matches_preview` — commit the same envelope `--out
   p01-line.scarpa`: created id equals predicted `e1`, output sha256 equals
   preview `after_sha256`, before hash matches input, header valid.
5. `exec.create_curves` — commit `e2..e13` sequentially via `exec`, checking
   each typed result/actor/arg echo/hashes/affected id/register and schema-10
   header: 3 crossing lines (`e2` through full ellipse, `e3` through spline,
   `e4` through bulge arc); open bulge polyline (`e5`, points
   `(30k,60k),(70k,60k),(70k,100k)`, bulges `[90000,0,0]`); closed bulge
   polyline stadium (`e6`, 60k×30k rectangle, bulges `[0,180000,0,180000]`);
   arc (`e7`, r=20k, 0°→90°); circle (`e8`, r=15k); full ellipse (`e9`, a=40k,
   b=20k, defaults rotation 0/start 0/sweep 360000); elliptical arc (`e10`,
   a=25k,b=12k, rotation 30°, 0°→90°); open cubic spline (`e11`, 4 control
   points, default degree 3/closed false); closed cubic spline (`e12`, 4
   control points, degree 3, closed true); text `CURVES` (`e13`).
6. `verify.export_json` — `export-json` final plan (byte-identical re-run):
   counts 13 confirmed (4 lines, 2 polylines, 1 arc, 1 circle, 2 ellipses,
   2 splines, 1 text), `next_id=14`, every entity confirmed/declared on
   `curves`, flat new fields/bulges/defaults exact.
7. `verify.report_measurements` — report counts/layers, lengths `e1=60000`,
   `e2=140000`, `e3=55000`, `e4=30000`, open/closed bulged polyline lengths
   (arc `r·|θ|` + chords; stadium `120000+2π·15000`), arc `20000·π/2`, circle
   `2π·15000`, positive flattened ellipse/elliptical-arc/spline lengths and
   closed spline length; areas: closed stadium shoelace+segments
   `1.8e9+π·15000²`, circle `πr²`, full ellipse `πab`; open polyline/arc/
   elliptical arc/open spline have no area; closed spline area positive;
   intersections exactly 4 `proper`: line×full ellipse at
   `(270000,220000),(350000,220000)`, line×open spline at `(285000,75000)`,
   line×bulge arc at `(50000,51715.729)` (tolerance 150 µm for the declared
   50 µm flatten sagitta); DERIVED equals printed values.
8. `verify.render_svg` — `render p13.scarpa curves.svg`: honesty/register
   markers + plan name; raw SVG has `<path>`, an arc `A` command, an
   ellipse element/path and spline path geometry; re-render to a second file
   is byte-identical.
9. `catalog.curve_commands` — `commands --json` deterministic; includes
   `drawing.ellipse.create` (args layer/center_um/major_radius_um/
   minor_radius_um required, rotation_mdeg/start_mdeg/sweep_mdeg optional,
   alias `EL`), `drawing.spline.create` (layer/control_points_um required,
   degree/closed optional, alias `SPL`), `drawing.polyline.create` with
   optional `bulges_mdeg` and alias `PL`; typed non-empty arg types,
   mutates=document/undoable=false.
10. `migration.schema8_fixture` — copy the committed
    `loop/tests/fixtures/plan-schema8.scarpa` (genuine schema-8 SCMB; falls
    back to a harness-encoded schema-8 line/polyline/text fixture if absent,
    noted in the transcript): header schema 8; `report` + `export-json`
    (deterministic) exit 0, plan JSON matches report; migrated polyline
    bulges empty; `accept --all` (byte-identical re-run) writes schema-10
    `.scarpa` (header schema_version 10, 8 sections), preserves all old
    entities/layers/paper/next_id and the default `layout1`/`vp1` sheet, all
    confirmed, report consistent.
11. `exec.invalid_curve_args` — 9 negative `exec` cases exit 1 typed
    (`scarpa-loop for <path>: <reason>`), stdout empty, no output, input
    untouched: bulge length mismatch, bulge angle `|θ|≥360000`, ellipse zero
    major radius, minor > major, ellipse sweep 0 / 360001, spline degree 3
    with 2 control points, spline degree 0, spline with 1 control point.

### 9. `sheets_loop` (needs loop only, 15 steps)

Drives the schema-10 true-size model space + scaled sheets/viewports slice
on binary `.scarpa` plans: blank import default sheet, `sheet.create`,
`sheet.viewport.delete/create/set`, model entities at true building size via
`exec`, paper-space text/polyline/line entities via `drawing.*.create` with
optional `sheet_id` (preview/commit predicted id), report `sheets`/`sheet`
lines/measurements/space-separated intersections/DERIVED, interactive SVG
sheet composition (`--sheet`, clipPath, transformed geometry, paper text,
viewport frame not plotted, deterministic re-render, scale change), catalog
31 entries, schema-9 fixture migration, same-space trim/extend success and
cross-space trim/extend typed refusal (P1-1 space-frame isolation), and typed
invalid sheet/viewport/render failures.

Steps:

1. `setup.blank_plan` — write an empty `scarpa.sensed/1` (A3 paper) →
   `import-sensed` (byte-identical re-run, schema-10 header, 8 sections) →
   `export-json` + `report`: default sheet `layout1`/`Layout1` A3 with 0
   paper entities and viewport `vp1` full-page 1:1 (center/model_center
   `(210000,148500)`, 420000×297000, scale 1, rotation 0, unlocked); report
   `sheets 1` + `sheet layout1 entities=0 viewports=1 paper=420000 297000`,
   0 entities, `DERIVED 0`.
2. `exec.sheet_create` — `sheet.create` adds sheet `a4`/`A4` 297000×210000
   (0 entities, 0 viewports); report `sheets 2` and per-sheet line;
   layout1/model unchanged; header valid.
3. `exec.viewport_delete_create` — `sheet.viewport.delete` removes default
   `vp1` (0 viewports), then `sheet.viewport.create` recreates `vp1` on
   layout1 at 1:100, center `(210000,150000)`, window 300000×200000,
   model_center `(6000000,4000000)`, rotation 0/unlocked (result returns
   viewport id); report per-sheet viewport counts update.
4. `exec.model_entities` — commit `e1..e6` (no `sheet_id`, model space):
   12 m wall line `(0,0)–(12000000,0)`; closed 10×8 m room rectangle
   (points 1..11 m / 1..9 m); circle center (3 m,6 m) r=1 m; ellipse center
   (9 m,6 m) a=1.5 m b=1 m full; cubic spline 4 control points; 3 m crossing
   line x=6 m y=-1..2 m. All sheets stay paper-empty; next_id advances.
5. `exec.paper_preview_commit` — preview `drawing.text.create` with
   `sheet_id: "layout1"` (text `A3 PLAN 1:100` at paper (60000,260000),
   height 5000): mode preview, predicted `e7`, `affected_ids=["e7"]`, before
   hash = input, no files/input change; commit same envelope: id `e7` matches
   preview, preview hash == output sha256, entity lives in layout1 paper
   entities, model unchanged, `next_id=8`.
6. `exec.paper_entities` — commit `e8..e12` with `sheet_id`: layout1 paper
   vertical line `(200000,105000)–(200000,115000)` (visually crosses the
   rendered model wall at y=110000); a4 paper text `TITLEBLOCK A4` at
   (20000,180000), open titleband polyline `(15000,15000)→(280000,15000)→
   (280000,45000)`, horizontal rule `(30000,120000)–(270000,120000)`,
   vertical tick `(150000,80000)–(150000,160000)` (crosses the rule).
7. `verify.export_json` — final export proves 6 model + 2 layout1 paper +
   4 a4 paper entities, `next_id=13`, exact true-size geometry, flat entity
   fields/metadata, viewport fields, both sheet papers; validator checks
   sheets/viewports/entity ids unique across spaces/paper-entity page fit.
8. `verify.report` — raw and parsed report: `sheets 2`; `sheet layout1
   entities=2 viewports=1 paper=420000 297000`; `sheet a4 entities=4
   viewports=0 paper=297000 210000`; counts total=12 confirmed=12 lines=5
   polylines=2 circles=1 ellipses=1 splines=1 texts=2; layer `0` count 12;
   lengths over all entities (wall 12 m, room perimeter 36 m, circle
   `2π·1e6`, ellipse positive in `[2πb,2πa]`, spline > 3 m, cross line 3 m,
   paper line 10 mm, titleband 295 mm, rule 240 mm, tick 80 mm; texts none);
   areas (room 8e13, circle `π·1e12`, ellipse `π·1.5e12`; open entities
   none); intersections exactly 3 `proper`: model `e1×e6` at
   `(6000000,0)`, model `e2×e6` at `(6000000,1000000)`, a4 paper `e11×e12`
   at `(150000,120000)` — layout1 paper line crossing rendered model wall is
   never counted across spaces; DERIVED = 10 lengths + 3 areas + 3
   intersections = 16.
9. `verify.render_sheet` — `render p6.scarpa sheet-layout1.svg --sheet
   layout1`: honesty/plan-name markers; paper text `A3 PLAN 1:100` present;
   clipPath exists with rect `x=226.770 y=177.637 w=1133.850 h=755.900` px
   matching the viewport window; model wall `e1` endpoints transformed to
   paper (150000,110000)–(270000,110000) and crossing line `e6` to
   (210000,100000)–(210000,130000) (µm→px), inside the viewport clipPath;
   circle `e3` at (180000,170000) r=10000 µm; clipped ellipse `e4`/spline
   `e5`; paper line `e8` on top, not clipped by the model viewport; no
   visible non-defs `<rect>`/frame line on viewport bounds (frame not
   plotted); default render == `--sheet layout1` byte-identically; re-render
   byte-identical; `--sheet a4` renders `TITLEBLOCK A4` + a4 paper entities
   only and no model entities.
10. `verify.viewport_set_scale` — `sheet.viewport.set` `vp1`
    `scale_denominator=50`: other viewport fields/plan entities unchanged;
    report counts/lengths/areas/intersections/DERIVED unchanged; render
    differs and wall `e1` now maps to (90000,70000)–(330000,70000) µm, clip
    rect unchanged, byte-identical re-render.
11. `catalog.sheet_commands` — `commands --json` deterministic, exactly 31
    commands; `sheet.create`/`sheet.viewport.create`/`sheet.viewport.set`/
    `sheet.viewport.delete` present version 1, document/non-undoable, typed
    args with expected required flags and no extra args; all 7
    `drawing.*.create` commands carry optional `sheet_id` typed arg.
12. `migration.schema9_fixture` — committed `loop/tests/fixtures/
    plan-schema9.scarpa` header schema 9; `report` + `export-json` +
    `render` exit 0; export has default layout1/vp1 1:1 and 12 model
    entities (`next_id=13`); report `sheets 1` (0 sheet entities, 1
    viewport), 12 confirmed (2 polylines, 2 ellipses, 2 splines, 6 texts),
    2 intersections, `DERIVED 11`; render deterministic; `accept --all`
    re-encodes schema-10 `.scarpa` (header schema 10/8 sections, byte-
    identical re-run) preserving sheets/entities/layers/paper/next_id and
    report measurements identical before/after.
13. `invalid.sheet_viewport_errors` — 13 typed `exec` failures, each exit 1
    with typed stderr, empty stdout, no output file, input bytes unchanged:
    duplicate sheet, viewport outside paper, duplicate viewport id, scale 0
    / negative, rotation `±360001` (create + set), unknown sheet (viewport
    create + entity create), unknown viewport (set/delete), sheet text/line
    outside page.
14. `verify.trim_extend_space_isolation` — same-space trim still works:
    model vertical e6 trimmed at model wall e1 keeping the pick side
    `(6000000,0)–(6000000,2000000)` (length 2 m) and a4 paper rule e11
    trimmed at a4 paper tick e12 keeping the left side
    `(30000,120000)–(150000,120000)` (length 120 mm); commit results/headers
    valid, non-target model/sheet entities unchanged, reports/DERIVED 16
    consistent (`e1×e6` endpoint, `e2×e6` proper, `e11×e12` endpoint).
    Temporary mixed-coordinate lines (`e13` model vertical x=100000, `e14`
    layout1 paper horizontal y=100000, `e15` model vertical x=120000 y=0..50000,
    `e16` layout1 paper horizontal y=20000 x=0..50000, `e17` model horizontal
    y=100000) first prove same-space model extend still works (`e15` at `e17`
    -> `(120000,0)–(120000,100000)`), then 6 cross-space `exec` cases each
    exit 1 typed with stderr mentioning the space mismatch, stdout empty, no
    output file and input bytes unchanged: trim target model e13 + sheet
    cutter e14, trim target sheet e14 + model cutter e13, trim two sheets
    (e14 layout1 + e12 a4), extend model target e15 + sheet boundary e14,
    extend sheet target e16 + model boundary e13, extend two sheets (e16
    layout1 + e12 a4). Every pair would geometrically succeed if one space's
    coordinates were silently applied in the other.
15. `invalid.render_errors` — `render --sheet nope` exits 1 typed with no
    output; `render --sheet layout1 --paper 100x100` refuses the override
    because sheet entities/viewport do not fit (`geometry outside paper`),
    exit 1 typed, no output; `--paper 420x297` succeeds; refusal leaves no
    partial SVG.

## Cross-cutting checks

- **Report parser invariants** (`src/report.rs`): required lines present
  (including schema-10 `sheets <n>` and `sheet <id> entities=<n> viewports=<n>
  paper=<w> <h>` lines: sheets count matches sheet lines, ids unique, paper
  positive, counts non-negative, per-sheet values match plan JSON),
  `confirmed + proposed == total`, kind counts sum to total, `intersections`
  equals printed intersection records, register `PROPOSED` equals entities
  proposed, intersection kind ∈ `endpoint|proper|overlap`, and for all-confirmed
  plans `DERIVED == #length_um + #area_um2 + #intersections` (every printed
  numeric geometric value counts once; proposed entities contribute nothing).
- **Plan JSON invariants** (`src/model.rs`): strict `scarpa.plan/1` decoding
  of `export-json` debug output (common keys + the entity's kind-specific
  keys; unused flat zero/empty fields are ignored; `bulges_mdeg` defaults
  empty; `ellipse`/`spline` fields required for those kinds), schema-10
  `sheets` with paper `{width_um,height_um}`, sheet paper `entities` (same
  flat entity parser), and `viewports` (`id`, `center_um`, `width_um`,
  `height_um`, `model_center_um`, `scale_denominator`, `rotation_mdeg`,
  `locked` defaults 0/false), curve geometry validation (bulge length/angle,
  positive radii minor≤major, sweep range, spline 2..1024 control
  points/degree 1..3/≤points−1), sheet/viewport validation (at least 1
  sheet; unique token sheet ids; viewport ids unique in sheet; positive
  window; scale 1..=1e9; `|rotation|<=360000`; viewport rect inside sheet
  paper; sheet paper entities inside sheet page), unique `e<n>` ids across
  model + all sheets, shared layer references, `next_id == max suffix + 1`,
  states `confirmed|proposed`. `scarpa.sensed/1` parsing accepts optional
  `bulges_mdeg` and new ellipse/spline kinds with the same validation.
- **SCMB binary header** (`src/scenarios/mod.rs`): magic/version/schema 10/
  flags/header size/section count 8/file length per
  `docs/paper-loop/schema10-modelspace-sheets.md`; schema-8 and schema-9
  fixture migration reads are checked separately (schema 8/9 -> writes 10).

## Self-tests

`cargo test --offline` runs 75 unit tests (72 lib + 3 CLI) with fake data only
(no product binaries needed): line matching/tolerances (3 mm inclusive, angle
`< 3°` strict, reversed lines, recall/precision), truth/sensed/plan JSON
parsing and invariants (`check_shift` for all five old kinds plus
ellipse/spline, `check_accept_only`, `check_add_line`, import mapping),
schema-9 curve parsing and validation tests (`bulges_mdeg` default/optional,
ellipse/spline sense/plan fields, invalid bulge/radius/sweep/degree cases,
curve counts, analytic bulge length/area helpers for quarter arc + stadium,
genuine schema-8 fixture header/CRC/determinism), schema-10 sheets/viewports
parsing and validation tests (paper entities, viewport defaults, duplicate
sheet/viewport/entity ids, viewport outside paper, bad scale/rotation, sheet
entity outside page, no-sheets refusal, sheet entity shift/accept coverage,
viewport transform identity/translation/1:100 scale/±90°/180° rotation and
rect math), report and register parsers (including curve kind counts,
schema-10 `sheets`/`sheet` line parsing, sheet-count/duplicate/mismatch
rejection, per-sheet plan matching, malformed/contradictory inputs and
DERIVED rule), SVG text/register markers plus schema-10 SVG probes
(clipPath rects, entity clip ancestry, transform chain endpoints, visible
viewport-frame detection), DXF fixture structure (base fixture,
skipped-INSERT fixture, full-turn-ARC fixture), tightened synthetic threshold
pinning, `commands --json` catalog parser (array/object wrapper,
malformed/missing/duplicate rejection), perf metrics (median of three,
inclusive budget boundaries, over-budget WARNING flags, required metric keys
and deterministic key order, generated 100/500 plans inside A3), binary
discovery precedence/fallbacks, typed-failure checks (incl. `not a plan
file` reason wording), re-run argument rewriting and single-byte corruption
helper, process runner, eval-report schema/ordering (including deterministic
`metrics` map), CLI parsing. The command-slice helpers add SHA-256 known
vectors, CRC-32C known vector, `scarpa.command.result/1` valid/malformed
parsing, register honesty, human/agent actor masking, strict catalog parsing
(typed args, wrappers, malformed/missing/duplicate/undoable rejection),
envelope builder shape, and the schema-10 SCMB v1 fixture encoder
header/CRC/contiguity/determinism with section 8 sheets; the registry test
pins the nine scenario names including `curves_loop` and `sheets_loop`.

## Place in the tiered test plan

See `docs/research/testing-harness.md` and `docs/paper-loop/team-process.md`:

- **Unit tier** (`cargo test --offline` in `loop/eval`, Blood tests in `loop/`):
  seconds, no binaries needed for the harness self-tests.
- **PR / fast regression gate** (`scripts/eval.ps1` or `build/scarpa-eval.exe`,
  also invoked by `scripts/loop-test.ps1`): all nine scenarios, well under
  the 30 s budget, exit 0 + `build/eval-report.json`. This is the fast
  end-to-end regression gate for sense → import → report → accept → move →
  render on binary `.scarpa` plans, plus skew/noise, calibration/sensor edges,
  reported performance budgets, the `scarpa.command/1` envelope + drawing
  command slice, the schema-9 curves slice (bulge/ellipse/spline creation,
  measurement, intersections, render, schema-8 migration and catalog), and
  the schema-10 model-space/sheets slice (true-size model + A4/A3 paper
  entities, 1:100/1:50 viewports, clipPath/transform render, per-sheet report
  lines and space-separated intersections, sheet commands catalog and
  schema-9 migration).

Migrated schema-8/9 plans (old paper-space shapes) carry the default
`layout1`/`vp1` full-page 1:1 sheet; existing scenarios stay green with
identical report counts/lengths/areas/intersections. Their SVG content
assertions are unchanged; the schema-10 renderer may add the viewport
clipPath wrapper, which is allowed by the contract (byte re-pins are not
needed because scenarios assert content + byte-identical re-render, and the
schema-9 fixture smoke asserts report equality before/after accept).
- **Full / nightly tier**: add property sweeps, sensor skew/noise grids,
  flake repeat and benchmarks outside the PR gate; this harness records
  timings so regressions are visible without gating on noisy wall clocks.

Frozen-oracle note: thresholds, expected geometry and register rules in this
crate are the eval oracle. Adding checks/scenarios is welcome; changing or
loosening an existing threshold/expectation must be a separate reviewed change
(see `AGENTS.md` and `docs/testing/oracle-guard.md`).
