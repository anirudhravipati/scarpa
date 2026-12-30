# Pack D7 performance table (Phase 5 evidence)

The Consultant's Phase 4 D7 note asked for a p50/p95/p99 + peak-memory table
for **wall, ordinary house, HAPCo, school and office** on the fixed host. This
is that recording. It is **one host's measurement, not a benchmark claim**:
absolute numbers include process start-up, and run-to-run spread on a desktop
host is tens of percent for the smallest workloads.

## Methodology

- **Host:** Windows 11, Ryzen 7 8845HS, 15.31 GiB RAM (the same host used in
  [docs/phase4-p1-fixtures.md](phase4-p1-fixtures.md) §6).
- **Executables:** the branch native build
  (`blood build -o build\scarpa-phase5.exe`) and a **baseline** native build
  of `main` at `1f5ba4eb3737ce21ab0c24dfbeb7ee3ebeb57d32`
  (`blood build -o build\scarpa-baseline.exe` in a detached worktree of that
  commit). Each executable is run against the example JSON files committed in
  its **own** checkout (the branch's regenerated JSON and `main`'s Phase 4
  JSON) with an identical workflow.
- **Harness:** [`scripts/performance.ps1`](../scripts/performance.ps1). Per
  workload: 1 warm-up run (not recorded) then **21 timed runs**; wall clock via
  `System.Diagnostics.Stopwatch` around `Process.Start` to exit with a
  busy-poll on `HasExited` (no `Start-Sleep`, whose Windows timer granularity
  would add up to ~16 ms to every short run); peak working set sampled as the
  maximum of busy-polled `WorkingSet64` and `PeakWorkingSet64` (the handle is
  retained so the peak stays readable after exit). Every run's exit code is
  recorded; **all 24 × 22 branch runs and all 24 × 22 baseline runs exited 0**.
- **Percentiles:** nearest rank on the 21 sorted samples: p50 = 11th,
  p95 = 20th, p99 = 21st (= max); min and max are reported alongside.
- **Workloads:** `report` = `scarpa BUILDING.json` (the default load +
  validate + report command); `elevation` = `render ... elevation`;
  `plan` = `render ... plan:<level>:1200` (ground for house/school/office,
  living for HAPCo, ground for wall is not applicable — the wall has no
  declared levels, so the wall pack has `report`, `elevation`, `takeoff` and a
  two-panel sheet only); `takeoff` = `schedule ... takeoff` (text);
  `sheet-*` = `sheet ... A101 ...` with the committed fixture panel specs
  (see the workload list in the script).
- **Reproduce:** from the branch checkout root

  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance.ps1 -Exe build\scarpa-phase5.exe -Label branch -Runs 21 -OutCsv build\perf-branch.csv
  ```

  and the same command in a checkout of `main` `1f5ba4e` with its own
  executable.

## Branch (`feature/scarpa-phase5-annotations`, Phase 5 annotation layer)

| Workload | p50 ms | p95 ms | p99 ms | min–max ms | peak WS MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| `wall-report` | 32.7 | 35.5 | 35.6 | 30.2–35.6 | 3.62 |
| `wall-elevation` | 37.0 | 39.3 | 40.0 | 33.8–40.0 | 3.46 |
| `wall-takeoff` | 36.6 | 39.3 | 40.7 | 33.4–40.7 | 3.33 |
| `wall-sheet` (elevation + takeoff) | 37.4 | 39.9 | 45.3 | 35.3–45.3 | 3.87 |
| `house-report` | 38.6 | 40.3 | 40.3 | 35.6–40.3 | 4.07 |
| `house-elevation` | 46.3 | 48.9 | 49.1 | 43.1–49.1 | 4.35 |
| `house-plan` | 92.0 | 102.8 | 104.1 | 85.3–104.1 | 4.38 |
| `house-takeoff` | 41.0 | 43.0 | 43.2 | 35.9–43.2 | 4.11 |
| `house-sheet-a101` | 96.7 | 109.1 | 118.0 | 89.4–118.0 | 3.74 |
| `hapco-report` | 32.4 | 35.4 | 35.9 | 29.1–35.9 | 3.96 |
| `hapco-elevation` | 37.9 | 40.2 | 40.7 | 34.3–40.7 | 4.30 |
| `hapco-plan` | 38.6 | 40.4 | 41.6 | 35.7–41.6 | 4.33 |
| `hapco-takeoff` | 38.2 | 39.5 | 40.4 | 36.0–40.4 | 3.62 |
| `hapco-sheet-a101` | 40.4 | 42.4 | 42.8 | 39.2–42.8 | 2.52 |
| `school-report` | 60.1 | 64.8 | 70.2 | 54.3–70.2 | 3.93 |
| `school-elevation` | 89.9 | 99.4 | 101.0 | 83.3–101.0 | 4.25 |
| `school-plan` | 88.4 | 96.7 | 99.2 | 81.6–99.2 | 4.28 |
| `school-takeoff` | 65.6 | 70.4 | 86.6 | 60.7–86.6 | 4.03 |
| `school-sheet-a101` | 114.4 | 129.6 | 146.6 | 106.6–146.6 | 2.91 |
| `office-report` | 60.9 | 64.9 | 80.4 | 55.2–80.4 | 3.93 |
| `office-elevation` | 91.0 | 100.8 | 102.5 | 84.0–102.5 | 4.25 |
| `office-plan` | 89.7 | 98.7 | 102.5 | 82.0–102.5 | 4.08 |
| `office-takeoff` | 73.7 | 78.1 | 78.5 | 64.3–78.5 | 4.02 |
| `office-sheet-a101` | 123.7 | 132.8 | 137.4 | 113.3–137.4 | 2.48 |

## Baseline (`main` `1f5ba4e`, Phase 4)

| Workload | p50 ms | p95 ms | p99 ms | min–max ms | peak WS MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| `wall-report` | 32.8 | 37.0 | 37.5 | 30.2–37.5 | 3.64 |
| `wall-elevation` | 36.8 | 47.5 | 61.5 | 33.8–61.5 | 3.77 |
| `wall-takeoff` | 37.5 | 38.9 | 40.7 | 33.8–40.7 | 3.64 |
| `wall-sheet` | 37.2 | 39.9 | 40.5 | 34.8–40.5 | 3.46 |
| `house-report` | 38.8 | 41.9 | 42.4 | 35.8–42.4 | 4.01 |
| `house-elevation` | 45.3 | 48.3 | 48.3 | 40.9–48.3 | 4.18 |
| `house-plan` | 88.2 | 103.3 | 105.1 | 83.9–105.1 | 4.19 |
| `house-takeoff` | 39.1 | 45.2 | 45.2 | 38.2–45.2 | 4.02 |
| `house-sheet-a101` | 88.8 | 93.1 | 106.1 | 81.0–106.1 | 3.45 |
| `hapco-report` | 31.7 | 34.9 | 121.7 | 29.4–121.7 | 3.87 |
| `hapco-elevation` | 38.7 | 41.1 | 41.8 | 32.4–41.8 | 4.11 |
| `hapco-plan` | 36.8 | 42.7 | 43.6 | 34.9–43.6 | 4.13 |
| `hapco-takeoff` | 36.4 | 38.8 | 43.4 | 34.0–43.4 | 3.97 |
| `hapco-sheet-a101` | 39.3 | 42.1 | 53.2 | 35.1–53.2 | 2.89 |
| `school-report` | 58.0 | 65.0 | 69.6 | 54.0–69.6 | 3.84 |
| `school-elevation` | 69.5 | 73.4 | 78.9 | 65.6–78.9 | 4.07 |
| `school-plan` | 71.1 | 73.8 | 78.4 | 65.2–78.4 | 4.08 |
| `school-takeoff` | 66.5 | 70.0 | 71.7 | 59.2–71.7 | 3.93 |
| `school-sheet-a101` | 96.8 | 100.5 | 103.1 | 89.6–103.1 | 3.53 |
| `office-report` | 61.9 | 65.8 | 80.6 | 55.9–80.6 | 3.84 |
| `office-elevation` | 76.3 | 82.5 | 83.0 | 70.5–83.0 | 4.07 |
| `office-plan` | 77.2 | 82.2 | 82.3 | 70.5–82.3 | 3.75 |
| `office-takeoff` | 72.1 | 75.3 | 75.3 | 66.9–75.3 | 3.93 |
| `office-sheet-a101` | 108.8 | 117.4 | 119.0 | 100.8–119.0 | 2.48 |

## Branch vs `main` `1f5ba4e` (p50 delta)

| Workload | main p50 ms | branch p50 ms | delta | peak WS main → branch |
| --- | ---: | ---: | ---: | --- |
| `wall-report` | 32.8 | 32.7 | −0.1 | 3.64 → 3.62 MB |
| `wall-elevation` | 36.8 | 37.0 | +0.2 | 3.77 → 3.46 MB |
| `wall-takeoff` | 37.5 | 36.6 | −0.9 | 3.64 → 3.33 MB |
| `wall-sheet` | 37.2 | 37.4 | +0.2 | 3.46 → 3.87 MB |
| `house-report` | 38.8 | 38.6 | −0.2 | 4.01 → 4.07 MB |
| `house-elevation` | 45.3 | 46.3 | +1.0 | 4.18 → 4.35 MB |
| `house-plan` | 88.2 | 92.0 | +3.8 | 4.19 → 4.38 MB |
| `house-takeoff` | 39.1 | 41.0 | +1.9 | 4.02 → 4.11 MB |
| `house-sheet-a101` | 88.8 | 96.7 | +7.9 | 3.45 → 3.74 MB |
| `hapco-report` | 31.7 | 32.4 | +0.7 | 3.87 → 3.96 MB |
| `hapco-elevation` | 38.7 | 37.9 | −0.8 | 4.11 → 4.30 MB |
| `hapco-plan` | 36.8 | 38.6 | +1.8 | 4.13 → 4.33 MB |
| `hapco-takeoff` | 36.4 | 38.2 | +1.8 | 3.97 → 3.62 MB |
| `hapco-sheet-a101` | 39.3 | 40.4 | +1.1 | 2.89 → 2.52 MB |
| `school-report` | 58.0 | 60.1 | +2.1 | 3.84 → 3.93 MB |
| `school-elevation` | 69.5 | 89.9 | +20.4 | 4.07 → 4.25 MB |
| `school-plan` | 71.1 | 88.4 | +17.3 | 4.08 → 4.28 MB |
| `school-takeoff` | 66.5 | 65.6 | −0.9 | 3.93 → 4.03 MB |
| `school-sheet-a101` | 96.8 | 114.4 | +17.6 | 3.53 → 2.91 MB |
| `office-report` | 61.9 | 60.9 | −1.0 | 3.84 → 3.93 MB |
| `office-elevation` | 76.3 | 91.0 | +14.7 | 4.07 → 4.25 MB |
| `office-plan` | 77.2 | 89.7 | +12.5 | 3.75 → 4.08 MB |
| `office-takeoff` | 72.1 | 73.7 | +1.6 | 3.93 → 4.02 MB |
| `office-sheet-a101` | 108.8 | 123.7 | +14.9 | 2.48 → 2.48 MB |

**Reading the table.** Load/report and take-off schedules are unchanged
(within ±2 ms, sign-alternating). The wall pack is unchanged. The school and
office plan/elevation/sheet workloads pay for the new annotation layer: 31 and
17 space tags per storey, 16 and 10 grid bubbles per plan, section/elevation
markers, dimensions, door swings and window reveals, with the same launch
overhead (~28–30 ms floor from process start-up on this host, visible in the
`wall-report` row). Net drawing time rises by roughly 15–20 ms on the widest
plans and elevations (school plan ≈ 43 → 60 ms excluding the launch floor,
about +40 % of the net render; office elevation ≈ 48 → 61 ms). Peak working
set stays in the same 2.5–4.4 MB band on both sides. Nothing here is a
benchmark claim; re-run the harness on your host for comparable numbers.

## Earlier recordings

Phase 1–4 timings on this host are recorded in
[docs/phase4-p1-fixtures.md](phase4-p1-fixtures.md) §6 and in
[BUILD.md](../BUILD.md) (Phase 1–4 checkpoint sections). Those earlier
harnesses measured `Start-Process` with a 1 ms sleep poll and a 7-run sample;
their absolute p50 values are lower by the timer granularity and are not
directly comparable to this table's 21-run busy-poll numbers — compare rows
within a table, not across tables.

## Phase 6 — families edit → recompute → render timing and scale sweep

The Phase 6 D7 ride-along: how long one **type edit → re-resolve every
instance → render** takes on the re-expressed office fixture
([office-archetype-families.scarpa.json](../examples/office-archetype-families.scarpa.json),
39 types, 479 instances), how the families re-expression compares with the
same office authored element-by-element, and how the family layer scales at
**1k / 10k / 100k instances**. This is **one host's recording, not a benchmark
claim**: the same host as above (Windows 11, Ryzen 7 8845HS, 15.31 GiB RAM),
the same busy-poll methodology, nearest-rank percentiles, process start-up
included in every number (~25–30 ms floor visible in `families-report`).
Every run exited 0.

- **Executable:** `blood build -o build\scarpa-phase6.exe` from the branch
  `feature/scarpa-phase6-types-instances`.
- **Harness:** [`scripts/performance-families.ps1`](../scripts/performance-families.ps1).
  1 warm-up run (not recorded) then **21 timed runs** for each families/office
  workload; **1 warm-up + 11 timed runs** for the scale workloads (the 100k
  rows take ~8 s each). Peak working set sampled the same way.
- **Reproduce:** from the branch checkout root

  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-families.ps1 -Exe build\scarpa-phase6.exe -Label phase6 -Runs 21 -ScaleRuns 11 -OutCsv build\perf-phase6.csv
  ```

