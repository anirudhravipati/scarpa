# Testing harness for the paper loop: fast, rigorous evaluation in Blood + Rust

Research note for `loop/eval` (`scarpa-eval`). Covers what to replace from the old design-eval
harness, which test types earn their place for a CAD translator, and a scenario/assertion/report
design that runs in seconds and gates in CI.

## 1. What the old harness teaches

Measured in this worktree:

| Property | Old design-eval | Why it hurts |
| --- | --- | --- |
| Size | `scripts/design-eval.py` 493 KB, one file, ~60 checks | Changes risk the oracle; review is diff archaeology |
| Runtime | 103.9 s best (58/58 gate run), ~110 s typical, ~510 s baseline | Too slow for the inner loop |
| Oracles | 145 artifacts regenerated and byte-compared; 84 goldens (49 PNG, 34 JSON, 1 MD) | Every visual change re-pins dozens of binaries |
| Coupling | Headless Edge for text boxes/DPR-2 captures, WARP GPU, thread pools, watchdogs, Python/native fallbacks | Non-hermetic: installed browser, GPU state, host load |
| Guard | `scripts/oracle-guard.py` (150 KB) parses Python diffs and hunks to allow additions | The rule is simple; enforcing it in Python AST is not |
| Timing | 58/58 PASS yet 44 s over target; comparator masks declared timing keys | Timing sits inside correctness code |

Keep in spirit: **determinism as an assertion** (same input → byte-identical SVG/JSON, EV-H);
the **oracle-guard principle** (product code cannot loosen the oracle in the same diff; workers may
add checks); **honesty checks** (`PROPOSED` never issued, register counts, `not claimed`, calibration
unclaimed when not established); **property tests** (the repo already pins `hemostat 0.1.0` in
`package.lock` and has seeded Blood property tests in `tests/property_tests.blood`); and the
report-comparator idea (mask only named timing keys, never check fields).

Drop: Python orchestration, browser-in-the-loop, byte-pinned PNG goldens as the default oracle,
timing inside correctness checks, and diff-shape heuristics in the guard.

## 2. Architecture of `scarpa-eval`

One Rust binary (lib + bin): scenario engine, not a pile of bespoke checks.

```
scenario.json ─▶ runner (std only, no network)
   ├─ run "<exe> <args>" (scarpa-sense | scarpa-loop | in-process)
   ├─ virtual_clock advance/expect
   ├─ assert exact | tolerance | invariant | bytes | report
   └─ artifact → out/<scenario>/ + sha256
             ─▶ report.json (scarpa.eval/1) + exit 0/1/2
```

**Scenario schema** — one array, stable order:

```json
{
  "schema": "scarpa.eval/1", "id": "loop/move-line", "tier": "pr",
  "seed": 42, "timeout_ms": 5000, "fixture": "fixtures/plan-2rooms.json",
  "steps": [
    {"run": "scarpa-loop move plan.json e1 1000 -500 moved.json"},
    {"assert": "process.exit", "value": 0},
    {"assert": "json.eq", "path": "$.entities[0].a_um", "value": [1000, -500]},
    {"assert": "json.invariant", "name": "states.unchanged", "ref": "before.json"},
    {"run": "scarpa-loop render moved.json a.svg"},
    {"run": "scarpa-loop render moved.json b.svg"},
    {"assert": "bytes.equal", "a": "a.svg", "b": "b.svg"},
    {"assert": "svg.text.contains", "file": "a.svg", "value": "DERIVED"}
  ]
}
```

| Assertion kind | Example | Rule |
| --- | --- | --- |
| Exact | `json.eq`, `count.eq`, `bytes.equal` | integers, enums, hashes, bytes |
| Tolerance | `point.close(tol_um=1)` | absolute µm, never relative; tolerance is data and printed |
| Invariant | `states.unchanged`, `proposed.not_in_digest` | computed by Blood report/JSON, not reimplemented |
| Register | `register.line.eq`, `not_claimed.contains` | string-exact against the documented rule |
| Bytes | `sha256.eq` | opt-in, small reviewable SVG/JSON only |
| Timing | `wall_ms <= budget_ms` | perf tier only; excluded from correctness verdict |

