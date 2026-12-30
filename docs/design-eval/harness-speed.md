# Design-eval harness speed — evidence record (RQ-182)

RQ-182: the design-eval harness (`scripts/design-eval.ps1`, 58 checks) runs in
≤ 60 s, from ≈ 510 s measured. This document is the evidence record for what
was built and measured; the summary table is in
[docs/performance.md](../performance.md) under “Design-eval harness (RQ-182)
— parallel and native”.

**Status: the 60 s target is NOT met.** Best and final numbers, all 58/58
PASS, GPU quiet before and after each: **the gate run at the code head
`a16e562` 103.9 s** (103 922 ms, native evalkit kernels, committed as
`docs/design-eval/harness-speed/gate-report-native.json`); W1's quiet default
run at the same schedule 108.0 s; the two proof runs on `a6e561c` 115.4 s
(native) and 116.9 s (`--reference-python`). Against the ≈ 510 s baseline
(cited from the measurement record, not re-measured here) that is 4.4–4.9×
faster; the gap to 60 s is ≈ 44 s at the best number and the levers are at
the end. The proof reports are equal apart from timing values (58/58 check
rows, 0 non-timing differences in the checks; outside them the two RQ-171
artefact `met` booleans, see §6).

## 1. What changed

- **Parallel and overlapped harness** (`scripts/design-eval.py`,
  `scripts/design-eval.ps1`; W1, branch `feature/scarpa-eval-parallel`):
  - one bounded worker pool for independent subprocesses (`--jobs N`, PS
    `-Jobs N`; default 8; `1` = the serial harness), results collected by
    index so every list keeps the report order (commits `060b728`, `4ff6bea`);
  - `--only <ids>` (PS `-Only`) runs just the stages the named checks need and
    writes only those rows (`--only-list` lists them); `-Only` bypasses the
    background schedule (inline path);
  - every Phase 9 stage and the viewer stages are timed into
    `report.json timing.sections` (`4ff6bea`); decode each state PNG once for
    the P10-04 depth-order sampling (`d32eef4`);
  - the viewer long poles (the 40 WARP captures run1/run2, the 13 scripted
    P10-15 runs, the linework DLL bench, the RQ-171 frame bench, the controls)
    run in background jobs on a priority pool while the Phase 9 stages
    execute (`64d53ab`, `4247d48`, `a39dfb3`, `ff04994`, `216b66e`);
  - the **safe schedule** (`216b66e`, default): P10-03 perf and P10-13 pick
    both run quiet at t = 0 with no overlap clause in their observed strings;
    parity and RQ-171 run on the RTX thread during the pool; `--perf-overlap`
    is an opt-in experiment, default off (see §4, not adopted) — with it the
    three scripted poles run beside perf and pick, and the focused scenarios
    are held back until perf and pick have finished, so the experiment's
    observed clause (“measured while the scripted runs ran (3 processes)”)
    is exactly true (review fix); the
    `dom_metrics` Edge wait is hardened and `--watchdog S` dumps every thread
    stack and exits 3 after S seconds;
  - two hangs found and fixed while measuring (`4247d48`, `ff04994`): (1) a
    `-Jobs 10` run froze because headless Edge exited without POSTing the DOM
    metrics and `dom_metrics` kept waiting on `state['result']` up to the
    600 s deadline with no `proc.poll()` check — now it stops when Edge
    exits, deadline 120 s, kills a stuck Edge, and retries a failed chunk
    once on a fresh profile dir; (2) the `--watchdog` `threading.Timer`
    inherited `daemon=False`, so the interpreter stayed alive after the report
    was written until the timer fired — the Timer is now a daemon thread.
- **Native kernels** (`tools/evalkit`, W2, commit `a13ee54`): a Rust binary
  crate replacing the hot pixel loops, bit-identical to the Pillow 12.3.0
  reference: `png-diff`, `highlight-count`, `palette-counts`,
  `grey-indicator`, `text-ink`, `svg-colour-scan`. Contract and comparison
  results: [tools/evalkit/README.md](../../tools/evalkit/README.md) (69/69
  synthetic + committed-golden cases and 20/20 real-artefact cases equal;
  `cargo test`: 16 kernel + 4 CLI tests pass).