### Families re-expression vs the authored office (479 instances, 21 runs)

`edit-recompute` = `scarpa edit-type … meeting-room width 6500000 …`.
`edit-render` = that edit followed by `render … plan:ground:1200` of the
saved edited model, timed as one sample (two process starts — so read it as
an upper bound on the edit→render loop; an in-process caller pays only the
edit + re-evaluation).

| Workload | p50 ms | p95 ms | p99 ms | min–max ms | peak WS MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| `families-report` (`scarpa BUILDING.json`) | 63.7 | 73.4 | 87.3 | 57.0–87.3 | 3.98 |
| `families-elevation` | 93.7 | 99.9 | 108.9 | 85.6–108.9 | 4.30 |
| `families-plan-l1` | 93.1 | 98.7 | 99.1 | 85.1–99.1 | 4.33 |
| `families-takeoff` | 73.4 | 77.7 | 114.7 | 67.3–114.7 | 4.07 |
| `families-types` (type schedule, 39 rows) | 105.0 | 110.3 | 124.3 | 97.7–124.3 | 4.08 |
| `families-instances` (instance list, 479 rows) | 106.1 | 113.3 | 113.8 | 97.1–113.8 | 4.08 |
| `families-sheet-a101` | 125.9 | 131.0 | 134.3 | 115.0–134.3 | 3.80 |
| **`families-edit-recompute`** (edit + re-resolve + validate + save) | **83.5** | **89.2** | **91.0** | 75.1–91.0 | 4.03 |
| **`families-edit-render`** (edit + re-resolve + save + plan render) | **177.2** | **182.0** | **183.5** | 159.9–183.5 | 4.14 |
| `office-report` (authored fixture) | 62.9 | 69.1 | 80.2 | 58.9–80.2 | 4.01 |
| `office-elevation` | 90.7 | 97.3 | 98.4 | 81.7–98.4 | 4.31 |
| `office-plan-l1` | 90.5 | 95.0 | 96.3 | 81.8–96.3 | 4.34 |
| `office-takeoff` | 72.8 | 75.2 | 75.6 | 66.8–75.6 | 4.08 |
| `office-sheet-a101` | 124.4 | 129.3 | 129.5 | 112.9–129.5 | 4.36 |

**Reading it.** One type edit touching all 21 meeting-room instances costs
83.5 ms p50 as a full process (load the 207 KB declared JSON, re-resolve 479
instances, re-validate, re-serialise the declared projection and save) —
about **+20 ms p50** over plain `families-report` (63.7 ms), i.e. roughly
59 ms of net work over the ~25–30 ms launch floor. Rendering the edited
plan in a second process (`edit-render`) costs 177.2 ms p50 — about 84 ms
more than rendering one process's plan alone (93.1 ms), which is just
`edit-recompute`'s cost again; there is no hidden second evaluation path.
Against the **authored-element office** the families re-expression is within
**+1 to +3 ms p50** on every shared workload (report +0.8, elevation +3.0,
plan +2.6, takeoff +0.6, sheet +1.5 ms — the resolve-from-declarations cost on
load); peak working set is in the same 3.8–4.4 MB band on both. Note the
p50 spread is a few ms for these sizes, so treat the signed deltas as
indicative: the honest statement is that the families layer adds no more than
a few milliseconds, dominated by launch.

### Scale sweep: 1k / 10k / 100k instances (11 runs each)

Scale models are generated by the harness from the committed families fixture
by appending `meet-partition` wall instances on a 6 m grid outside the
building (same type, level and frame shape) and raising only the declared
resource budget in the generated copy (`max_entities` 1 000 000,
`max_component_records` 20 000 000 — the default budget is 16 384 / 131 072);
the committed fixture is never modified. `types` = `scarpa schedule … types`
(load + resolve + validate + type schedule with closed-form totals over every
resolved instance); `edit` = `scarpa edit-type … meet-partition length
4800000 …` (load + edit + re-resolve every instance + validate + save the
declared projection).

| Instances | File MB | `types` p50 ms | `types` p95/p99 ms | `edit` p50 ms | `edit` p95/p99 ms | peak WS MB |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 000 | 0.29 | 147.2 | 155.5 / 155.5 | 114.8 | 132.5 / 132.5 | 4.08 |
| 10 000 | 1.79 | 900.0 | 936.5 / 936.5 | 756.4 | 797.7 / 797.7 | 4.08 |
| 100 000 | 16.89 | 8 717.2 | 9 003.6 / 9 003.6 | 7 912.6 | 8 035.0 / 8 035.0 | 4.08 |

**Reading the curve.** From 1k to 100k instances (×100) the `types` workload
goes 147 → 8 717 ms (×59) and `edit` 115 → 7 913 ms (×69). Step by step:
1k → 10k adds ~753 ms for 9 000 instances (~84 µs each), 10k → 100k adds
~7 817 ms for 90 000 (~87 µs each) — the `types` cost is **linear in the
instance count** above the fixed ~60 ms launch/base-fixture floor (load +
resolve + validate + evaluate + schedule; ~84–87 µs per instance). `edit`
(re-resolve + re-validate + serialise) runs ~60 µs per instance at 1k,
~71 µs at 10k and ~80 µs at 100k — mildly superlinear (whole-table rebuild
and reindex on every edit), not a cliff. The 100k model is 16.9 MB of
declared JSON (479 + 99 521 instances) and fits comfortably inside the raised
budget. The sweep is monotonic. The 11-sample p95/p99 for scale rows are a
coarse upper bound (with 11 samples p95 and p99 are the maximum), not a tail
estimate. `peak WS` is reported by the harness's sample loop and reads in the
same ~4 MB band at every scale — that loop samples the child's working set
and is dominated by the image's small early-page footprint; it is **not** a
reliable measure of the 100k model's full heap (the 16.9 MB JSON alone
exceeds it), so do not read the scale rows' peak WS as a memory claim.

**Render at scale.** Rendering was timed only up to 1k instances in the
sweep (`scale-1000-render`, elevation: p50 127.9 ms, p95/p99 144.2 ms); a
single post-harness probe at 10k instances rendered the elevation in
**847 ms** to a 6.2 MB SVG (and a `spaces` schedule took 397 ms). A 100k
elevation render was **not** attempted: the SVG backend draws every visible
face as a polygon, so it scales with instance count and output size
(roughly 600 KB per thousand walls) — a practical ceiling of the diagnostic
SVG renderer, recorded as not measured rather than estimated.

**Limits of this evidence.** One host, one executable, one recording;
process start-up is included in every row; scale models are synthetic
replications of one wall type on an empty store (not a surveyed project and
not a mixed family); each process re-reads the whole declared JSON, so the
per-instance figures include JSON parse and resolve, not only kernel work.
Re-run the harness on your own host for comparable numbers; nothing here is
a benchmark claim.

## Phase 7 — layer edits and material takeoff

The Phase 7 D7 ride-along: how long one **`scarpa edit-layer`** call takes on
the two coupled targets (the legacy insulated-wall element and the families
`external-wall` type), the edit followed by a plan render, and the materials
fixture's report / materials schedule / A101 sheet. This is **one host's
recording, not a benchmark claim**: the same host as above (Windows 11,
AMD Ryzen 7 8845HS, 15.31 GiB RAM), the same busy-poll methodology, one
warm-up run (not recorded) then **21 timed runs** per workload, nearest-rank
percentiles (p99 = the maximum sample for 21 runs), process start-up included
in every number (the ~25–32 ms floor visible in `wall-report`). Every one of
the 10 × 22 = 220 runs exited 0.

- **Executable:** `blood build -o build\scarpa-phase7.exe` from the branch
  `feature/scarpa-phase7-material-assembly`.
- **Harness:** [`scripts/performance-layer-edits.ps1`](../scripts/performance-layer-edits.ps1).
- **Reproduce:** from the branch checkout root

  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-layer-edits.ps1 -Exe build\scarpa-phase7.exe -Label phase7 -Runs 21 -Warmup 1 -OutCsv build\perf-phase7.csv
  ```

- **Workloads.** `wall-edit-layer` = `scarpa edit-layer
  examples\insulated-wall.scarpa.json wall-south 1 thickness 200000 …`;
  `wall-edit-material` = the same wall, `… wall-south 1 material brick …`;
  `families-edit-layer` = `scarpa edit-layer
  examples\office-archetype-families.scarpa.json external-wall 1 thickness
  100000 …`; `families-edit-layer-render` = that edit followed by `render …
  plan:ground:1200` of the saved edited model, timed as one sample (two
  process starts — an upper bound on the edit→render loop); `materials-*`
  run on `examples\office-archetype-families-materials.scarpa.json` (the
  families fixture with declared densities): `report` (default load +
  validate + report with per-element mass lines), `materials-schedule` =
  `schedule … materials` (text), `materials-sheet-a101` = `sheet … A101 …
  plan:ground:1200@250 section:y:19000:-y@250 elevation@250
  schedule:materials`, `materials-edit-layer` = the `external-wall` wool
  75 → 100 mm edit.

| Workload | p50 ms | p95 ms | p99 ms | min–max ms | peak WS MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| `wall-report` | 31.8 | 36.3 | 40.3 | 28.5–40.3 | 3.75 |
| `wall-edit-layer` (element `wall-south` wool 150 → 200 mm) | 35.6 | 40.2 | 40.7 | 33.9–40.7 | 3.80 |
| `wall-edit-material` (element `wall-south` layer 1 → brick) | 36.1 | 38.0 | 38.9 | 33.4–38.9 | 3.06 |
| `families-report` | 61.9 | 67.8 | 84.1 | 59.6–84.1 | 3.97 |
| **`families-edit-layer`** (type `external-wall`, 14 instances re-resolved) | **85.4** | **89.0** | **91.1** | 79.7–91.1 | 4.10 |
| **`families-edit-layer-render`** (edit + save + plan render) | **176.8** | **183.6** | **183.9** | 162.7–183.9 | 4.44 |
| `materials-report` | 63.3 | 66.1 | 66.2 | 60.3–66.2 | 3.98 |
| `materials-schedule` (materials takeoff, 7 rows) | 77.8 | 83.6 | 84.8 | 70.6–84.8 | 4.10 |
| `materials-sheet-a101` (3 views + materials panel) | 135.5 | 142.0 | 142.0 | 126.6–142.0 | 4.11 |
| `materials-edit-layer` (same edit on the materials fixture) | 89.3 | 93.0 | 115.4 | 77.9–115.4 | 3.88 |

**Reading it.** Each edit workload is a complete process: read the declared
JSON, resolve the 479 family instances (14 for the families `external-wall`
edit, one authored wall for the insulated-wall element), apply the layer edit
(geometry + stack + assembly), validate the whole candidate, serialise the
declared projection and save it. On the families fixture that costs 85.4 ms
p50 — about **+23 ms p50** over plain `families-report` (61.9 ms), in the same
band as the Phase 6 `edit-type` workload (83.5 ms p50 on its own recording),
and it is dominated by the shared load + resolve + validate path rather than
by the edit itself. `families-edit-layer-render` (176.8 ms) is essentially the
edit (85.4 ms) plus one plan render (~91 ms), two process starts, so an
upper bound on the loop. On the wall the edit adds ~4 ms p50 over plain
report/validate while also writing the edited JSON. The materials workloads
include the 210 KB declared JSON: the materials takeoff adds ~15 ms p50 over
the plain report (~78 vs ~63 ms) for the closed-form loop over 360 geometry
elements and 7 declared materials, and the A101 sheet pays for three exact
1:250 view panels on top of the embedded materials panel (135.5 ms). Peak
working set stays in the same ~3–4.5 MB band throughout.

**Caveats.** One host, one executable, one 21-run recording; the 21-sample
p95/p99 are a coarse upper bound (p99 is the maximum sample for most rows);
process start-up is included in every number; the families edit and the
insulated-wall edit are different schemas (29 vs 4 entities before resolve)
and the timings are not a comparison across models or releases — compare rows
within this table. Re-run the harness on your own host for comparable numbers.
## Phase 8 — read-only IFC import (one host's recording, not a benchmark claim)

The Phase 8 D7 ride-along: how long one **`scarpa import-ifc`** run takes on
the two pinned real corpus files (FZK Haus IFC4, 2,570,803 bytes, SHA-256
`70cc8ff245fc0894201d96496c031005a5cbd7a96b22d8a1b87c5a883fb77994`; Duplex
IFC2X3, 1,656,153 bytes, SHA-256
`707a032566dee8e969a44d95509be46d646440e2443624709f8d3ae2b45f4656`). This is
**one host's recording, not a benchmark claim**: the same host as above
(Windows 11, AMD Ryzen 7 8845HS, 15.31 GiB RAM), the same busy-poll
methodology (process start-up included, ~25–32 ms floor), one warm-up run
(not recorded) then **21 timed runs** per workload, nearest-rank percentiles
(p99 = the maximum sample for 21 runs).

- **Executable:** `blood build -o build\scarpa-phase8.exe` from the branch
  `feature/scarpa-phase8-ifc-import`.
- **Harness:** [`scripts/performance-ifc.ps1`](../scripts/performance-ifc.ps1).
  Inputs are **hash-checked before timing** against the pinned SHA-256 values
  in the external corpus cache (`..\scarpa-corpus-cache\ifc`, or
  `$env:SCARPA_IFC_CORPUS_DIR`, or `-CorpusDir`); a missing or mismatched file
  stops the harness with an explicit `asset unavailable` message. Corpus
  files are never copied into the repo. Each run writes the saved schema-v6
  JSON and the disposition report to the scratch directory.
- **Reproduce:** from the branch checkout root

  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-ifc.ps1 -Exe build\scarpa-phase8.exe -Label phase8 -Runs 21 -Warmup 1 -OutCsv build\perf-phase8-ifc.csv
  ```