Also allow `png.pixel_probe(x,y,rgba)`, `png.region_diff(ref, mask, max_px)`, `png.ssim >= 0.995`,
`file.exists`/`file.absent` (the CLI promises no output file on typed failure).

**Report** (`scarpa.eval/1`): `{schema, run:{commit, host, started_utc}, scenarios:[{id, tier,
result, duration_ms, assertions:[{id, kind, expected, observed, tolerance, result}],
artifacts:[{path, sha256, bytes}]}], summary:{pass, fail, duration_ms}}`. Exit codes per the v0
contract: 0 pass, 1 assertion failure, 2 harness/usage error. Flags: `--report`, `--only <id>`,
`--tier`, `--jobs N`, `--list`, `--repeat N`.

**Parallelism and timing.** Bounded `std::thread` pool (`--jobs`, default logical CPUs), each
scenario in `build/eval-tmp/<run>/<scenario>/`, results collected by index so report order is
stable. Correctness scenarios are pure functions of input and parallel-safe. Timing lives outside
`assertions` as `duration_ms`; timing scenarios run serialised on a quiet host with *budgets*
(`sense image 420x297 ≤ 3000 ms`, `render ≤ 50 ms`) and tolerance vs a recorded baseline, never a
zero-variance pin. A slow runner shows up without flipping PASS to FAIL unless the scenario asks.