- **Wiring** (this branch, commits `c370e42`, `a6e561c`): `scripts/design-eval.py`
  calls `evalkit <sub> req.json resp.json` (temp files under
  `<out>/evalkit-tmp/`, timeout 120 s) when the native path is on; on any
  error it prints one warning line and runs the Python kernel instead.
  `evalkit_call` also validates the response shape (the required keys per
  subcommand, and every requested id answered for the batched calls); a
  response that fails the check is treated like any other failure — one
  warning line, the Python kernel for that call, and
  `timing.evalkit.fallbacks` incremented. A fallback does not by itself fail a
  check (the Python kernel decides); a non-zero fallback count means the
  native path did not run for those calls (the proof runs: 0 fallbacks).
  `--evalkit PATH` names the binary (default `<repo>/build/evalkit.exe`, else
  `tools/evalkit/target/release/evalkit.exe`); `--reference-python` (PS
  `-ReferencePython`) forces the pure-Python kernels at every call site — the
  untouched reference behaviour. `scripts/design-eval.ps1` passes
  `-ReferencePython` / `-EvalKit` through and builds evalkit offline when
  `build\evalkit.exe` is missing and `-SkipBuild` is not set. `-Jobs 0` or
  less is rejected (the PS script throws, the Python `--jobs` parser errors).
  A `-Only` run records the check ids it was limited to in `report.json
  header.only` (a list); a full run's header carries no `only` key, so its
  shape is unchanged (the two proof reports have none).
  Call sites: `viewer_png_diff` and `diff_png_pure` → `png-diff` (P9-12 sheet
  goldens, P10-09 goldens/run2, P10-06 legend crops, P10-04 parity at tol 8,
  P10-14 linework golden); P10-05 highlight block → `highlight-count`; P10-04
  palette interior counts (4 states) → `palette-counts`; P10-10 grey indicator
  + grey PNG → `grey-indicator`; `text_ink_problems` (P10-01, P10-07 and its
  controls) → one batched `text-ink` call per capture; EV-C contrast token
  scan → one `svg-colour-scan`. `report.json timing.evalkit` records `exe`,
  `reference_python`, `native`, `calls`, `fallbacks`, `ms`.
