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