**Virtual time.** Anything with clocks, animation, debounce or retry takes time from an injected
`Clock`; tests advance a `VirtualClock` and assert event order. `scarpa-loop` has no clock today
(v0: "no clock, randomness or locale") — protect that, and give any future viewer an injected
clock. No `thread::sleep` in correctness tests; it is a classic flake source
([Parry et al. 2021](https://dl.acm.org/doi/10.1145/3476105)).

## 3. Test types, tools, what each catches

| Type | Tool | Use for | Cost |
| --- | --- | --- | --- |
| Unit | `cargo test`, Blood tests | predicates, JSON, SVG primitives | < 5 s |
| Property | `proptest`, `quickcheck`, Blood seeded (`hemostat`) | orient sign, intersection symmetry, move/undo laws, parse↔write | s–min |
| Metamorphic | seeded | translate-then-intersect, rotate/scale, undo∘move=id, re-sense of plot | fast |
| Differential | test-only reference | exact i128 limbs vs big-int, two homography solvers | fast |
| Fuzzing | `cargo-fuzz` + `arbitrary`, `afl.rs` | DXF/JSON/raster parsers: no panic, typed failure, no output | min–h, nightly |
| Mutation | `cargo-mutants` | do assertions catch a flipped predicate? | nightly |
| Snapshot | `insta` | report lines, error messages (text only) | fast |
| Contract/golden JSON | semantic comparator | `sensed/1`, `plan/1`, report output | fast |
| Deterministic bytes | SHA-256, regenerate-and-compare | byte identity of small SVG/JSON | fast |
| Visual | SSIM / masked diff / probes | synthetic sheet→sensor, plot raster | medium |
| Real-window E2E | winit app in test mode + event injection | camera, picking, PROPOSED ghost legibility | slow, non-hermetic |
| Performance | `criterion`, `divan` | sensor throughput, render, kernels | tiered |
| Flake detection | `--repeat 20` | nondeterminism, RNG, map order, locale | scheduled |
| Trace replay | argv+seed+input hashes file; `rr` for deep debug | reproduce a CI/agent failure | on demand |

- **Properties are the geometry kernel's real oracle.** `orient(a,b,c) = -orient(c,b,a)`;
  intersection points lie on both segments within 1 µm; `area(rotate(poly,90°)) = area(poly)`;
  moving a line changes only its endpoints. On failure, proptest shrinks to a minimal input; write
  that seed into a regression scenario. Keep Blood's seed sets explicit and exportable as JSON.
- **Metamorphic relations fit translation** where no reference answer exists:
  `intersect(translate(A,d), translate(B,d)) = translate(intersect(A,B),d)`;
  `length(move(L,d)) = length(L)`; `accept(accept(P)) = accept(P)`; `undo(move(P)) = P`.
- **Differential** tests keep a slow naive reference (big-int or f64) in test code only and compare
  classification on near-degenerate inputs. Disagreement means an implementation bug.
- **Fuzzing targets parsers first**: `scarpa-sense dxf/image`, plan and sensed JSON. Invariants: no
  panic, exit 1/2 with the typed message, no output file on failure, and valid output re-parses.
  Nightly `cargo fuzz` with a fixed `-runs` budget; commit a small corpus.
- **Snapshots vs semantics.** Snapshot only text you mean to freeze (report lines, errors). For
  documents, parse JSON and assert fields/relations, so whitespace or key-order changes are not
  false regressions. Keep one byte-identity check per artifact family (SVG, sensed, plan).
- **Visual checks.** v0 promises deterministic SVG; PNG goldens arrive with the viewer. Use masks
  (antialias fringe, cursor, selection chrome), small per-pixel tolerance, SSIM
  ([Wang et al. 2004](https://ieeexplore.ieee.org/document/1284395)) ≥ threshold plus targeted
  coordinate probes. SSIM is an indicator, not proof. Zero browser goldens for correctness.
- **Real-window E2E**: one smoke scenario per session. Launch winit, inject
  `WindowEvent::KeyboardInput`/`CursorMoved`/`MouseInput` from a scripted trace, advance frames,
  screenshot and probe pixels. Since winit's `send_event` is deprecated, put a `test` feature in
  the app that feeds events from a channel and renders a fixed frame count. Nightly only.
- **Benchmarks.** `criterion` (statistics, baselines) for kernels, `divan` where low overhead
  matters. Gate budgets, not micro-regressions; record numbers in the report for trends.
- **Flaky detection.** `--repeat 20`: any difference in assertion rows, output hashes or exit
  codes is a determinism bug. Catches unseeded RNG, HashMap iteration order, locale formatting.
- **Agent evals** (no LLM judge): every proposed command validates against the Blood command
  schema; every coordinate is copied from a computed fact or labelled an estimate (no hallucinated
  coordinates — check against computed ids/values); register honesty (never `FACTS` for an
  LLM-supplied number; estimates labelled); each proposed mutation is invertible via the undo
  journal and leaves `confirmed` entities' state unchanged. Same report rows, scenario kind
  `agent.proposal`.

## 4. What to test first

1. **Geometry kernel (`exact2d.blood`)**: properties + differential tests for `orient`,
   `segments_intersect`, `line_circle_points`, `point_in_polygon`, lengths/areas, `trim`.
   Pure, fast, catches wrongness rather than crashes.
2. **Sensor vs synthetic ground truth**: `scarpa-sense synthetic` writes sheet + `truth.json`;
   sense the PNG at skew/noise 0,1,2; assert entity count, per-entity residual ≤ tolerance,
   `calibration` status, no semantic labels. This is the loop's only true accuracy measurement;
   report residuals, never hide them.
3. **SVG determinism + register honesty**: render twice, byte-compare; proposed entities dashed
   `#7C3AED`, marked `PROPOSED`; title block shows the register line; proposed-only changes do not
   alter the issued digest.
4. **DXF round-trip**: v0 has no DXF writer, so test the round-trip that exists: DXF → `sensed/1`
   → `plan/1` → `report`; counts and lengths equal DXF ground truth exactly (residual 0,
   confidence 1) over a corpus with layers, arcs, polylines, text.
5. **CLI contract**: success writes atomically; typed failure prints
   `scarpa-loop for <path>: <reason>`, exit 1, no output; usage exits 2.

## 5. Timing targets and CI

| Tier | Runs | Budget |
| --- | --- | --- |
| `unit` | `cargo test` + Blood tests | < 5 s |
| `pr` | all eval scenarios: geometry, synthetic sense, determinism, DXF, register | < 30 s total, < 5 s/scenario |
| `full` | + property sweeps, image sensor grid, visual probes, benchmarks, flake repeat | < 2 min gate |

One command does build + gate: `cargo run -p scarpa-eval -- --build --tier pr` builds
`scarpa-loop.exe` (`blood build` in `loop/`) and `scarpa-sense.exe` only when source hashes changed,
then runs scenarios. Non-zero exit propagates to CI.

- **PR gate:** Linux/Windows runner, unit + pr tier, < 2 min including build. Cache `~/.cargo`,
  `target/`, Blood cache keyed by `Cargo.lock`/`package.lock` and source hash; never cache the
  binaries under test without hashing their inputs.
- **Local parity:** `scripts/eval.ps1` calls the same `scarpa-eval`; no second harness.
- **Windows self-hosted** only for real-window E2E and viewer GPU (desktop session, labelled,
  nightly, non-blocking for PRs). PR tier stays headless: no browser, GPU or network.
- **Nightly:** property sweeps with fresh seeds (failures carry minimal seeds), fuzz corpus growth,
  `cargo-mutants` score as a tracked metric, benchmarks vs baseline, flake repeat. Upload
  `build/eval-report.json` every run; comparator masks only declared timing keys.

## 6. Oracle guard policy

Keep the rule (`docs/testing/oracle-guard.md`): product changes cannot change, loosen, delete or
re-pin an oracle in the same diff; workers may add checks; oracle changes are separate, reviewed by
someone else, and show the failure first.

- Frozen roots: `loop/eval/scenarios/**`, `loop/eval/fixtures/**`, committed baseline reports,
  `loop/eval/src/assert_*.rs`, `tests/**/*.blood` + fixtures. Product: `loop/src/**`,
  `loop/sense/src/**`, viewer.
- `scarpa-eval guard --base origin/main --head HEAD` in Rust (a few hundred lines): classify paths;
  for oracle files allow only new files or added scenario steps/assertions, classified from JSON
  data (no AST heuristics). Edit a tolerance, expected value or remove a step → exit 1 with path
  and line. Exit 2 on error. `Oracle-change:` trailer or `## Oracle change` PR section declares a
  deliberate change and may not share a diff with product code.
- Keeping the guard small and data-driven stops it becoming another 150 KB file.

## 7. Annotated bibliography

- **Claessen & Hughes, QuickCheck (ICFP 2000).** https://dl.acm.org/doi/10.1145/351240.351266 —
  origin of property-based testing; shrinking intuition behind proptest and seeded Blood tests.
- **Proptest book.** https://proptest-rs.github.io/proptest/ — per-value generation/shrinking;
  use for geometry properties and regression seeds.
- **Hypothesis.** https://hypothesis.readthedocs.io/ — explicit example databases; model for a
  committed seed corpus.
- **Rust Fuzz Book / cargo-fuzz.** https://rust-fuzz.github.io/book/cargo-fuzz.html and
  **arbitrary** https://github.com/rust-fuzz/arbitrary — structure-aware fuzzing of parsers.
  **afl.rs**: https://github.com/rust-fuzz/afl.rs.
- **cargo-mutants.** https://mutants.rs/ — checks whether assertions catch injected bugs; nightly
  metric first.
- **criterion** https://github.com/bheisler/criterion.rs and **divan**
  https://github.com/nvzqz/divan — statistical, baseline-aware benchmarking.
- **Insta.** https://insta.rs/ — snapshot testing with reviewable diffs; small text outputs only.
- **nextest.** https://nexte.st/ — faster Rust test runner with timeouts and retries.
- **Chen et al., Metamorphic Testing: A Review (CSUR 2018).** https://dl.acm.org/doi/10.1145/3143561
  — metamorphic relations when no oracle exists.
- **Wang, Bovik, Sheikh & Simoncelli, SSIM (IEEE TIP 2004).**
  https://ieeexplore.ieee.org/document/1284395 — structural similarity; thresholded indicator
  paired with masks and probes.
- **Google, Flaky Tests at Google (Micco 2016).**
  https://testing.googleblog.com/2016/05/flaky-tests-at-google-and-how-we.html and **Parry et al.,
  A Survey of Flaky Tests (TOSEM 2021).** https://dl.acm.org/doi/10.1145/3476105 — flakiness erodes
  trust; determinism is the cure, reruns are mitigation.
- **FoundationDB testing.** https://apple.github.io/foundationdb/testing.html and **TigerBeetle
  VOPR.** https://github.com/tigerbeetle/tigerbeetle/blob/main/docs/internals/vopr.md —
  deterministic simulation, virtual time, injected faults.
- **rr record-and-replay.** https://rr-project.org/ — deterministic replay for debugging a failing
  scenario.
- **Repo evidence:** `docs/design-eval/harness-speed.md`, `docs/design-eval/goldens/viewer/README.md`,
  `docs/testing/oracle-guard.md`, `scripts/eval-report-compare.py`, `tools/evalkit/README.md`.