- **Comparator** (`scripts/eval-report-compare.py`, new): deep comparison of
  two `report.json` files and their `report.md`. It masks ONLY:
  (1) the declared numeric timing keys (`timing`, `measured`'s `value_ms` /
  `load_to_first_frame_ms`, `capture_ms`, `frame_time_*`, `frame_p50_ms`,
  `pick_latency_p50_ms`/`p95_ms`/`max_ms`, `ms`, `timings_ms`, the bare
  `p50`/`p95`/`p99` perf-row keys, …); and (2) timing figures inside the
  `observed` and `evidence` strings of check rows (and the report.md Captures
  `ms` column, Performance table and `total capture wall ms` line). Every
  other field is compared literally — in particular the check-row fields
  `id`, `requirement`, `expected`, `tolerance` and `result` are never masked
  (a changed threshold such as `16.7 ms` → `17.5 ms` in P10-03/P10-13
  expected or tolerance, or `<= 180 ms` in P10-02's requirement, is a DIFF),
  and the `met` / `value` fields of the RQ-171 artefact's `measured` dict and
  `pick_latency_frames_max` are compared exactly. Two opt-in flags, both
  default off and neither ever masking a check field:
  `--ignore-header` masks ONLY `header.commit`, `branch`, `built_binary`,
  `built_binary_sha256`, `blood_version` (for runs made at different
  commits); `--ignore-rq171-artefact-met` masks ONLY the RQ-171
  `measured/*/met` booleans. `--self-test [SEED]` runs 31 assertions on a
  seed with its `report.md` (17 on the committed report, which has no
  `report.md`): timing-only perturbations equal; a changed result, a
  non-timing number, a threshold in expected/tolerance/requirement, a flipped
  RQ-171 `met` (unless the flag), a changed `pick_latency_frames_max`, a
  changed header field (unless the flag) and report.md text changes all come
  out DIFFERENT. Exit 0 only when no non-timing difference exists.

## 2. Environment

- Host: Windows 11, AMD Ryzen 7 8845HS, NVIDIA GeForce RTX 4050 Laptop GPU
  (dx12; WARP "Microsoft Basic Render Driver" for golden captures), shared
  with other workers.
- Python 3.14, Pillow 12.3.0; Blood 0.0.23; Edge 159 headless; evalkit 0.1.0.
- GPU quiet check before and after each timed proof run:
  `powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\ravip\River Pilot\scarpa-integration-core-v2\build\cap\gpu_use.ps1`
  → “GPU QUIET - fine to take a timing number.”, exit 0 (every time). The
  full output names the adapter and the top processes, e.g.
  `gpu: NVIDIA GeForce RTX 4050 Laptop GPU, 0, 0, 27, 6141, 43` (0 %
  utilisation, 27 MB in use; the last two numbers are driver counters).
- After each proof run: 0 `python.exe` processes remained (checked with
  `Get-CimInstance Win32_Process`).
- Host-state notes for every run are in §4–§6.

## 3. Commits and binaries

- Branch `feature/scarpa-eval-integrate`: `a3ebbc8` (merge `a13ee54`,
  evalkit), `9152a83` (merge W1 `fa1de8a`, linework), `c370e42` (evalkit
  wiring + comparator), `c4423a2` (merge W1 `64d53ab`), `438dcc3`, `2025e91`
  (comparator fixes), **`a6e561c`** (merge W1 final `216b66e`) — the proof
  commit — then `bb135c0` (docs + evidence), `e6dfe59` (comparator out-root
  fix), **`a16e562`** — the review-fix commit (strict comparator masking,
  RQ-171 artefact `met` compared, `--ignore-header` /
  `--ignore-rq171-artefact-met`, evalkit response shape validation,
  `header.only` for `-Only` runs, `-Jobs 0` rejected, E1 focused-scenario
  wait): **the code head**, and the commit the gate run was made at — and a
  final commit after it that changes docs/evidence only (no `scripts/` or
  `viewer/` file; the gate report's `header.commit` is `a16e562`, the code
  head).
- `build/scarpa-phase10.exe` sha256
  `b8ab975de610b5c72563b46d6383d053d8cd8d4266c91fb439d3488fd56bdaa6`
  (built at `9152a83`; Blood sources unchanged from main since `20f575e`, so
  the same binary is the proof binary; `git diff 20f575e..a6e561c -- src` is
  empty).
- `build/scarpa_viewer.dll` sha256
  `b408f3941ed6eb89817ddffd34fa7588612fdf6751f049fc552b6f64bcf7d027`
  (7 313 920 B, built after merging W4's `viewer/src/linework.rs`;
  `git diff feature/scarpa-eval-parallel -- viewer` empty). W1's DLL from the
  same sources is `67d46d4a…`; the two differ only in 24 bytes of the PE
  header checksum and linker timestamp/PDB identity (same length, no path
  strings). `viewer/lib/scarpa_viewer.lib` unchanged: sha256
  `f30986a273a294a48bdeaf2e95cf626c5c9fe812cc69807b9bd20648755909d7`,
  4 464 B (the same committed lib at `20f575e1` and `e6dfe591`).
- `build/evalkit.exe` = `tools/evalkit/target/release/evalkit.exe` sha256
  `19fc9a532691426c7191f4114aec4fc4a4348412496a174d4c91b2a84550f058`
  (534 016 B; `evalkit --version` → `evalkit 0.1.0`).

## 4. Before — baseline and intermediate runs

All numbers below are actual runs. **In the repository**: the two proof
reports (`report-reference-python.json`, `report-parallel-native.json`), the
gate report (`gate-report-native.json`) and `timing.txt` (every run's timing,
sections and gpu_use lines). **Cited from TMPDIR runs** (out dirs under
`%TMPDIR%\river-pilot-0bb64bbe\88a9d120-68a6\` for W1's runs and
`%TMPDIR%\river-pilot-0bb64bbe\3c9ed775-5de6\` for this branch's proof and
spot runs; the numbers are recorded in `timing.txt`, the out dirs are not
committed) and **the ≈ 510 s eval-final4 baseline is cited from the
measurement record** (its out dir is no longer on disk; not re-measured
here).

| Run | Commit | Pool | Wall | Checks | Host / notes |
| --- | --- | ---: | ---: | --- | --- |
| eval-final4 (baseline) | 1147d48 (PR #26 head) | serial | ≈ 510 s | 58/58 | cited from the measurement record (eval-final4, out dir no longer on disk), not re-measured here; quiet host; Phase 9 122 s (regen 25 s, DOM metrics 12 s, sheet captures ≈ 60 s, PDF rasters ≈ 36 s, …), Viewer 380 s (40 WARP captures ≈ 122 s, scripted 138 s, linework 40 s, pure-Python analysis 12–15 s, …); the committed report `docs/design-eval/phase10/report.json` is the same commit, 58/58 |
| Chief post-merge quiet baseline | 20f575e1 (main) | serial | 594 s (python 15:56:18 → report 16:06:12) | 59/59 PASS with `-SensitivityProbe` | command `scripts\design-eval.ps1 -Out <dir> -SkipBuild -SkipViewerBuild -SensitivityProbe`; GPU quiet; the extra check is the opt-in P9-05-sensitivity |
| w1-full-j12 | 20f575e + W1 branch | 12 | 254 717 ms | 58/58 | stage-by-stage pool: phases run one after another, each pooled |
| w1-ov-full-j12 | 20f575e + W1 branch | 12 | 195 250 ms | 56/58 | overlap attempt 1: P10-03 NOT IMPLEMENTED — `S1 frame p95 38.456 ms > 16.7 ms`, `S6 frame p95 25.466 ms > 16.7 ms` under full CPU overlap. The reason P10-03 runs quiet alone |
| w1-ov2-full-j12 | 20f575e + W1 branch | 12 | 166 394 ms | 58/58 | overlap attempt 2 |
| w1-ov4-full-j12 | 20f575e + W1 branch | 12 | 145 527 ms | 58/58 | priority-pool overlap |
| w1-ov6-full-j12 | 20f575e + W1 branch | 12 | 134 418 ms | 58/58 | |
| w1-ov6-full-j10 | 20f575e + W1 branch | 10 | 125 562 ms | 58/58 | |
| w1-ov7-full-j8 | 20f575e + W1 branch | 8 | 110 871 ms | 58/58 | pool 8 on the overlap schedule before the safe schedule; this is the run the ps1 help used to call 111.6 s |
| w1-safe-j8 (W1 final default) | 20f575e + W1 branch (`216b66e` schedule) | 8 | 107 951 ms | 58/58 | safe schedule: P10-03 perf and P10-13 pick both quiet at t = 0; gpu quiet before/after |
| w1-e1-j8-a (`--perf-overlap`, not adopted) | 20f575e + W1 branch | 8 | 106 058 ms | 57/58 | pick ran beside the scripted poles: P10-13 FAIL — `pick latency p95 16.727 ms` (budget 16.7 ms) |
| w1-e1-j8-b (`--perf-overlap`, not adopted) | 20f575e + W1 branch | 8 | 95 798 ms | 58/58 | experiment only; the pick latency beside the pool is load-sensitive, so the flag stays default off |
| gate at `e6dfe59` (earlier gate) | e6dfe59 | 8 | 115 170 ms | 58/58 | native evalkit 90 calls / 5 339 ms / 0 fallbacks; the gate report was in TMPDIR only (superseded by the gate at `a16e562`) |

W4's linework work (in `viewer/src/linework.rs`, merged into W1's branch:
`1d3789f` parallel CPU reference, `b1f3b0f` per-process pipeline cache keyed
by adapter): W4's own measurement — reference leg 4.1–4.3 s → 0.86–0.91 s,
run-2 GPU leg 20.8 s → 0.047 s, two-call total ≈ 29.5 s. Measured in the
committed runs here (`P10-14 bench timings_ms`, reference / gpu): w1-full-j12
6 081.1 / 21 632.2 ms; w1-safe-j8 788.4 / 42 907.1 ms; proof reference-Python
768.7 / 47 104.4 ms; proof native 816.2 / 42 872.7 ms; gate at `a16e562`
770.5 / 41 455.5 ms — the GPU leg is
load-dependent (21–60 s across the runs: 60 562 ms in w1-ov4-full-j12,
52 950 ms in w1-ov6-full-j12).

## 5. After — the two proof runs

Same commit (`a6e561c`), same binaries (§3), quiet host (`gpu_use.ps1` before
and after → GPU QUIET, exit 0), pool 8 (the default), run one after the other:

```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\design-eval.ps1 -Out <TMPDIR>\...\w3-proof-ref -SkipBuild -ReferencePython
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\design-eval.ps1 -Out <TMPDIR>\...\w3-proof-nat -SkipBuild
```

| Run | Exit | Checks | `timing.wall_ms` | `timing.pool` | `timing.evalkit` | python left |
| --- | ---: | --- | ---: | ---: | --- | ---: |
| out_ref, `--reference-python` | 0 | 58/58 PASS | 116 851 | 8 | reference_python true, native false, calls 0, fallbacks 0 | 0 |
| out_nat, native (default) | 0 | 58/58 PASS | 115 386 | 8 | native true, calls 90, fallbacks 0, ms 5 413 | 0 |

The 90 native calls in the full run (sum of subprocess wall 5 413 ms, process
start + PNG decode included) replaced the Python kernels: `viewer_analysis`
was 10 363 ms with the reference-Python kernels and 5 946 ms with evalkit —
4.4 s of the analysis stage, inside a run whose wall is set by the overlapped
background poles (below). The two proof walls differ by 1.5 s (1.3 %) — the
run-to-run spread on this shared host; W1's quiet default run at the same
schedule was 107 951 ms (108.0 s), the proof runs 115–117 s (e.g. `dom_metrics`
18 889 ms here vs 16 142 ms in w1-safe-j8; `viewer_captures` 85 703 vs
75 450 ms).

**Per-section `timing.sections` (ms), both proof runs** (sections overlap in
time — backgrounded stages run while others execute — so they do not add up
to the wall):

| Section | native | reference-Python |
| --- | ---: | ---: |
| viewer_captures | 85 703 | 83 461 |
| viewer_scripted | 46 095 | 49 222 |
| viewer_linework | 45 289 | 49 066 |
| pdf_parity | 25 428 | 27 194 |
| dom_metrics | 18 889 | 14 286 |
| viewer_parity | 17 481 | 15 554 |
| viewer_rq171 | 13 026 | 12 715 |
| a3 | 12 634 | 8 716 |
| regen | 12 527 | 14 786 |
| viewer_perf | 9 090 | 9 137 |
| captures | 8 675 | 8 446 |
| viewer_pick | 6 233 | 6 194 |
| viewer_analysis | 5 946 | 10 363 |
| viewer_cli | 4 498 | 3 898 |
| viewer_controls | 3 226 | 3 019 |
| pdf | 1 989 | 4 570 |
| pdf_vector | 1 407 | 1 090 |
| hatch | 1 021 | 897 |
| ad | 573 | 535 |
| contrast | 250 | 521 |
| pagination | 241 | 223 |
| stress | 212 | 250 |
| titleblock | 66 | 80 |
| greyscale | 55 | 54 |
| bands | 34 | 16 |
| extlines | 33 | 23 |
| storey | 28 | 9 |
| fidelity | 12 | 10 |
| cross | 10 | 8 |
| **wall** | **115 386** | **116 851** |

Conditions in both runs (safe schedule): P10-03 perf and P10-13 pick ran
quiet at t = 0, before the pool started; their observed strings carry no
“measured while …” clause (verified in both reports). The viewer parity and
RQ-171 benches ran on the RTX thread during the pool.

### The final gate run at the code head (`a16e562`)

The gate run (by the captain) at `a16e562` — the review-fix commit, which
added the strict comparator masking, the evalkit response shape check, the
`-Only` `header.only` marker and the `-Jobs 0` rejection; no harness logic
that runs a check changed — full native run, pool 8, same binaries as §3,
`gpu_use.ps1` QUIET before (17:35:2x) and after (17:37:1x), 0 `python.exe`
left after: **58/58 PASS, `timing.wall_ms` 103 922 (103.9 s), evalkit 90
calls / 4 930 ms / 0 fallbacks**, `regen_mismatches []`, `goldens_changed
[]`, `waivers []`, no `header.only` key (full run). Committed as
`docs/design-eval/harness-speed/gate-report-native.json` (not TMPDIR-only).
The docs/evidence commit after `a16e562` changes no script or viewer file
(`git diff a16e562..HEAD --stat` shows only `docs/design-eval/**` and
`docs/performance.md`), so the gate report's `header.commit` is the code
head. Its `timing.sections` (ms): viewer_captures 76 222; viewer_scripted
46 940; viewer_linework 43 271; pdf_parity 23 034; dom_metrics 20 172;
viewer_parity 14 377; viewer_rq171 12 974; regen 9 325; captures 9 643;
viewer_perf 9 099; viewer_pick 5 773; a3 5 933; viewer_analysis 5 291;
viewer_cli 3 838; pdf 2 988; viewer_controls 2 934; pdf_vector 1 079; hatch
926; ad 525; stress 346; contrast 276; pagination 263; titleblock 72;
greyscale 61; extlines 27; storey 24; bands 20; cross 13; fidelity 8; wall
103 922. Its P10-03/P10-13 observed strings are clause-free (both ran quiet
at t = 0). The earlier gate run at `e6dfe59` (58/58 PASS, 115 170 ms, evalkit
90 calls / 5 339 ms) was in TMPDIR only and is superseded by this one.

## 6. Equality proof

Command (same commit and exe, §5) — the plain default comparison. The
comparator masks only declared timing keys and timing figures inside the
check rows' `observed` / `evidence` strings; id, requirement, expected,
tolerance and result are compared literally (see §1, Comparator):

```
python scripts/eval-report-compare.py <TMPDIR>\...\w3-proof-ref\report.json <TMPDIR>\...\w3-proof-nat\report.json --label-a reference-python --label-b native
```

Output: `docs/design-eval/harness-speed/compare.txt` (both invocations, full
text):

```
checks: 58 rows — 54 equal, 4 timing-only, 0 DIFF
non-check report.json structure: 243 timing-only field(s), 2 DIFF
  non-timing DIFFs:
    /viewer/artefacts/RQ-171/measured/10k_first_frame_ms/met: A=true  B=false
    /viewer/artefacts/RQ-171/measured/5M_triangles_p95_ms/met: A=false  B=true
report.md: 161 vs 161 lines — 24 timing-only line(s), 0 DIFF
RESULT: DIFFERENT — 2 non-timing difference(s); 271 timing-only difference(s)
```

**58 of 58 check rows: 0 non-timing differences.** The 4 timing-only rows are
**P10-15** (scripted smoke run ms), **P10-03** (frame p50/p95,
`load_to_first_frame_ms`), **P10-12** (B1 steady-state p50/p95, cold
first-frame p50) and **P10-13** (pick latency and frame p50/p95) — in each
the only differing characters are timing figures; every count, id,
requirement, expected text, tolerance, result and evidence path is equal.

**Outside the check rows the only differences are the two RQ-171 artefact
`met` booleans**: 5M p95 26.2 ms (native) vs 45.6 ms (reference) → `met`
true vs false; 10k first-frame 1135.6 ms vs 736.7 ms → `met` false vs true.
RQ-171 is a recorded artefact, not a pass/fail check (its own note: “RQ-171
targets are recorded as measured, not asserted as a check”), and its `met`
booleans are derived from a timing measurement on a shared host — so the
default comparison reports them as a non-timing difference, the truth.
With the explicit flag `--ignore-rq171-artefact-met` (masks ONLY those `met`
booleans; never a check field) the same comparison reports:

```
  options: --ignore-rq171-artefact-met
checks: 58 rows — 54 equal, 4 timing-only, 0 DIFF
non-check report.json structure: 243 timing-only field(s), 0 DIFF
  masked by option(s) --ignore-rq171-artefact-met: 2 field(s)
report.md: 161 vs 161 lines — 24 timing-only line(s), 0 DIFF
RESULT: EQUAL — 58/58 check rows equal, 271 timing-only (masked), 0 non-timing differences; 2 field(s) masked by option(s) --ignore-rq171-artefact-met
```

- Non-check structure (plain): 243 timing-only fields (`timing`,
  `capture_ms`, `frame_time_*`, `pick_latency_p50_ms` / `p95_ms` / `max_ms`,
  `measured`'s `value_ms` and `load_to_first_frame_ms`, perf row
  `p50`/`p95`, the scripted run `ms`, `timings_ms`, …). `pick_latency_frames_max`
  (a frame-count budget) and the RQ-171 `value` counts are compared exactly
  (equal).
- `report.md`: 161 lines vs 161 lines, 24 timing-only lines (the 4 Checks
  rows above, the Captures `ms` column, the Performance table, the
  `total capture wall ms` line), **0 DIFF**. In the Checks table only the
  `observed` cell is masked; requirement, expected and result are literal.
  The two runs' absolute artefact paths differ only by their own `--out` root
  (`out_ref` / `out_nat`); the comparator normalizes each side's out root
  (derived from that report's own `<out>\viewer\...` paths, else the
  report's directory) to `<OUT>` before comparing (`438dcc3`, `e6dfe59`).
  The committed copies in `docs/design-eval/harness-speed/` are the two proof
  reports without their `report.md`; they compare the same way (`--no-md`).
- Two-run proofs hold in both runs: P9-14 `145 of 145` artifacts regenerate
  byte-identically; P10-09 `20 states captured twice: 0 differences … 17
  golden triples checked (0 problems)`; P10-15 `byte-identical True`;
  P10-10 wrote the 3 greyscale PNGs (evalkit's L conversion is
  bit-identical to Pillow's, checked by W2's compare.py on all 1.6 M pixels
  per PNG).

**Comparator self-test** (`--self-test [seed]`): 31 assertions, 0 failed with
a seed that has its `report.md` (`w3-proof-ref/report.json`; 17 assertions on
the committed report, which has no `report.md`, or on a synthetic base):
identical reports equal; timing-only perturbations (timing keys, observed
figures, `report.md` timing columns) equal; a timing figure in `observed`
equal; a flipped result, a non-timing number, a changed threshold in
`expected` / `tolerance` / `requirement` (P10-03 16.7 → 17.5 in each, P10-13
16.7 → 17.5, P10-02 `<= 180 ms` → `<= 190 ms`, in report.json and in the
report.md Checks cells), a flipped RQ-171 `met` (default), a changed RQ-171
`value` (DIFF even with `--ignore-rq171-artefact-met`), a changed
`pick_latency_frames_max`, a changed `header.commit` (default) and changed
`report.md` text all come out DIFFERENT (exit 1); a flipped RQ-171 `met` with
`--ignore-rq171-artefact-met`, and a changed `header.commit` with
`--ignore-header`, come out EQUAL, while `header.python` changed stays
DIFF even with `--ignore-header`.

**Gate comparison across commits** — `docs/design-eval/harness-speed/gate-compare.txt`:

```
python scripts/eval-report-compare.py docs/design-eval/harness-speed/gate-report-native.json docs/design-eval/harness-speed/report-reference-python.json --label-a gate-a16e562 --label-b reference-python --ignore-header --ignore-rq171-artefact-met
```

→ `checks: 58 rows — 54 equal, 4 timing-only, 0 DIFF`, `non-check report.json
structure: 241 timing-only field(s), 0 DIFF`, 3 fields masked by the options
(`/header/blood_version`, `/header/commit` a16e562 vs a6e561c,
`/viewer/artefacts/RQ-171/measured/1M_triangles_p95_ms/met` false vs true),
RESULT: EQUAL, exit 0; `report.md` skipped (no report.md next to the
committed reports). The gate report is the full native run at `a16e562`
(58/58 PASS, 103 922 ms, evalkit 90 calls / 4 930 ms / 0 fallbacks);
`--ignore-header` masks ONLY those five header fields (and the `- commit:` /
`- built binary:` / `- blood:` values in report.md) and
`--ignore-rq171-artefact-met` only the RQ-171 `met` booleans; neither ever
masks a check field. (An earlier gate comparison against the e6dfe59 gate
report — 115 170 ms, 244 timing-only fields, the `met` flip on 5M p95 — gave
the same result; it was regenerated for `a16e562`.)

**Tested on two historical reports** (before the proof, re-run under the
strict comparator): W1's w1-full-j12 vs w1-ov4-full-j12 (both 58/58
pure-Python full runs on 20f575e): 58 rows — 54 equal, 3 timing-only, 1 DIFF;
non-check structure 0 DIFF. The DIFF is P10-13: the ov4 run wrote the overlap
clause “measured while the CPU pool ran (12 jobs), GPU quiet …” in its
observed string while w1-full-j12 did not — a real non-timing text
difference, correctly flagged. Both proof runs were made with the final safe
schedule, which writes no clause (checked above).

## 7. `-Only` spot runs (earlier commit `c4423a2`)

Same commit for each pair, pool 12 (default then), `-Only` inline path, GPU
quiet, same exe/dll/evalkit as §3.

| `-Only` ids | native wall | evalkit | reference-Python wall | comparator | report.md |
| --- | ---: | --- | ---: | --- | --- |
| P9-14, CO-2, P9-12 | 25 073 ms | 16 calls, 1 579 ms, 0 fallbacks | 22 683 ms | 3/3 rows equal, 31 timing-only, 0 DIFF | 75 vs 75 lines, 15 timing-only |
| P10-14, P10-05, P10-09, P10-10 | 57 021 ms | 69 calls, 4 091 ms, 0 fallbacks | 61 677 ms | 4/4 rows equal, 127 timing-only, 0 DIFF | 66 vs 66 lines, 1 timing-only |

(`viewer_analysis` on the P10 spot pair: 6 660 ms native vs 13 770 ms
reference-Python. An earlier P9 spot run, `spot-nat` at `9152a83`, 103 732 ms,
ran beside W1's overlap run and is load-limited; it was superseded by
`spot-nat2` above.) The spot checks: P9-14 145/145; CO-2 minimum structural
stroke contrast 3.00:1 over 4 colours; P9-12 max differing px 0.0 %; P10-05
highlight 1 596 differing / 1 574 within mask+1 (98.6 %) / 0 outside mask+2;
P10-09 0 differences, 17 goldens 0 problems; P10-10 3 grey rows; P10-14
overall cov 0.0075 px / ch 1, golden 0 px, deterministic_png=True — identical
in both modes.

## 8. Native kernels — Python vs evalkit (`tools/evalkit/README.md`)

Indicative timings on the same shared host (evalkit: wall clock per call,
process start + PNG decode + kernel + JSON I/O; Python: one in-process
reference run):

| Kernel | Python ms | evalkit min / med / max ms |
| --- | ---: | --- |
| `highlight-count` S1 vs S5, 1600×1000 (P10-05) | 4 400.9 | 38.2 / 42.6 / 50.5 |
| `grey-indicator` S5, 1600×1000, with grey PNG (P10-10) | 587.0 | 35.6 / 37.4 / 50.9 |
| `palette-counts` S1 / S8 (P10-04) | 175.2 / 187.6 | 35.5–46.4 / 69.0–85.4 |
| `svg-colour-scan` all committed SVGs (EV-C / CO-2) | 291.7 | 120.3 / 126.2 / 131.5 |
| `png-diff` 1600×1000 / 2245×1587 / 3200×2000 (P10-09, P10-04 parity, P10-06, P9-12, P10-14) | 45.9 / 81.1 / 171.4 | 39.2–61.0 / 52.1–66.8 / 86.1–112.6 |
| `text-ink` S1, 1600×1000 (P10-01, P10-07) | 16.1 | 17.1 / 22.1 / 22.2 |

`text-ink` and `png-diff` are near parity with Python per call (process
start-up + decode dominate) — they stay batched per capture and pay off
mainly on the 3200×2000 DPR-2 pair. `pdf-vector-equality` is not ported
(deferred; needs float-format parity for the `round(…, 3/4)` strings).

## 9. The gap to 60 s, and the next levers

- Measured: **103.9 s** — the gate run at the code head `a16e562` (103 922
  ms, native evalkit, committed gate report) — and 108.0 s in W1's quiet
  default run at the same schedule; the two proof runs at `a6e561c` were
  115.4 s (native) and 116.9 s (reference-Python). Baseline ≈ 510 s
  (eval-final4, cited from the measurement record) and 594 s (Chief's
  post-merge baseline with `-SensitivityProbe`). Against ≈ 510 s the harness
  is **4.4–4.9× faster** (77–80 % less wall); **the 60 s target is not met**
  — the honest gap is ≈ 44 s against the best number (103.9 s) and ≈ 48 s
  against 108.0 s (≈ 55–57 s against the proof runs).
- Why: the wall is now set by the longest overlapped poles, not by the
  Python kernels. `viewer_captures` (40 WARP captures, 75–86 s spread across
  the run), `viewer_scripted` (46–49 s), `viewer_linework` (43–49 s) and
  `pdf_parity` (23–27 s) are the large stages; `dom_metrics` (10–20 s) and
  the analysis tail (5.3 s native / 10.4 s reference-Python) follow. Native
  evalkit saved its 4.4 s inside the analysis stage, which is mostly hidden
  under the background poles in the full run.
- The safe schedule deliberately runs P10-03 perf and P10-13 pick quiet at
  t = 0 (the E1 experiment that overlapped the pick failed once at 16.727 ms
  p95 and is not adopted), so the first ~12–15 s (regen + quiet perf/pick)
  is outside the pool.
- An arithmetic estimate of the remaining floor of this schedule (regen
  ~12.5 s + the longest overlapped poles) is ≈ 72 s — above 60 s; it is an
  estimate, not a measurement.
- Next levers (none done here): port `pdf-vector-equality` to evalkit or
  restructure `pdf_parity` (25–27 s); split or shrink `dom_metrics` (one
  Edge getBBox session over 26 823 texts, 10–19 s); trim the 40 WARP
  captures / 13 scripted runs (the 46–49 s poles); push the P10-01..12
  analysis further into native code; and reconsider the quiet-perf
  requirement (e.g. a separate quick perf probe) to shorten the serial head.
- North-star: consulted — the default (native kernels on only after this
  proof, Python fallback on any error, numbers labelled by what was
  measured) follows the “default that could overstate knowledge” bullet;
  every other choice was forced by the task.

## 10. Files

- `docs/design-eval/harness-speed/gate-report-native.json` — the final gate
  run's `report.json` (full native run at the code head `a16e562`, 58/58
  PASS, 103 922 ms, evalkit 90 calls / 4 930 ms / 0 fallbacks).
- `docs/design-eval/harness-speed/report-parallel-native.json` — the proof
  run: native full-run `report.json` (out_nat, commit `a6e561c`).
- `docs/design-eval/harness-speed/report-reference-python.json` — the proof
  run: the same commit and exe with `--reference-python` (out_ref).
- `docs/design-eval/harness-speed/compare.txt` — the comparator output on the
  two proof reports: the plain default comparison (58/58 check rows, 0 DIFF;
  the two RQ-171 artefact `met` booleans reported as the only non-timing
  differences) and the same comparison with `--ignore-rq171-artefact-met`.
- `docs/design-eval/harness-speed/gate-compare.txt` — the gate report (full
  native run at `a16e562`) against the committed reference report with
  `--ignore-header --ignore-rq171-artefact-met`: 58/58 check rows, 0 DIFF.
- `docs/design-eval/harness-speed/timing.txt` — per-run timing, sections,
  P10-03/P10-09/P10-14 rows, evalkit summaries and the gpu_use lines for
  every run cited here (including w1-ov7-full-j8 and the gate run).