- **Workloads.** `import-fzk` = `scarpa import-ifc fzk_house_arc.ifc
  build\perf-ifc\fzk.json build\perf-ifc\fzk-report.txt` (2 levels, 7 spaces,
  14 imported, 43 unsupported, 66 skipped (49 at the recorded head plus 3 counted IfcVirtualElement and 14 IfcAnnotation) — 44,249 STEP entity records read);
  `import-duplex` = the same command on `duplex_arc.ifc` (4 levels, 21 spaces,
  83 imported, 95 unsupported, 111 skipped — 27,529 STEP entity records).
  Each run includes process start-up, STEP scanning/tokenizing, the subset
  geometry/space/opening resolution, whole-building validation, the
  deterministic JSON serialisation and the disposition report. **Every one of
  the 2 × 22 = 44 runs exited 0.**

| Workload | p50 ms | p95 ms | p99 ms | min–max ms | peak WS MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| `import-fzk` (2.57 MB IFC4, 2 levels, 7 spaces) | 105.1 | 116.2 | 121.3 | 96.8–121.3 | 3.71 |
| `import-duplex` (1.66 MB IFC2X3, 4 levels, 21 spaces) | 87.6 | 97.5 | 100.8 | 77.3–100.8 | 3.81 |

**Reading the table.** Both files are read, tokenized, subset-resolved,
validated, serialised and reported in under ~0.12 s p50 as a full process on
this host (about 80–110 ms over the ~25–32 ms launch floor), and the larger
FZK file (2.57 MB, 44k STEP records, 7 footprints) costs about 17 ms more p50
than Duplex (1.66 MB, 27.5k records, 21 spaces); peak working set stays in
the same ~3.7–3.8 MB band. The readings are dominated by process start-up
and STEP scanning rather than by any evaluation kernel. **Caveats.** One
host, one executable, one 21-run recording; p95/p99 are a coarse upper bound
on 21 samples (p99 is the maximum sample); process start-up is included in
every number; re-run the harness on your own host for comparable numbers.

## Phase 9 — vector PDF export (one host's recording, not a benchmark claim)

The Phase 9 D7 ride-along: how long one **vector PDF** write takes against the
same document written as SVG. **One host's recording, not a benchmark claim**:
the same host as above (Windows 11, AMD Ryzen 7 8845HS, 15.31 GiB RAM), the
same busy-poll methodology (process start-up included, ~25–32 ms floor), one
warm-up run (not recorded) then **21 timed runs** per workload, nearest-rank
percentiles (p99 = the maximum sample for 21 runs).

- **Executable:** `blood build -o build\scarpa-phase9.exe` from the branch
  `feature/scarpa-phase9-issuable-set`.
- **Harness:** [`scripts/performance-phase9.ps1`](../scripts/performance-phase9.ps1).
  Every run writes to the scratch directory (`build\perf-phase9\`) only; the
  committed repo is never modified. Output sanity after the timed runs: the
  18-page instances PDF has 18 pages and a 594 × 420 mm page box (587 278
  bytes); the ordinary-house A101 PDF is **334 772 bytes** (the committed file
  at HEAD, after the arc-sweep re-issue; the timed run wrote the pre-fix PDF,
  335 186 bytes) against 388 745 bytes for its SVG. **All 4 × 21 = 84 runs
  exited 0.**
- **Reproduce:** from the branch checkout root

  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-phase9.ps1 -Exe build\scarpa-phase9.exe -Label phase9 -Runs 21 -OutCsv build\perf-phase9.csv
  ```

- **Workloads.** `oh-a101-svg` = `scarpa sheet examples\ordinary-house.scarpa.json
  <out>.svg A101 "General arrangement: plan, section and door/window schedule"
  plan:ground@100 section:x:6000:-x@100 schedule:openings`; `oh-a101-pdf` = the
  same command with `<out>.pdf`; `instances-svg` = `scarpa schedule
  examples\office-archetype-families.scarpa.json <out>.svg instances` (the
  479-instance, 18-page schedule); `instances-pdf` = the same with `<out>.pdf`
  (one PDF page per schedule page). Each run is one complete process: load,
  validate, compose the document, serialise it (SVG text or PDF content
  stream) and write it.

| Workload | p50 ms | p95 ms | p99 ms | min–max ms | peak WS MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| `oh-a101-svg` (A101 sheet as SVG, 388 745 B) | 168.8 | 201.3 | 231.9 | 149.6–231.9 | 4.66 |
| `oh-a101-pdf` (same sheet as vector PDF, 334 772 B) | 195.8 | 233.8 | 262.7 | 163.7–262.7 | 4.08 |
| `instances-svg` (18-page instances schedule as SVG, 578 705 B) | 286.7 | 337.5 | 347.9 | 231.7–347.9 | 4.18 |
| `instances-pdf` (same 18 pages as vector PDF, 587 278 B) | 513.9 | 623.5 | 633.2 | 456.1–633.2 | 4.24 |

**Reading it.** Writing the PDF costs about **+27 ms p50** over writing the SVG
for the A101 sheet (195.8 vs 168.8 ms p50 — the PDF is smaller in bytes, the
extra time is the PDF content-stream serialisation plus the WinAnsi text and
advance-width pass) and about **+227 ms p50** for the 18-page instances
schedule (513.9 vs 286.7 ms — 18 PDF pages, each with their own page object
and text runs; the SVG stacks the same pages in one document). Both are single
processes dominated by the shared load + resolve + compose path (~0.17 s /
~0.29 s floor), so the PDF writer itself is a fraction of each number. Peak
working set stays in the same ~4–4.7 MB band throughout.

**Cross-check on another host.** The Consultant's independent
single-host medians (same workloads, its own host): ordinary-house A101 PDF
245.5 ms (231–257), 18-page instances PDF 539.1 ms (493–597), same schedule
SVG 333.4 ms (322–337). Different absolute numbers (different host), same
shape: the 18-page PDF is ~1.6–1.8× its SVG, the A101 sheet PDF ~1.15–1.2×.

**Design-eval harness wall time.** The full harness
(`scripts/design-eval.ps1 -Out design-eval-out -Commit <sha> -SensitivityProbe`,
`-SkipBuild`) — regenerating 141 committed artifacts plus 3 A3 sheets, the DOM
text metrics in Edge, contrast, layer bands, hatch, witness lines, storey
column, titleblock, P9-15, PDF page/text checks, vector equality, raster
parity (WinRT at 300 dpi + Edge captures), pagination, state matrix,
cross-output sweep, 13 goldens, DPR 2 and greyscale — takes **89.3–89.5 s**
wall clock on this host (two runs: 89.3 s at db4513f, 89.5 s at 194e734;
the build step adds ~20–30 s when it is not skipped).

**Caveats.** One host, one executable, one 21-run recording; p95/p99 are a
coarse upper bound on 21 samples (p99 is the maximum sample); process
start-up is included in every number; the timings are not a comparison
across models or releases — compare rows within this table. Re-run the
harness on your own host for comparable numbers.

## Phase 9b — the 1:10 A3 detail sheet (one host's recording, not a benchmark claim)

The Phase 9b D7 row: how long the 1:10 A3 detail sheet
(`examples/archdetail-detail.scarpa.json`, one view panel at 1:10 + titleblock
with the new Paper / Revision / Date fields, 10 dimensions, 13 leader notes,
12-row material key) takes to compose and write as SVG and as vector PDF.
**One host's recording, not a benchmark claim**: the same host as the Phase 9
table above (Windows 11, AMD Ryzen 7 8845HS, 15.31 GiB RAM), the same
busy-poll methodology (process start-up included), one warm-up run then **21
timed runs** per workload (nearest-rank percentiles; p99 = max on 21 samples).

- **Executable:** `blood build -o build\scarpa-phase9b.exe` from
  `feature/scarpa-phase9b-archdetail`.
- **Harness:** [`scripts/performance-phase9b.ps1`](../scripts/performance-phase9b.ps1).
  Writes to `build\perf-phase9b\` only. Output sanity: `a501.pdf` is 1 page,
  page box 420 × 297 mm, 71 046 bytes; `a501.svg` viewBox `0 0 420 297`,
  84 739 bytes. **All 2 × 21 = 42 runs exited 0.**
- **Reproduce:**

  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-phase9b.ps1 -Exe build\scarpa-phase9b.exe -Label phase9b -Runs 21 -OutCsv build\perf-phase9b.csv
  ```

- **Workloads.** `a501-svg` = `scarpa sheet examples\archdetail-detail.scarpa.json
  <out>.svg A501 "External wall, flat roof and ground slab junction with a
  window: detail section at 1:10 (authored nominal detail, not a survey)"
  section:x:1200:-x@10 page:A3 rev:A`; `a501-pdf` = the same command with
  `<out>.pdf`.

| Workload | p50 ms | p95 ms | p99 ms | min–max ms | peak WS MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| `a501-svg` (1:10 A3 detail sheet as SVG, 84 739 B) | 55.8 | 63.8 | 74.2 | 42.3–74.2 | 3.54 |
| `a501-pdf` (the same sheet as vector PDF, 71 046 B) | 63.3 | 79.0 | 94.6 | 47.8–94.6 | 4.43 |

**Reading it.** The detail sheet is a small document (one view panel, 25
cut-band polygons, 10 dimensions, 13 leader notes, ~590 hatch strokes, ~70
texts); writing it as vector PDF costs about **+7.5 ms p50** over the SVG
(63.3 vs 55.8 ms), both dominated by process start-up and the shared
load + resolve + compose path. **Caveats.** One host, one executable, one
21-run recording on a machine that was also running other work (a separate
consultant cross-check on its own quieter host recorded ~31.6 ms SVG / 31.3 ms
PDF for the same sheet — The Consultant's independent single-host medians;
these two figures are mine and are recorded as measured here); p95/p99 are a
coarse upper bound on 21 samples; process start-up is included in every
number; re-run the harness on your own host for comparable numbers.


## Phase 10 D7 — viewer (Rust/wgpu backend)

Recorded from the committed harness report `docs/design-eval/phase10/report.json`
(run at `ec86f62`) on the same host (Windows 11 laptop: NVIDIA GeForce RTX 4050
Laptop GPU, AMD Radeon 780M Graphics, WARP; `rustc 1.101.0`, `cargo 1.101.0`,
Blood 0.0.23). One host, one recording; not a benchmark. Goldens are captured
on WARP (`--adapter cpu`); performance is measured on the RTX 4050
(`--adapter gpu`).

**SCN1 pack (V0-milestone recording: `scarpa.viewer_bench` pack mode, 5 repeats,
min / mean ms; bytes; axonometric `ViewDraw` per building; the pack code is
unchanged since):**

| Fixture | items | SCN1 bytes | pack min ms | pack mean ms |
| --- | ---: | ---: | ---: | ---: |
| office-archetype (S1/S5/S6/S7/S13) | 2323 | 916 659 | 4.636 | 5.473 |
| ordinary-house (S2/S3/S4/S11) | 644 | 189 262 | 0.995 | 1.150 |
| many-materials (S8/S9) | 644 | 189 262 | 0.978 | 1.321 |
| long-names (S12) | 644 | 189 262 | 1.019 | 1.178 |
| office-archetype-families (B1/B2) | 2274 | 908 396 | 5.172 | 5.400 |

(empty-building has no geometry and is skipped by the bench: the viewer's empty
state packs a zero-count SCN1 header of 160 bytes.)

**Frames (`--frames 120`, 10 warm-up frames excluded, 1600×1000 DPR 1, `--adapter gpu`,
RTX 4050, driver 32.0.16.1719):**

| State | p50 ms | p95 ms | p99 ms | `load_to_first_frame_ms` | `capture_ms` | draw calls |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| S1 idle ortho (office-archetype) | 0.439 | 0.860 | 1.109 | 1741 | 1846 | 34 |
| S4 section clip x = 6 m (ordinary-house) | 0.230 | 0.714 | 0.997 | 1720 | 1797 | 4 |
| S6 selected single (office-archetype) | 0.458 | 0.519 | 0.667 | 1673 | 1772 | 36 |
| B1 fit-all (office-archetype-families) | 0.370 | 0.681 | 0.917 | 1700 | 1793 | 26 |

**Capture wall ms per captured state** (whole `scarpa view --capture-png`
process on WARP, golden run; includes Blood load/validate/pack + DX12 device
creation + font rasterisation + render + readback + PNG):

| State | wall ms | State | wall ms |
| --- | ---: | --- | ---: |
| S1 idle ortho | 2799 | S10 empty | 2382 |
| S2 idle persp | 2524 | S11 error state | 2420 |
| S3 zoom top | 2535 | S12 motion mid | 2578 |
| S4 section clip | 2461 | S13 DPR 2 (S1) | 3061 |
| S5 hover | 2582 | S13 DPR 2 (S6) | 2919 |
| S6 selected | 2643 | L1 loading | 2649 |
| S7 multi-select | 2702 | B1 fit-all | 3135 |
| S8 many-materials | 2471 | B2 ×10 zoom | 2839 |
| S9 many-materials | 2430 | S14 long material name | 2543 |
| E1 elevation −x | 2514 | E2 empty long-names | 2460 |

**Other measured facts:**

| Measure | Value |
| --- | ---: |
| adapters enumerated (`--adapter-probe`) | AMD Radeon 780M Graphics (integrated, 32.0.31033.3) · NVIDIA GeForce RTX 4050 Laptop GPU (discrete, 32.0.16.1719) · Microsoft Basic Render Driver (cpu / WARP, 10.0.26100.10248) |
| peak working set (S1, 120 frames) | 294 MB GPU · 175 MB WARP (first milestone measurement; not re-measured in the committed report) |
| `build/scarpa_viewer.dll` (v1b recording from `ec86f62`; the DLL is not byte-reproducible) | sha256 `335fa7e934c744c68092ec679102726e73cf7b2ce1197a60c25b8ca265b60703`, 6 491 648 B. Viewer-window pass: final review-fix build 7 065 088 B sha256 `faa21083…` (code commit `1147d48`; an earlier build at `05851b0` was 7 064 576 B sha256 `a8f0fb8d…`) |
| `viewer/lib/scarpa_viewer.lib` | v1b: sha256 `fb80db9a8d29112cce26b86d50188b2d1d015e9d39e33d53cf3184490ff6b6d6`, 2 348 B. Viewer-window pass: sha256 `f30986a273a294a48bdeaf2e95cf626c5c9fe812cc69807b9bd20648755909d7`, 4 464 B |
| GPU↔CPU pick agreement (non-edge samples, 20 captures) | 11 263 / 11 263 |
| WARP↔GPU parity (pixels with channel diff > 8, budget 0.5 %; S1/S2/S4/S6/E1) | S1 0.0378 %, S2 0.0291 %, S4 0.0000 %, S6 0.0378 %, E1 0.0000 % |
| repeat-run determinism | WARP: PNG + stable manifest + layout + picks byte-identical for all 20 states (two runs) |
| pick latency, async readback (`scarpa_viewer_bench`, P10-13 — bench mechanism only) | 1 000 008 triangles, 1600×1000 DPR 1, RTX 4050, 120 frames after 10 warm-up: pick p50 4.511 / p95 5.669 ms (max 6.730 ms) over 119 resolved picks; latency 1 frame max (`pick_latency_frames_max`, the max of `wait_frames`); **0 blocking readback waits** — the loop waits once per frame on the previous frame's fence (headless vsync analogue), not on a readback; control (sync readback) 130 blocking waits → flagged. *(v1b recording: in v1b the product capture path read picks synchronously and there was no window / hover path — RQ-037; the viewer-window pass runs the same picker on the window path, one-frame latency, `sync_waits` 0 readback waits with `fence_waits` counted, P10-15)* |
| frame bench (RQ-171 artefact baseline at PR #23, monolithic merged mesh) | 1 000 008 triangles p50 4.390 / p95 5.348 ms, mesh build 83.883 ms · 100 000 instances (1 200 000 triangles) p50 5.200 / p95 6.381 ms, 3 draw calls, mesh build 118.656 ms · 5 M triangles not measured (720 MB vertex buffer > 256 MB device max buffer; the v1b device request now asks for the adapter's own limits, see below) |

**Reading it.** `load_to_first_frame_ms` is ~1.7 s on this recording
(S1 1741 ms): DX12 device creation plus loading the font faces (primary + the
fallback chain) at startup (cold), the same for every capture and state; it
was 0.75–0.83 s before the [P10-V0-6] fallback faces were loaded up front. The
steady-state frame cost on the RTX 4050 is ~0.23–0.46 ms p50 and ~0.52–0.86 ms
p95 for every canonical state (the 16.7 ms target is met by an order of
magnitude; the S1/S6 draw calls are 34/36 with the instanced fill passes).
WARP (the golden reference) is ~2.4–3.1 s of capture wall per state (includes
the fallback-face load) and is not a performance claim. One host, one recording with the machine otherwise idle; re-run the
harness on your own host for comparable numbers. *(v1b recording: in v1b the interactive window was not built and the pick-latency bench (P10-13) was the DLL mechanism only — the viewer-window pass adds the window and the scripted mode; see the Window and scripted mode recording below.)*

**Viewer v1b — RQ-171 instanced renderer (one host, measured on the RTX 4050,
final build; not a benchmark claim).** Through the viewer DLL's development
entry `scarpa_viewer_bench` (mode `frame`), committed in
`docs/design-eval/phase10/v1b/bench-frame-{instanced,merged}.json`: synthetic
box grid, 1600×1000 DPR 1, one frame = encode + submit + wait on the device,
40 frames after 10 warm-up on the instanced path (instanced draws per type,
CPU AABB cull, LOD shells, edges kept in the merged buffer for pixel parity)
and 20 after 5 on the merged path (same host, same run):

| instances (triangles) | instanced p50 / p95 ms | merged p50 / p95 ms | draw calls | mesh build ms (inst / merged) | first frame ms (inst / merged) |
| --- | ---: | ---: | ---: | ---: | ---: |
| 10 000 (120 000) | 0.940 / 1.126 | 0.858 / 0.909 | 3 | 34.2 / 11.5 | 1049.8 / 992.8 |
| 83 334 (1 000 008) | 5.532 / 5.860 | 5.152 / 5.712 | 3 | 284.4 / 67.0 | 1319.2 / 1159.3 |
| 100 000 (1 200 000) | 4.990 / 5.199 | 5.775 / 6.299 | 3 | 329.0 / 91.2 | 1364.2 / 1209.5 |
| 416 667 (5 000 004) | 20.639 / 21.031 | 21.766 / 25.119 | 3 | 1609.6 / 555.6 | 3420.8 / 3586.4 |

RQ-171 targets as measured in the committed evidence JSONs above: 1M
triangles p95 ≤ 16.7 ms — met (5.86); 5M triangles p95 ≤ 33 ms — met (21.03);
100k instances ≤ 50 draw calls — met (3); 10k-element model→first frame ≤ 1 s
— **not met** (1.05 s). The harness report's own re-run of the instanced bench
on the final build (`viewer.artefacts.RQ-171.measured`, not asserted as a
check; 60 frames after 10 warm-up) measures 5.859 ms / 21.054 ms / 3 draw
calls / 1.080 s — the same verdicts (run-to-run variation); the `met`
booleans there are host-load sensitive — the 5M row is 21.054 ms p95 here
(≤ 33 ms, met); a review run on a contended host recorded 45.9 ms p95 (not
met) — a caution noted in review, not a run recorded in the repo.
`first_frame_ms`
is the whole cold path from the synthetic model's
creation through `prepare_render` (DX12 device creation, font atlas, buffer
uploads) to the first submitted frame waited on; `load_to_first_frame_ms`
1025.2 ms of the 10k row is `prepare_render` and the steady frame is 0.94 ms.
The merged path is close to instanced in this bench because edges stay in the
merged buffer on both paths (the pixel-parity rule: instanced draws cover the
fills only), so instancing saves the fill draws (5M: 21.0 vs 25.1 ms p95) and
replaces per-item draws on models with repeated types (S1: 34 draw calls = 30
instanced + 4) rather than the edge pass. The 5M row is vertex-bound and
fill-light (each 1 m box is ~0.67 px across): it measures vertex throughput,
not fill. Draw calls are 2 per instanced type + 4 shared passes (S1: 34); a
hover/selection state adds 2 (tint + edge) → 36. The frame bench's 3 draws
are one type's 2 instanced fills plus the merged edge pass. `mesh_build_ms` is larger on the
instanced path (types + padded instance data; 5M: 1610 vs 556 ms) and is
included in `first_frame_ms`. Cleaner frames on the canonical states
(`--frames 120`, P10-03) are unchanged from the table above: the synthetic
box grid is the stress case. GPU cull threshold sweep (compute compaction +
indirect draws above 3 000 000 instances): `bench-gpucull-{gpu,cpu}.json` in
the same directory. Golden clause: the 17 goldens are unchanged (0 px) and 7
of them draw instanced types (S1, S5, S6, S7, both S13 states, E1; the
other 10 have `instanced_types` 0) — every instanced type in those states is
a 2-triangle quad with one exact shell, so the golden clause is met for the
exact instanced shell; LOD shells are an approximation, not golden-covered,
and no golden state selects a coarser shell. **Not built:** streamed SCN1
chunks; the interactive
window (RQ-037) frame time on a hardware adapter is not measured here.

**Window and scripted mode (RQ-037, RQ-142, RQ-181) — one host's recording,
not a performance claim.** Measured 2026-12-30 on the dev host through the
product CLI `scarpa view examples/office-archetype.scarpa.json axonometric
--script smoke.scenario.json --out DIR --size 640x400 --dpr 1 --adapter cpu`
(WARP, Microsoft Basic Render Driver, dx12) and from the host trace
(`SCARPA_WINDOW_TRACE=1`, wall milliseconds between host steps):

| Part | Time |
| --- | ---: |
| CPU frame build (layout re-measure, glyph atlas, mesh, buffers, encode) | 6–17 ms |
| one WARP frame on the GPU (the bounded wait at the next frame start) | 170–250 ms |
| 36-frame smoke scenario, wall | 28–37 s in the harness runs (37.3 s / 36.1 s; 10.7 s in one quieter traced run) |
| async hover pick latency | 1 frame (the next `frame_begin` drains the map callback; `sync_waits` 0 readback waits, `fence_waits` = waited frames, deterministic) |

WARP is a software rasteriser: 0.17–0.25 s per 640×400 frame is the cost of
the GPU work, and the scripted smoke runs 36 frames because it exercises
two 180 ms transitions at 16 ms per frame and two-frame pick latencies. The
per-frame rebuild of the mesh, atlas and buffers is the declared limit of
this pass (§10 of `docs/phase10-viewer.md`); no 60 fps claim is made for
WARP and no hardware-adapter window frame time is recorded here. `sync_waits`
is the synchronous-readback counter (0 on the product window and scripted
paths by construction — nothing there blocks on a map); the pacing waits the
scripted host does per frame are counted separately in `fence_waits`. The
scripted mode is check **P10-15** in the harness (two byte-identical runs,
observers, focused scenarios, tampered-expect control); the same numbers are
summarised in `docs/design-eval/phase10/report.{md,json}` (`viewer.scripted`).

**Real-window smoke (P10-16, added with the display-handle fix).**
`scarpa view examples/ordinary-house.scarpa --window-smoke 8 --capture-png
OUT.png --size 640x400`: 8 painted frames 640×400 logical at the OS scale
1.25 (800×500 device px) in a real winit window on the RTX host, presented
through the Fifo swapchain, then the interaction phase (posted Win32 input:
left-drag orbit of six moves, wheel notch, keys P and L, a click; then step 7
(zoom-bound branch) 16 posted wheel messages wheel in to the zoom-in limit in
perspective at the viewport centre, D 17.00338 → 5.422972 m = the bound, plus
one absorbed message; then — RQ-037 orbit-faces — step 8, a longer left-drag
orbit of twelve moves of 24 px = 72° yaw from the post-drag yaw 63° to 135° at
that bound; 16 more painted frames), then the presented frame read back and
written: whole run ~8.2 s idle (process start, device creation, 24 paints,
interactions, shot, exit; posted 46 messages, interaction painted 16). Timing
only, not a frame-rate claim: the smoke's frames are awaited per paint (encode
+ present + the key-S copy), so this figure is not a steady-state frame time.

**RQ-037 orbit-faces: the window draws the full outward face set (P10-18).**
For an uncut window view the packed draw is every outward face of the
evaluated solids (`scene.outward_view_draw`: office axonometric 4 646 items /
9 292 triangles, was 2 323 / 4 646; ordinary house 1 292 / 1 830, was 644 /
911), and the renderer discards back faces per fragment. Measured by the
implementer on a quiet GPU (`gpu_use.ps1` exit 0 before and after): WARP
640×400 frame 0.92 → 1.08 s (+17 %); ticks-only 26-frame run 24.03 →
28.02 s; 15-frame office orbit probe 20.9 → 24.96 s. Deterministic: the same
scripts, same outputs; one host's recording, not a performance claim. The
lever if this cost ever needs to come down is `cull_mode: Some(Back)` on the
triangle pipelines (not built).

**RQ-172 linework card v1 (P10-14 — correctness instrument, not a performance
claim).** Measured 2026-12-29 in-process through the viewer DLL development
entry `scarpa_viewer_bench` (mode `linework`), adapter **WARP** (Microsoft
Basic Render Driver, dx12, adapter kind `cpu`, driver 10.0.26100.10248),
720×480 device px, DPR 1, 96 dpi → 3.779528 px/paper mm at 1:100, CPU
reference N = 128 (16 384 samples/px). One bench call renders the card three
times (good path, 4× MSAA control, 1-bit control) at `sample_count 1` for
the good path and the 1-bit control (`linework-bench-run1.json`, the RQ-172
branch record; the committed report's re-run on the final build measured
reference 4 507.0 + GPU 13 487.5 = 17 994.5 ms, bench call 18 057.9 ms, with
the same result and golden sha256):

| Part | Time ms |
| --- | ---: |
| CPU f64 supersampled reference (N = 128, 16 384 samples/px, 720×480) | 4 554.6 |
| GPU renders (good path + `msaa_only` + `defect`) on WARP | 16 395.3 |
| whole bench call | 21 035.1 |

Software rasterisation; the figures say what a harness check costs, not how
fast the renderer is. Result on the same run: coverage error max 0.007537 px
(worst weight 0.35 mm; 0.0034 / 0.0037 / 0.0051 / 0.0075 px for 0.13 / 0.18 /
0.25 / 0.35 mm; limit 0.5 px, all 64 080 compared pixels of the card's
345 600 — the other pixels lie outside the coverage boxes and are not
compared, and no assertion covers them — no edge exclusion)
and channel error max 1/255 (limit 2/255, 2 880 polygon-edge pixels excluded);
controls `msaa_only` 0.319647 px / 80 per 255 and `defect` 0.662144 px / 110
per 255, both flagged. Raw record:
`docs/design-eval/phase10/v1b/linework/linework-bench-run1.json`; details in
`docs/phase10-viewer.md` §9.


## SCMB v1 D7 — the binary model file (recorded on schema 6; sizes moved at schema 7)

> **This section is the schema-6 recording.** The D7 measurement was taken when
the binary format was schema 6 (20-section header, section 1 the string table
and 19 field sections 2..20). Schema 7 — added by the spine rebuild; 22
sections, the keyed `annotations` store in section 21 and the `identity`
ledger in section 22, sections 14..17 retired and empty — is described in
[docs/scmb-format.md](scmb-format.md) §7a. The committed `.scarpa` files are now
schema 7; the files changed size at schema 7, up for most models and down for
spine-10k: office-archetype 57 972 → 59 965 B, dense-openings 57 996 →
59 989 B, school 16 459 → 16 931 B, office-archetype-families 26 586 →
26 819 B, families-materials 26 807 → 27 042 B, ordinary-house 5 607 → 5 729 B,
archdetail-detail 3 546 → 3 672 B, insulated-wall 1 602 → 1 636 B, wave-field-roof
1 967 → 1 999 B, spine-10k 404 333 → 395 045 B (the full schema 6 → 7 size and
SHA-256 table is §11 of docs/scmb-format.md). The encode/decode timings below
were not re-measured at schema 7 (and the per-file sizes quoted further down
are the schema-6 bytes); re-run the harness on your own host for current
numbers.

How long the authored SCMB file takes to decode and re-encode, and what each
committed fixture weighs against its legacy JSON. **One host's recording, not
a benchmark claim**: Windows 11 Home, AMD Ryzen 7 8845HS, 15.31 GiB RAM; the
machine otherwise idle; one executable (`blood build scarpa.scmb_bench.main
-o build\scmb_bench.exe`); **one warm-up run + 21 timed runs per fixture**;
`encode` = `scarpa.scmb.encode_building` (`validate` + canonical encode, the
bytes the committed binaries are), `decode` = `scarpa.scmb.decode_building`
(header, CRC, string table, 19 sections, resolve, reindex, validate). Each
row is one child process per run: the child times 21 in-process decode/encode
pairs after a warm-up (median of the 21 process medians reported as p50), and
the parent records the child's peak working set and process wall time
(including start-up + the warm-up + 21 pairs). The CSV is written to
`build\perf-scmb.csv`; re-run with:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-scmb.ps1 -Exe build\scmb_bench.exe -Label scmb -OutCsv build\perf-scmb.csv -Markdown build\perf-scmb.md
```

| Fixture | JSON bytes | SCMB bytes | ratio | encode p50 ms | decode p50 ms | process wall p50 ms | peak WS MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `examples/office-archetype.scarpa` | 1383325 | 57972 | 23.86x | 10.311 | 9.054 | 528.6 | 2.6 |
| `examples/office-archetype-families.scarpa` | 207185 | 26586 | 7.79x | 10.987 | 11.795 | 602.2 | 2.6 |
| `examples/office-archetype-families-materials.scarpa` | 210276 | 26807 | 7.84x | 10.336 | 11.377 | 576.2 | 2.6 |
| `examples/office-archetype-families-materials-edited.scarpa` | 210277 | 26807 | 7.84x | 9.956 | 10.905 | 558.8 | 2.6 |
| `examples/school-archetype.scarpa` | 398102 | 16459 | 24.19x | 15.781 | 15.323 | 762.9 | 2.6 |
| `examples/ordinary-house.scarpa` | 111504 | 5607 | 19.89x | 0.93 | 0.907 | 78.3 | 2.6 |
| `examples/hapco-house-26-4.scarpa` | 67513 | 8954 | 7.54x | 0.23 | 0.208 | 44.9 | 2.6 |
| `examples/archdetail-detail.scarpa` | 40696 | 3546 | 11.48x | 0.087 | 0.082 | 35.3 | 2.6 |
| `examples/archdetail-detail-edited.scarpa` | 40696 | 3546 | 11.48x | 0.091 | 0.084 | 35.7 | 2.6 |
| `examples/wave-field-roof.scarpa` | 24748 | 1967 | 12.58x | 2.632 | 2.56 | 149.7 | 2.6 |
| `examples/insulated-wall.scarpa` | 2606 | 1602 | 1.63x | 0.077 | 0.07 | 35.2 | 2.6 |
| `examples/core-v2-fixtures/layered-wall.v2.scarpa` | 21484 | 1805 | 11.90x | 0.06 | 0.059 | 33.2 | 2.6 |
| `examples/core-v2-fixtures/highrise-topology.v2.scarpa` | 21063 | 1987 | 10.60x | 0.061 | 0.058 | 32.6 | 2.6 |
| `examples/design-eval/dense-openings.scarpa` | 1383349 | 57996 | 23.85x | 9.014 | 7.852 | 481 | 2.6 |
| `examples/design-eval/many-materials.scarpa` | 124901 | 6741 | 18.53x | 0.93 | 0.928 | 80.2 | 2.6 |
| `examples/design-eval/thin-layers.scarpa` | 112274 | 5624 | 19.96x | 0.993 | 0.982 | 81.2 | 2.6 |
| `examples/design-eval/long-names.scarpa` | 111881 | 5984 | 18.70x | 1.046 | 1.003 | 81.8 | 2.6 |
| `examples/design-eval/missing-claims.scarpa` | 109112 | 5514 | 19.79x | 0.943 | 0.896 | 77.4 | 2.6 |
| `examples/design-eval/empty-building.scarpa` | 3870 | 993 | 3.90x | 0.007 | 0.006 | 29.7 | 2.6 |
| `examples/design-eval/long-names-empty.scarpa` | 1527 | 682 | 2.24x | 0.003 | 0.003 | 28.9 | 2.6 |

**Reading it.** Decode and encode are both dominated by the shared validated
model contract (`resolve`, `reindex`, `validate`, the design fingerprint),
not by the byte codec: the 58 KB office model decodes in 9.1 ms p50 and
re-encodes in 10.3 ms p50 (the JSON reader of the same model took seconds —
the legacy JSON fixture is 1.38 MB of pretty text); the 26 KB families model
(the 479 instances resolve on load) is ~11 ms each way; ordinary-house is
under 1 ms; insulated-wall and the empty fixtures are tens of microseconds.
Peak working set is 2.6 MB for every fixture (the native bench process is
dominated by start-up; the 21 decode/encode pairs reuse one small model).
Process wall p50 includes one process start-up (~29 ms floor) plus the
warm-up and 21 pairs. **Sizes** (JSON bytes of the same model → SCMB bytes):
office-archetype 1 383 325 → 57 972 (**23.86×**), dense-openings 1 383 349 →
57 996 (23.85×), school 398 102 → 16 459 (24.19×), ordinary-house 111 504 →
5 607 (19.89×), archdetail-detail 40 696 → 3 546 (11.48×),
office-archetype-families 207 185 → 26 586 (7.79×),
office-archetype-families-materials 210 276 → 26 807 (7.84×),
insulated-wall is **10.81× like-for-like** (the migrated v6 JSON, 17 314 B →
1 602 B; 1.63× only against the *legacy v1* JSON, 2 606 B — a different,
smaller shape) — a small-file exception where 997 B of the 1 602 B is the
fixed preamble (272 B header + table, 725 B string table) and 605 B the 19
field sections; and the near-empty design-eval stress fixtures
long-names-empty 1 527 → 682 (2.24×) and empty-building 3 870 → 993 (3.90×),
where the fixed preamble and the long-name string table dominate. The size
floors are a large-file claim (≥ 3× for models whose JSON is ≥ ~4 KB).
**Caveats.** p50 is the median
of 21 process medians; timings were taken on a machine that was also running
other work (the busiest samples of a fixture vary by ~10–20 %); re-run the
harness on your own host for comparable numbers. The full size table with the
per-fixture targets is in [docs/scmb-format.md](scmb-format.md) §10.



## M-spine D7 — the 10k spine rebuild: incremental family edits, undo, the change record

**One host's recording, not a benchmark claim**: Windows 11, AMD Ryzen 7 8845HS,
**shared with other workers** (runs vary; the evidence files say so on every
run). Fixture `examples/spine/spine-10k.scarpa` — a committed, pinned
10,000-instance building whose dominant type is `meet-partition` (9,542 walls).
Instrument: `build\scarpa-spine.exe bench examples\spine\spine-10k.scarpa edits`
— in-process `std.sys.Clock.now` around each `scarpa.spine.Session.apply` call,
per edit, **no serialisation**; the full-rebuild control replays the same edits
through `set_type_parameter` / `move_instance` + `Building.validate` + the
before/after design hash. Evidence files: `examples/spine/rq083-edits-20.txt`
(RQ-083), `examples/spine/rq007-undo.txt` (RQ-007),
`examples/spine/perf-spine-before.csv` and `perf-spine-after.csv` (process wall
and in-process rows, instruments named separately).

**RQ-083 — 20 consecutive edits (10 `edit-type` + 10 `move-instance`).**
Target: **p95 ≤ 100 ms** per edit. Measured session p95 **206.6 / 217.4 /
220.2 ms** over three runs (p50 183.2 / 200.1 / 184.8 ms, nearest-rank) —
**status: NOT met** (about 2.1× over the target). **Superseded by the
follow-up subsection below** (branch `feature/rq083-views`, merge `6d1bca3`):
this block stays as the frozen before record; on the unified tree the 20-edit
mixed p95 is 33.8–44.0 ms and the per-kind targets are met except the 20 ms
10k-instance update budget (see the follow-up). The independent Consultant
run at the merged tree recorded p95 223.7 / 265.0 / 257.1 ms (2.2–2.7× over).
Against the full-rebuild control the session is **about 9–19 % faster**
(full-rebuild p50 209.7 / 238.1 / 227.4 ms; (control − incremental) / control =
12.6 / 16.0 / 18.7 % in these runs, 19.4 / 13.0 / 8.8 % in the Consultant's
runs). The session building is bit-for-bit equal to the full rebuild; the
first edit-type changes 9,542 instances, the final design is `35b6dcd368a4`.

- **Per-kind split of the 20 edits** (a later run, `bench … edits` printing the
  two kinds separately, on the same host while busier than runs 1–3): mixed
  p50 218.1 / p95 244.7 ms; **edit-type** (n = 10, each changing **9,542
  instances** of 10,000) p50 239.3 / p95 262.3 ms; **move-instance** (n = 10,
  each changing **one** instance) p50 195.3 / p95 226.0 ms. The single mixed
  p95 hides that difference; the control per kind was p50 242.0 (edit-type) and
  236.1 ms (move-instance).
- **Breakdown of one `edit-type`** (`bench … breakdown meet-partition length
  4800000`): design-hash-before 39.0 ms, **incremental-apply 61.3 ms** (9,542
  affected instances), validate-after-edit 26.9 ms, design-hash-after 50.5 ms,
  full-rebuild 53.4 ms (matches: yes). On this edit the **scoped derive is
  slower than a full derive** (61.3 vs 53.4 ms), so the Session's ~9–19 % gain
  over the control comes from skipping the whole-model family validation after
  the edit, not from the derive.
- **No dependency graph.** The affected set is found by reading every declared
  instance — a **subset re-derive by scan**. RQ-083's dependency-graph part is
  not built.
- **Next levers** (not done here): the two whole-model design hashes (39.0 ms
  before, 50.5 ms after), the post-edit validation (26.9 ms), and the
  whole-store clone / splice / reindex.

**RQ-083 follow-up — the dependency graph, memoised hash and incremental views (status now MET for the edit p95 target; the 20 ms 10k-instance update budget is not met).**

**One host's recording, not a benchmark claim**: the same Windows 11 host (AMD
Ryzen 7 8845HS, **shared with other workers**). Every quiet run quoted here
was taken with `gpu_use.ps1` reporting GPU QUIET before and after: the
unified-tree runs read CPU load ≤ 6 % before and ≤ 4 % after, and the
graph-branch clean retry runs 0–3 % before and 1–14 % after (one unrelated
`blood` test process of the views worker was finishing beside them, not a
bench or harness). Load-limited runs are labelled in the evidence files
and are not used for these numbers. Fixture unchanged:
`examples/spine/spine-10k.scarpa` (10,000 instances; `meet-partition` 9,542
walls). Code: `feature/rq083-views` at `7535473` = merge `6d1bca3` of
`feature/rq083-graph` (`8d1ac00`) into the views branch (later review fixes —
the stateless-path fallback for a building that declares agents, ports or
relations, and a comment-only header edit — leave every measured path
unchanged: every fixture with declared instances has none of the three).
Instruments:
`bench … edits` (in-process `std.sys.Clock.now` around each
`scarpa.spine.Session.apply`, no serialisation; full-rebuild control replays
the same 20 edits through `set_type_parameter` / `move_instance` +
`Building.validate` + before/after design hash), `bench … breakdown-session
meet-partition length 4800000` (per phase of one edit-type and one
move-instance), and `bench … views` (each of the same 20 edits followed by
`ViewCache.update`, with the equality check of all seven views against the
from-scratch views once after the last edit-type and once after the last
move-instance). Evidence files: `examples/spine/rq083-edits-20.txt` (the
frozen record plus the dated follow-up section),
`examples/spine/rq083-graph-2026-12-30.txt` (graph pass 1–4),
`examples/spine/rq083-views-merged-2026-12-30.txt` (unified tree: `views` ×2,
`edits` ×1), `examples/spine/rq083-sweep-2026-12-30.txt` (captain
back-to-back sweep, main `20f575e1` exe vs unified-tree exe, both quiet). The
spike documents `docs/rq083-spike-results.txt` and `docs/rq083-research.md`
are research artifacts on the unmerged branch `feature/rq083-spike`, not part
of the product.

**The engine.**

- `src/edit_graph.blood` (`scarpa.edit_graph`, one `EditGraph` owned by a
  `scarpa.spine.Session` as an additive field `graph: EditGraph = EditGraph.empty()`):
  the **dependency graph** of the resolved building — a node per declared type
  (`type_map`, `type_instances`), a node per declared instance
  (`instance_index`: id → declaration index), a node per host group
  (`group_of`, `group_members`: an opening shares its host wall's group, every
  other instance is its own group), type→instance and group↔member edges,
  and the row slots of the seven derived tables (`entities`, `geometry`,
  `material_stacks`, `assemblies`, `openings`, `spaces`, `level_refs`: the
  authored prefix plus each declaration's contiguous row run, one pointer walk
  per table in declaration order). On `spine-10k`: 39 type nodes, 10,000
  instance nodes, 9,879 host-group nodes, 10,000 type→instance edges, 10,000
  group↔member edges. The **affected set is derived from the graph, not
  scanned**: an edit-type visits the edited type's instances and their host
  groups — **9,542 visited, 19,084 dependency reads**; a move visits one host
  group — **1 visited, 2 reads**; the instance declaration list is not
  scanned. Some O(n) work remains inside the per-edit record validation (the
  measured validate-records line, 0.6–1.5 ms across the quiet runs):
  `validate_instances_at_indexed` reads the store entities table once
  (10,000 rows on spine-10k) to rebuild the set of authored ids; every
  edit-type clones the types table (`type_edit_types`, 39 rows) and every
  move-instance clones the whole instance declaration list
  (`validate_move_records` → `move_edit_instances`, 10,000 declarations).
  None of that is the affected-set scan — the affected set is the graph's —
  but it is not O(affected) either.
- **Memoised design hash** (fingerprint JSON as cached per-row string pieces —
  119,701 pieces, plus the cached assembled byte buffer and its digest):
  after an edit only the changed rows are re-encoded (a full-derive edit
  compares the new row's encoded piece with the cached piece — encode-first
  diff; the geometry-only mode uses the effective-value rule) and the digest
  comes from one `blake3`: when every replacement piece keeps its byte length
  the cached buffer is **patched in place** at the pieces' offsets; otherwise
  a new buffer is spliced from the cached pieces. Both paths hash exactly the
  same 15.8 MB byte stream, so the digest is identical
  (`Building.design_hash()`; `EditGraph.build`'s digest equals it on ten
  committed fixtures and the digest is re-proved on every committed edit).
- **Delta validation**: the edited types table whole + the affected instance
  records (`validate_instances_at_indexed`) + the changed rows with the
  legacy rules (`validate_delta`: per-row geometry metadata, aperture-host
  rules, assembly/kernel checks) + the host budget (`enforce_budget`), in the
  place of the whole-model `validate_building_after_family_edit` (58.3 ms on
  the loaded spike host, 26.9 ms in the frozen breakdown). When the delta
  rules cannot be proven — a Room type edit or Room instance in the affected
  set, pinned solver runs or source facts, a row-count change, a changed row
  outside geometry/openings, a changed geometry node count, a building with
  declared agents, ports or relations (their checks — `Store.validate_agent_position`
  over the evaluated geometry, the port frame check, `relations.validate` —
  read the changed geometry rows, so such a building takes the stateless
  validated path) or a building whose derived tables are not the resolved
  shape — the Session falls back to
  the stateless `scarpa.sdk.commit` path and drops the graph. An
  envelope-coupled affected assembly is not a fallback condition: the
  affected assemblies are the derived rows from `assembly_from_layers`
  (`src/families.blood` 715 in the merged tree), always `.FixedEnvelope`, so
  the condition cannot arise; `check_assembly_row` refuses such a row typed
  `.Unsupported` instead — a typed refusal
  of a row the derive cannot produce, not a fallback.
- `src/edit_views.blood` (`scarpa.edit_views`): `ViewCache` for the seven
  affected views — `instance_views`, `instance_list`, `type_schedule`,
  `takeoff_schedule`, `materials_schedule`, `opening_schedule`,
  `space_schedule`; `ViewCache.build` is the one-time from-scratch build;
  `ViewCache.update(cache, building, digest, affected_ids)` recomputes only
  the affected rows, using lean closed-form **element facts** for a
  single-node `Extrusion` tree under a quarter-turn frame (9,832 rows of
  spine-10k) with the real `quantities.element_report` as the fallback (49
  host walls carrying opening cuts, profiles, height cells), and re-sums
  every accumulation in the from-scratch order so each maintained view equals
  the from-scratch function bit for bit (`==`).

**Before → after (one host, quiet runs).** Frozen before: `bench … edits`
three runs p95 206.6 / 217.4 / 220.2 ms (p50 183.2 / 200.1 / 184.8); per-kind
edit-type p50 239.3 / p95 262.3 ms, move-instance p50 195.3 / p95 226.0 ms;
breakdown design-hash-before 39.0, incremental-apply 61.3, validate-after-edit
26.9, design-hash-after 50.5, full-rebuild 53.4 ms; control p50 209.7 / 238.1 /
227.4 ms. The captain's back-to-back sweep re-ran the **main exe (`20f575e1`)**
on the same quiet host the same day and reproduced the frozen picture: p95
216.1 / 222.1 ms (p50 198.9 / 193.3), edit-type p50 208.1 / 197.2 p95 216.1 /
236.1, move p50 166.6 / 182.1 p95 217.4 / 207.2, control p50 232.4 / 225.3,
breakdown 42.7 / 58.4 / 35.8 / 44.8 (full-rebuild 49.6).

After, unified tree `7535473` (`bench … edits`, three quiet runs — the views
merge evidence run and the two sweep runs):

| line (ms) | views evidence run | sweep run 1 | sweep run 2 |
|---|---:|---:|---:|
| mixed p50 / p95 | 12.3 / **33.8** | 18.4 / **44.0** | 13.6 / **41.6** |
| edit-type p50 / p95 (9,542 affected) | 31.3 / **34.8** | 39.5 / **49.9** | 34.5 / **43.5** |
| move-instance p50 / p95 (1 affected) | 10.9 / **12.3** | 11.5 / **18.4** | 10.1 / **13.6** |
| full-rebuild control p50 | 214.4 | 224.5 | 232.5 |
| design | `35b6dcd368a4` | `35b6dcd368a4` | `35b6dcd368a4` |

Every run: design `35b6dcd368a4`, equals full rebuild: yes; first edit-type
affected 9,542 instances, first move-instance 1; applied 20. Honest range
across the three quiet runs: mixed p95 **33.8–44.0 ms** (p50 12.3–18.4),
edit-type p95 **34.8–49.9 ms** (p50 31.3–39.5), move-instance p95
**12.3–18.4 ms** (p50 10.1–11.5). Three more quiet runs on the graph branch
head `8d1ac00` (same code: the pass-4 clean retry block at the end of
`rq083-graph-2026-12-30.txt`; GPU quiet before and after; CPU 0–3 % before,
1–14 % after) agree: mixed p95 39.4 / 37.8 / 41.6 ms (p50 13.7 / 12.5 /
13.4), edit-type p95 40.1 / 41.8 / 43.6 ms (p50 34.0 / 33.6 / 33.7),
move-instance p95 13.7 / 12.5 / 13.4 ms (p50 11.3 / 10.3 / 11.7), control p50
233.1 / 228.6 / 235.9 ms — all inside the ranges above, so the six quiet
`edits` runs together keep mixed p95 33.8–44.0, edit-type p95 34.8–49.9 and
move p95 12.3–18.4. The earlier pass-4 runs in the same file (`8d1ac00`,
CPU 53–100 %) were load-limited: mixed p95 66.7 / 57.1 / 109.0 ms — recorded,
not used here.

**One `edit-type` line by line** (`bench … breakdown-session meet-partition
length 4800000`, unified tree; the graph branch's quiet pass-4 run at
`8d1ac00` on the same code path beside it):

| phase (ms) | sweep run 1 | sweep run 2 | graph pass 4 run 1 |
|---|---:|---:|---:|
| `Session.open` (one-time: graph + piece cache + building clone) | 58.1 | 77.3 | 64.7 |
| hash-before (session cached digest; no re-hash) | 0.0 | 0.0 | 0.0 |
| dependents-derived (visited 9,542; 19,084 dependency reads) | 1.6 | 1.4 | 0.9 |
| validate-records (edited types table whole + 9,542 instance records) | 0.6 | 0.9 | 0.9 |
| derive-instances (9,542 instances) | 4.3 | 6.5 | 5.3 |
| diff-encode (9,542 geometry rows encoded) | 13.7 | 14.6 | 12.8 |
| validate-delta | 2.9 | 2.5 | 1.3 |
| hash-after (cached buffer patched in place + one blake3) | 8.2 | 7.0 | 8.9 |
| budget + stale-check | 0.0 | 0.0 | 0.0 |
| install (differing rows moved into place, pieces updated) | 5.1 | 3.5 | 6.7 |
| session bookkeeping | 0.2 | 0.3 | 0.2 |
| **edit-type total** | **37.1** | **37.2** | **37.5** |
| move-instance total (1 instance; hash-after 8.5 / 10.2 / 9.3 spliced + blake3) | 10.5 | 12.6 | 11.7 |

All three: `fallback=no`; edit-type `affected 9542; changed ids 9542; new
design 35b6dcd368a4; record 357939064cd4 -> 35b6dcd368a4`; move `affected 1;
changed ids 1; new design 134e8923659b; record 35b6dcd368a4 -> 134e8923659b`.
(The graph pass-4 run 2 and its edits runs were taken while the host was busy:
run 2 totals 51.9 / 14.1 ms, recorded in `rq083-graph-2026-12-30.txt`.) The
remaining edit-type cost is the 9,542-row geometry encode (12.8–14.6 ms), the
blake3 over the 15.8 MB image (7–9 ms with the in-place patch), the row moves
on install (3.5–6.7 ms) and the derive (4.3–6.5 ms).

**The affected views** (`bench … views`, unified tree, four quiet runs — the
two `rq083-views-merged-2026-12-30.txt` runs and the two sweep runs):

| line (ms) | merged run 1 | merged run 2 | sweep run 1 | sweep run 2 |
|---|---:|---:|---:|---:|
| views-20 edit-type p50 / p95 (9,542 affected) | 12.1 / **16.1** | 11.2 / **14.4** | 12.5 / **14.7** | 10.5 / **13.6** |
| views-20 move-instance p50 / p95 (1 affected) | 0.8 / **1.2** | 0.8 / **2.4** | 0.7 / **2.7** | 0.6 / **2.5** |
| views-20 mixed p50 / p95 | 1.2 / 13.3 | 2.4 / 14.1 | 2.7 / 14.1 | 2.5 / 11.9 |
| `Session.apply` inside the views run: edit-type p50 / p95 | 36.2 / 45.8 | 36.5 / 42.3 | 36.9 / 46.7 | 36.0 / 46.7 |
| `Session.apply` inside the views run: move p50 / p95 | 11.0 / 13.9 | 10.9 / 15.3 | 11.0 / 13.3 | 10.8 / 12.8 |
| `Session.open` (one-time) | 67.0 | 78.8 | 59.0 | 56.3 |
| `ViewCache.build` (one-time, seven from-scratch views + facts cache) | 1407.1 | 1345.3 | 1448.6 | 1357.6 |

Every run: facts-equality yes (9,881 rows: 9,832 lean + 49 fallback, all equal
to `element_report` except the two geometry hashes); equality after the last
edit-type and after the last move-instance: `instance_views=yes
instance_list=yes type_schedule=yes takeoff=yes materials=yes openings=yes
spaces=yes all=yes`; `bench views-20 equality: all views equal from-scratch:
yes`; cached digest matches session digest: yes. One `edit-type` views
update: total 8.8 ms (one views-breakdown run on the views branch, `96e5bc9`,
`rq083-views-2026-12-30.txt`: classify 0.9, facts 2.9, instance rows 1.7,
takeoff 1.6, materials 1.4, spaces/openings/type schedule 0.0; about 0.3 µs
per lean fact row). The earlier views-branch
quiet runs before the merge (`rq083-views-2026-12-30.txt`, `96e5bc9`) read
the same: edit-type p50 8.8–10.5 / p95 11.6–14.9 ms, move p50 0.8–0.9 / p95
1.8–2.3 ms, `ViewCache.build` 1296–1435 ms.

The spine-10k full view-equality test was removed from the native suite at
`43592c4` (it was added at `382e1c9` with the views leg, one test; a worktree
experiment that split it into two tests still measured 22.9 s and 24.4 s at
CPU load 1 % in the dev test build and was not committed) because the
dev-build cost (ViewCache.build 10.4–11.4 s + one views_equal 10.8 s, ~22–24 s
a test) exceeds the default 30 s test timeout on a shared host; spine-10k view
equality is proven by `bench … views` on the release exe
(`examples/spine/rq083-views-merged-2026-12-30.txt`,
`examples/spine/rq083-sweep-2026-12-30.txt`: facts gate + all seven views
=yes after the last edit-type and last move-instance), and the suite keeps
view equality on office-archetype-families (build, edit-type ribbon width,
partition move, room move, controls, rebuild) plus the spine-10k
`element_facts` equality over all 9,881 rows. Measured in the dev test build
on spine-10k (2026-12-30, CPU load 0–1 %; worktree clock probe, not committed
as code — raw output in
`examples/spine/rq083-views-devbld-probe-2026-12-30.txt`): load 0.33 s;
`Session.open` 0.5 s; `ViewCache.build` 10.4 s (11.4 s in an earlier run);
`Session.apply` 0.9 s; `update` 0.03 s; `views_equal` 10.8 s; one from-scratch
view: `type_schedule`
1.89 s, `takeoff_schedule` 2.27 s, `instance_views` 1.88 s, `instance_list`
1.93 s, `materials_schedule` 1.80 s, `opening_schedule` 0.035 s,
`space_schedule` 0.089 s — so any spine-10k ViewCache check costs
`ViewCache.build` (10.4–11.4 s) plus at least one from-scratch view
(1.8–2.3 s) = ≥ 12 s, which does not fit the ≤ 5 s budget; the cheap
in-suite spine-10k check that does fit is the row-by-row `element_facts`
equality over all 9,881 rows (2.8 s dev).

**Targets vs measured** (unified tree, quiet runs, one host's recording):

- **Type edit ≤ 50 ms**: edit-type p95 **34.8 / 49.9 / 43.5 ms** (p50 31.3 /
  39.5 / 34.5) — met in all three quiet `edits` runs; the worst (sweep run 1)
  sits at the line (49.9 ms), not behind it. The graph-branch clean runs read
  40.1 / 41.8 / 43.6 ms; the views runs' `Session.apply`
  edit-type p50 36.0–36.9 / p95 42.3–46.7 ms agree.
- **10k-instance update ≤ 20 ms CPU: NOT met.** The edit-type total is p50
  **31.3–39.5 ms** (`bench edits`) / **37.1–37.5 ms** (breakdown-session) and
  p95 34.8–49.9 ms — about 1.6–2.5× the 20 ms budget. The line-by-line
  breakdown above shows where it goes: geometry encode ≈ 13–15 ms, blake3 over
  the 15.8 MB fingerprint ≈ 7–9 ms, row install ≈ 3.5–7 ms, derive ≈ 4–6.5 ms,
  records + delta validation ≈ 3.4–3.5 ms (unified-tree runs).
- **Wall edit → recompute → affected views ≤ 100 ms**: a move-instance of one
  wall is `Session.apply` p50 **10.1–11.5 ms**, p95 12.3–18.4 ms, and the
  affected views update is p95 **1.2–2.7 ms** (p50 0.6–0.8). An edit-type wall
  edit (9,542 instances) is apply p95 34.8–49.9 ms plus views update p95
  13.6–16.1 ms; the two legs measured separately in different runs, their p95
  sum at its worst is 49.9 + 16.1 = 66.0 ms — inside 100 ms.
- **Chief's reading — ≤ 100 ms p95 per edit**: mixed p95 **33.8 / 44.0 / 41.6
  ms** (p50 12.3 / 18.4 / 13.6) — headroom ≥ 56 % (1 − 44.0/100).
- The move-instance p95 ≤ 20 ms reading also holds: edit runs p95 12.3 / 18.4
  / 13.6 ms; the views runs' `Session.apply` move p95 12.8–15.3 ms.

**Boundaries stated plainly.**

- The 20 ms leg covers the seven family/schedule views
  (`instance_views`, `instance_list`, `type_schedule`, `takeoff_schedule`,
  `materials_schedule`, `opening_schedule`, `space_schedule`) and needs
  `Session.apply` first (the edit itself is tens of milliseconds, not 20 ms).
  `quantities.element_report(s)` on the changed rows (the per-row geometry
  mesh/volume hash: 0.025 ms per row × 9,542 rows ≈ 239 ms),
  `scene.build_scene` (≈ 1.07 s) and `render.render_building` (≈ 13.7 s) are
  the GPU/render side: measured floors, **not incrementally maintained** (the
  raw `views` evidence files were written by the exe before the bench text fix
  and show its old wording, "about 248 ms"; the product is 0.025 × 9,542 ≈
  239 ms).
- `edit-layer`, `edit-assembly` and `rename-building` stay on the stateless
  `scarpa.sdk.commit` path and drop the graph (it is rebuilt on the next
  `edit-type` / `move-instance`; `Session.open` one-time cost 56–79 ms in the
  quiet runs here).
- Adding or removing declarations (types, instances, materials, levels,
  openings, spaces) changes the table shape: `ViewCache.update` refuses it
  typed ("view cache stale") and a fresh `ViewCache.build` (≈ 1.3–1.4 s) is
  needed; same-shape edits to tables outside the Session edit vocabulary are
  not incremental either.
- The element record `src/record.blood` (`scarpa.record`) stays unwired
  (closed prototype, its cutover is its own step; the graph keys on declared
  type/instance ids). Schema 7 unchanged, no file-format change, the 13 design
  digests and the fixture pins unchanged. `scarpa.sdk.commit` remains the
  stateless path, unchanged; `Session.apply` and `undo`/`redo` route
  `edit-type`/`move-instance` (and their inverses) through the graph.

**RQ-007 — undo and redo by named edit.** `bench … undo`: 10 rounds of apply /
undo / redo / undo of one named edit (round 0 warm-up, rounds 1–9 timed);
**apply p50 187.6 ms, undo p50 183.6 ms, redo p50 180.6 ms**; every round
checked that undo restores the recorded base hash, redo the recorded result
hash, and the redo building equals the full `move_instance` rebuild. History
is in memory only. (An earlier run, commit 34277a0, recorded apply 251.4 /
undo 226.8 / redo 221.7 ms on the same host.)
**Follow-up (2026-12-30, merged RQ-083 tree `3ea4993`).** Those numbers are the
pre-graph record (main `20f575e1`): on the merged tree `bench … undo` routes
the move-instance / edit-type inverses through the dependency graph. Quiet
run of the same instrument (GPU quiet before and after; CPU load 4 % before /
0 % after): **apply p50 12.2 ms, undo p50 12.5 ms, redo p50 13.5 ms** (n = 9;
min–max apply 10.8–17.7, undo 9.6–13.5, redo 10.2–15.4); the same per-round
checks pass and an unknown-name undo is refused as a typed error record.
Evidence: `examples/spine/rq007-undo-followup-2026-12-30.txt` (the frozen
record above in `examples/spine/rq007-undo.txt` is unchanged).

**Before → after (fixed workloads, same host).** In-process p50: open 240.4 →
201.8 ms, move-wall 295.5 → 208.4 ms, edit-type 236.8 → 237.8 ms (unchanged);
process wall p50 (Stopwatch around `Process.Start`, includes start-up): open
331.2 → 322.6 ms, move-wall 1312.8 → 846.0 ms, edit-type 1236.7 → 892.4 ms.
Rows: `examples/spine/perf-spine-before.csv` / `perf-spine-after.csv`.


## Design-eval harness (RQ-182) — parallel and native

**One host's recording, not a benchmark claim**: Windows 11, AMD Ryzen 7
8845HS, NVIDIA GeForce RTX 4050 Laptop GPU (WARP for the golden captures),
**shared with other workers**; `gpu_use.ps1` was checked before and after
every timed run (`GPU QUIET - fine to take a timing number.`, exit 0; the
proof runs and the final gate run). Evidence record: [docs/design-eval/harness-speed.md](design-eval/harness-speed.md)
and `docs/design-eval/harness-speed/` (`gate-report-native.json`,
`gate-compare.txt`, `report-parallel-native.json`,
`report-reference-python.json`, `compare.txt`, `timing.txt`).

RQ-182 target: the full `scripts/design-eval.ps1` run (58 checks) in
**≤ 60 s**, from ≈ 510 s measured (cited from the measurement record:
eval-final4, out dir no longer on disk; not re-measured here). **Status: NOT
met** — **103.9 s** is the best and final number (the gate run at the code
head `a16e562`: 103 922 ms, 58/58 PASS, native evalkit 90 calls / 4 930 ms /
0 fallbacks, committed as `gate-report-native.json`); 108.0 s in W1's quiet
default run at the same schedule; the two proof runs at `a6e561c` 115.4 s
(native) / 116.9 s (reference-Python). Against ≈ 510 s that is **4.4–4.9×
faster**, but ≈ 44 s above the target at the best number (≈ 48 s at 108.0 s).

**What changed.** `scripts/design-eval.py` runs the independent subprocess
work through one bounded worker pool (`--jobs N`, default 8; `1` = the serial
harness) and overlaps the viewer long poles (the 40 WARP captures, the 13
scripted runs, the parity captures, the linework DLL bench and the RQ-171
frame bench) with the Phase 9 stages on a priority pool. The safe schedule
runs P10-03 perf and P10-13 pick quiet at t = 0 (an opt-in `--perf-overlap`
experiment that put the pick beside the scripted poles failed once at
16.727 ms p95 — not adopted; with the flag the focused scenarios are held
back until perf and pick finish); parity and RQ-171 run on the RTX thread
during the pool. Two
hangs found while measuring were fixed: a `dom_metrics` wait that outlived a
dead Edge process (now stops on `proc.poll()`, 120 s deadline, one retry on a
fresh profile) and a `--watchdog` Timer that kept the interpreter alive after
the report was written (now a daemon thread). The hot pixel kernels run in
the native Rust binary `tools/evalkit` (six subcommands, bit-identical to the
Pillow reference: `png-diff`, `highlight-count`, `palette-counts`,
`grey-indicator`, `text-ink`, `svg-colour-scan`) when `build/evalkit.exe`
(or `tools/evalkit/target/release/evalkit.exe`) exists; `--reference-python`
(PS: `-ReferencePython`) forces the pure-Python kernels. Every evalkit call is
`evalkit <sub> req.json resp.json`; on any error (nonzero exit, missing or
invalid JSON, or a response missing a required key) the harness prints one
warning and runs the Python kernel, so the native path cannot turn a passing
kernel into a failure. `report.json timing.evalkit` records calls, fallbacks
and ms. A `-Only` run records its selected ids in `header.only`; a full run's
report has no such key.

**Before → after (full run, same 58 checks).**

| Run | Commit | Pool | Checks | Wall |
| --- | --- | ---: | --- | ---: |
| baseline eval-final4 | 1147d48 (PR #26 head) | serial | 58/58 | ≈ 510 s (Phase 9 122 s, Viewer 380 s) — cited from the measurement record (eval-final4, out dir no longer on disk), not re-measured here |
| Chief post-merge quiet baseline | 20f575e1 (main) | serial | 59/59 incl. `-SensitivityProbe` | 594 s |
| W1 stage-by-stage pool | 20f575e + W1 branch | 12 | 58/58 | 254.7 s |
| W1 overlap attempt 1 | 20f575e + W1 branch | 12 | 56/58 — P10-03 failed under full CPU overlap (S1 p95 38.5 / S6 25.5 ms) | 195.3 s |
| W1 overlap attempt 2 | 20f575e + W1 branch | 12 | 58/58 | 166.4 s |
| W1 priority-pool overlap | 20f575e + W1 branch | 12 | 58/58 | 145.5 s |
| W1 priority-pool, tuned | 20f575e + W1 branch | 12 / 10 | 58/58 | 134.4 s / 125.6 s |
| W1 overlap schedule, pool 8 (before the safe schedule) | 20f575e + W1 branch | 8 | 58/58 | 110.9 s (110 871 ms) |
| W1 final default (safe schedule) | 20f575e + W1 branch (`216b66e`) | 8 | 58/58 | 108.0 s |
| **proof, native evalkit (default)** | **a6e561c** | 8 | **58/58** | **115.4 s** (115 386 ms; evalkit 90 calls, 5 413 ms, 0 fallbacks) |
| **proof, `--reference-python`** | **a6e561c** (same exe) | 8 | **58/58** | **116.9 s** (116 851 ms; evalkit calls 0) |
| gate at `e6dfe59` (earlier gate; TMPDIR only) | e6dfe59 | 8 | 58/58 | 115.2 s (115 170 ms; evalkit 90 calls, 5 339 ms) |
| **gate at the code head `a16e562` (final, committed)** | **a16e562** | 8 | **58/58** | **103.9 s** (103 922 ms; evalkit 90 calls, 4 930 ms, 0 fallbacks; `regen_mismatches []`, `goldens_changed []`, `waivers []`) |

The proof runs, W1's 108.0 s run and the gate run share the same schedule; the
104–117 s spread is run-to-run variance on the shared host (e.g. `dom_metrics`
18.9 s in the native proof run vs 16.1 s in w1-safe-j8 vs 20.2 s in the gate
run; `viewer_captures` 85.7 vs 75.5 vs 76.2 s). Both proof runs and the gate
run: 0 `python.exe` left after exit. The gate run is the final one: it ran at
`a16e562`, the code head (the docs/evidence commit after it changes no script
or viewer file). Its per-section `timing.sections` (ms): viewer_captures
76 222; viewer_scripted 46 940; viewer_linework 43 271; pdf_parity 23 034;
dom_metrics 20 172; viewer_parity 14 377; viewer_rq171 12 974; regen 9 325;
captures 9 643; viewer_perf 9 099; a3 5 933; viewer_pick 5 773;
viewer_analysis 5 291; viewer_cli 3 838; pdf 2 988; viewer_controls 2 934;
pdf_vector 1 079; hatch 926; ad 525; stress 346; contrast 276; pagination 263;
titleblock 72; greyscale 61; extlines 27; storey 24; bands 20; cross 13;
fidelity 8; wall 103 922.

Per-section `timing.sections` of the two proof runs (ms; sections overlap in
time — backgrounded stages run while others execute — so they do not add up
to the wall): viewer_captures 85 703 native / 83 461 reference; viewer_scripted
46 095 / 49 222; viewer_linework 45 289 / 49 066; pdf_parity 25 428 / 27 194;
dom_metrics 18 889 / 14 286; viewer_parity 17 481 / 15 554; viewer_rq171
13 026 / 12 715; a3 12 634 / 8 716; regen 12 527 / 14 786; viewer_perf 9 090
/ 9 137; captures 8 675 / 8 446; viewer_pick 6 233 / 6 194; **viewer_analysis
5 946 / 10 363**; viewer_cli 4 498 / 3 898; viewer_controls 3 226 / 3 019;
pdf 1 989 / 4 570; pdf_vector 1 407 / 1 090; hatch 1 021 / 897; ad 573 / 535;
contrast 250 / 521; pagination 241 / 223; stress 212 / 250; titleblock 66 /
80; greyscale 55 / 54; bands 34 / 16; extlines 33 / 23; storey 28 / 9;
fidelity 12 / 10; cross 10 / 8; wall 115 386 / 116 851.

**What was parallelised** (all through the one pool, results collected by
index so the report order is unchanged): the 145 CLI regenerations (renders,
sheets, schedules, PDFs), the Edge DOM metrics and the sheet captures (each
capture its own Edge profile dir), the PDF rasters, the stress regen, the AD
detail captures, the 40 WARP state captures (run1/run2), the 21 CLI cases,
the 13 scripted P10-15 runs, the 5 GPU parity captures, the 3 GPU perf
captures, the 3 controls; the viewer long poles run in background jobs on a
priority pool while the Phase 9 stages execute.

**What is native** (`tools/evalkit`, W2; Python in-process vs evalkit
subprocess wall min/med/max, indicative on the same shared host — see
[tools/evalkit/README.md](../tools/evalkit/README.md)):

| Kernel | Python ms | evalkit ms |
| --- | ---: | --- |
| `highlight-count` S1 vs S5 1600×1000 (P10-05) | 4 400.9 | 38.2 / 42.6 / 50.5 |
| `grey-indicator` S5 1600×1000 + grey PNG (P10-10) | 587.0 | 35.6 / 37.4 / 50.9 |
| `palette-counts` S1 / S8 (P10-04) | 175.2 / 187.6 | 35.5–46.4 / 69.0–85.4 |
| `svg-colour-scan` all committed SVGs (EV-C/CO-2) | 291.7 | 120.3 / 126.2 / 131.5 |
| `png-diff` 1600×1000 / 2245×1587 / 3200×2000 (P10-09, P10-04 parity, P10-06, P9-12, P10-14) | 45.9 / 81.1 / 171.4 | 39.2–61.0 / 52.1–66.8 / 86.1–112.6 |
| `text-ink` S1 1600×1000 (P10-01, P10-07) | 16.1 | 17.1 / 22.1 / 22.2 |

`text-ink` and `png-diff` are near parity per call; they pay off mainly on
the 3200×2000 DPR-2 pair. `pdf-vector-equality` is not ported.

**Equality proof** (same commit `a6e561c`, same exe and DLL, same pool; the
two proof runs above). `scripts/eval-report-compare.py` masks ONLY declared
timing keys and timing figures inside the check rows' `observed` / `evidence`
strings (and the report.md timing columns); `id`, `requirement`, `expected`,
`tolerance` and `result` are compared literally, so a changed threshold
(e.g. 16.7 → 17.5 ms in P10-03/P10-13 expected or tolerance) would be a
DIFF. Result: **58 of 58 check rows equal** (54 equal, 4 timing-only:
P10-03, P10-12, P10-13, P10-15 — only timing figures differ), 0 DIFF in the
checks, `report.md` 161 vs 161 lines with 24 timing-only lines, 0 DIFF.
**Outside the check rows the only differences are the two RQ-171 artefact
`met` booleans** (5M p95 26.2 vs 45.6 ms → `met` true vs false; 10k
first-frame 1135.6 vs 736.7 ms → false vs true): RQ-171 is a recorded
artefact, not a pass/fail check, and its `met` is derived from a timing
measurement on a shared host — the default comparison reports them as
non-timing differences (RESULT: DIFFERENT, 2 differences, exit 1, the truth);
with `--ignore-rq171-artefact-met` (only those two booleans masked) the same
comparison reports EQUAL, 0 non-timing differences, exit 0 (both outputs in
`docs/design-eval/harness-speed/compare.txt`). The P10-03 and P10-13
observed strings are clause-free in both runs (both ran quiet at t = 0).
Two-run proofs hold in both: P9-14 145/145, P10-09 0 differences and 17
goldens 0 problems, P10-15 byte-identical True. Comparator self-test: 31
assertions, 0 failed (17 on the committed report, which has no `report.md`) —
including threshold changes in expected/tolerance/requirement → DIFFERENT,
a flipped RQ-171 `met` → DIFFERENT unless the flag, `pick_latency_frames_max`
compared exactly. Against the gate report (full native run at the code head
`a16e562`, 58/58 PASS, 103.9 s, committed as `gate-report-native.json`) with
`--ignore-header --ignore-rq171-artefact-met` (header fields and RQ-171
`met` only — never a check field): 58/58 rows (54 equal, 4 timing-only),
0 DIFF, 3 fields masked by the options (header/commit, header/blood_version,
RQ-171 1M `met`), exit 0 (`docs/design-eval/harness-speed/gate-compare.txt`).
The earlier gate at `e6dfe59` (115.2 s) compared the same way (244 timing-only
fields, the `met` flip on 5M p95).

**`-Only` spot runs** (commit `c4423a2`, pool 12, inline path, GPU quiet;
native vs `--reference-python`):

| `-Only` ids | native wall | evalkit | reference-Python wall | comparator |
| --- | ---: | --- | ---: | --- |
| P9-14, CO-2, P9-12 | 25 073 ms | 16 calls, 1 579 ms, 0 fallbacks | 22 683 ms | 3/3 rows equal, 31 timing-only, 0 DIFF |
| P10-14, P10-05, P10-09, P10-10 | 57 021 ms | 69 calls, 4 091 ms, 0 fallbacks | 61 677 ms | 4/4 rows equal, 127 timing-only, 0 DIFF |

(viewer_analysis on the P10 pair: 6 660 ms native vs 13 770 ms Python.)

**The gap to 60 s.** The wall is now set by the longest overlapped poles,
not by the Python kernels: `viewer_captures` (40 WARP captures, 75–86 s
spread over the run), `viewer_scripted` 46–49 s, `viewer_linework` 43–49 s,
`pdf_parity` 23–27 s; then `dom_metrics` 10–20 s and the analysis tail
(5.3 s native / 10.4 s reference-Python — the native kernels saved 4.4 s
there, mostly hidden under the background poles). An arithmetic estimate of
the remaining floor of this schedule (regen ~9–12.5 s plus the longest
overlapped poles) is ≈ 70–72 s — above 60 s; it is an estimate, not a
measurement. Next levers (none done here): port `pdf-vector-equality` / cut
`pdf_parity`; split or shrink `dom_metrics`; trim the 40 WARP captures and
13 scripted runs; move more of the P10-01..12 analysis into native code; and
reconsider the quiet-perf head of the schedule.
