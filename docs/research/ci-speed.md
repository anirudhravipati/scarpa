# CI speed research — how to make the GitHub Actions gate as fast as practical

Status: research report + ranked recommendations (2027-01-01). Not a contract.
Owner goal: keep the full four-target gate honest (no skipped checks, no weakened
assertions) while minimising wall-clock time and wasted runner minutes.

## 1. What the CI does today

`.github/workflows/ci.yml` runs one job per target on every push to `main`, every PR and
manual dispatch:

| Target | Runner | Standard private-repo hardware* | Gate | Packaging |
|---|---|---|---|---|
| `windows-x64` | `windows-latest` | 2 vCPU, 8 GB RAM, 14 GB SSD | `cargo xtask ci` | zip + native setup |
| `macos-arm64` | `macos-15` | 3 cores (M1), 7 GB RAM, 14 GB SSD | `cargo xtask ci` | DMG/app + setup helper |
| `linux-x64` | `ubuntu-24.04` | 2 vCPU, 8 GB RAM, 14 GB SSD | `cargo xtask ci` | tar.gz/deb + setup |
| `linux-arm64` | `ubuntu-24.04-arm` | 2 vCPU, 8 GB RAM, 14 GB SSD | `cargo xtask ci` | tar.gz/deb/AppImage + setup |

\* GitHub-hosted standard runners are twice as large in public repositories (Linux/Windows
4 vCPU, 16 GB RAM); public macOS arm64 is 4 cores/14 GB. Caches: **10 GB per repository**,
entries unused for 7 days are evicted
([runner specs](https://docs.github.com/en/actions/reference/runners/github-hosted-runners),
[cache reference](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching)).

`cargo xtask ci` currently runs, on a clean runner:

1. `version check`; Blood check + 109 native tests (~0.3–0.4 min).
2. Prebuild test helper binaries: Blood core + release `scarpa-sense` + release `scarpa-relay`.
3. `cargo test` **for each of 10 crates under `loop/`** (default **debug** profile).
4. Full `cargo build --release` for all 10 crates into `build/` (`scarpa-loop`,
   `scarpa-ui`, `scarpa-speech`, `scarpa-bridge`, `scarpa-relay`, `scarpa-agent`,
   `scarpa-update`, `scarpa-install`/`scarpa-uninstall`, `scarpa-sense`, …).
5. Eval harness (`scarpa-eval`, 9 scenarios/106 steps) and `--version` smoke for 7 shipped
   binaries.

Then `ci.yml` runs `cargo xtask package --skip-build` and `cargo xtask setup --skip-build`
(reusing the release build) and uploads artifacts.

### Measured baselines (recent runs)

| Run / state | Windows | macOS | Linux x64 | Linux arm64 | Notes |
|---|---:|---:|---:|---:|---|
| `53168895117` (all crates separate target dirs; failed at `loop/install` tests) | 16.2 min | 4.6 min | 9.8 min | 8.3 min | Gate-only timings; failing early stops before release build/package |
| `53174923022` (before shared target; cancelled mid-run) | ~>25 min | — | — | — | Full-crate release builds plus debug tests; Windows ran >25 min |
| `53167543942` (shared not yet; Windows gate >38 min cancelled) | >38 min | — | — | — | Shows worst-case clean-build cost on 2 vCPU |
| `53180307107` (`eb4d667`, shared `CARGO_TARGET_DIR` + Linux SDK cleanup) | in progress | **6.9 min complete** (gate 6.3 + package 0.1 + setup 0.2) | in progress | in progress | Shared target cut macOS full job to <7 min |

Earlier full-gate wall times before shared target: Windows ~25–30+ min, macOS ~10 min,
Linux (~14 min), Linux arm64 (~14–16 min) for the gate alone when tests pass.

### Why it is slow — root causes

1. **Ten independent Cargo crates, ten lockfiles, ten target dirs.** `loop/sense`, `eval`,
   `trace`, `ui`, `relay`, `agent`, `speech`, `bridge`, `update`, `install` each have their
   own `Cargo.lock`. Without a shared `CARGO_TARGET_DIR`, every shared dependency
   (`serde`, `tokio`, `rustls`, `ring`, `zip`, `syn`, `serde_json`, …) is compiled **once
   per crate**. Across the ten lockfiles there are **1,528 dependency entries** but only
   **751 unique (name, version)** pairs — roughly **2× duplicate compilation** before
   counting feature variations. Heavy crates: `ui` 634 deps (gpui/wgpu/font stack),
   `update` 137, `relay` 136, `bridge` 133, `speech` 132, `agent` 126, `trace` 91,
   `sense` 75, `install` 52, `eval` 12. The 66 multi-version names include `syn` (4
   versions), `rustls` (3), `rand` (3), `windows-sys` (3), `thiserror` (3), `getrandom` (3).
2. **Every crate is built twice on CI:** debug for `cargo test`, then release for
   `xtask build`/eval/version/package/setup. For `ui` this means compiling gpui/wgpu
   dependencies + the crate in two profiles; for the others it is duplicated lib/bin
   compilation in two profiles.
3. **No persistent cache:** every run downloads the crates registry, Blood compiler archive,
   and compiles every dependency from zero. GitHub's 10 GB cache budget is unused.
4. **14 GB runner SSD:** the first shared-`CARGO_TARGET_DIR` experiment filled the Linux
   runner during `loop/ui` release because the shared directory held **both** debug and
   release trees (local shared equivalents: debug 7.35 GB + release 2.48 GB, before
   Cargo's incremental/test artifacts; plus preinstalled SDKs). Mitigated temporarily by
   freeing unused Linux SDKs in `setup-scarpa`; the durable fix is release-only tests (1).
5. **Private-repo hardware:** standard runners have half the vCPU/RAM of public-repo
   runners (2 vCPU/8 GB Linux/Windows; 3-core M1/7 GB macOS arm64).
6. **No concurrency cancellation / docs filtering:** every push queues a full 4-OS matrix
   (earlier pushes piled up; many had to be cancelled manually), and docs-only changes
   still run everything.
7. **Release-only profile overhead:** `loop/ui` and `loop/install` set
   `lto = "thin"`, `codegen-units = 1` in `[profile.release]`; this makes their release
   build (and any release-profile test link) slower than a plain release build. It is not
   yet measured separately.

## 2. Options evaluated

### A. Release-profile tests on CI (single profile, huge win)

Run `cargo test --release` on CI instead of debug tests, after/around the release build so
both share `target/release` dependencies. The CI gate already needs release binaries for
eval/version/package/setup, so the debug profile becomes pure overhead.

- Saves the entire debug-profile dependency/crate compilation (roughly half of all Rust
  compilation; dependencies dominate).
- Makes shared `CARGO_TARGET_DIR` disk-fit (release target 2.48 GB local, far under 14 GB;
  debug+release does not fit Linux 14 GB with workspace/SDKs).
- Caveats: release profile tests compile `ui`/`install` with thin LTO + codegen-units=1
  (measure; may need a CI profile override or profile tweak), and tests must be verified
  under release (`debug_assertions` off, overflow checks off) — run the full suite once
  locally/CI before enabling. CI-only option (`--release-tests` / env), local dev keeps
  fast incremental debug.
- Expected first-run saving: **~35–50%** of gate compile time (biggest single lever).

### B. Shared `CARGO_TARGET_DIR` per job (in progress — keep, with disk control)

One target dir per job for all 10 crates; `xtask` already honours `CARGO_TARGET_DIR` when
locating release binaries. Dedups identical `name+version+features` dependencies across
crates (~1,528 → ~751 dependency entries before feature variants).

- Already set in `ci.yml`/`release.yml` (`github.workspace/.cargo-target`,
  `CARGO_INCREMENTAL=0`) and proved on macOS: full job **6.9 min** (gate 6.3).
- Requires A (or `cargo clean` between profiles) to avoid Linux 14 GB disk exhaustion.
- Also cuts disk vs ten separate target dirs.

### C. Persistent dependency cache (`Swatinem/rust-cache@v2` or `actions/cache@v4`)

Measured public references: rust-cache cut a Rust workspace Ubuntu test job **7.4 → 3.9
min** and Windows **18.6 → 12.6 min** ([devtalan](https://devtalan.com/blog/rust-github-actions-cache));
a 13-member workspace debug build went 62.0 s → **28.4 s** with target/-directory caching
(restore 14.8 s), while sccache-backed caches reached 35–40 s and were slower on first run
([runners.io measurement](https://www.runners.io/blog/sccache-github-actions-measured)).
[rust-cache](https://github.com/Swatinem/rust-cache) keys on rustc version, Cargo.lock
contents, manifest metadata and env; caches dependencies (not workspace crates), prunes
files older than a week and incremental dirs, and supports multiple workspaces via
`workspaces: | $workspace -> $target` lines (key hashes every listed workspace lockfile).

Design for Scarpa:
- Put `Swatinem/rust-cache@v2` after the toolchain setup, before `xtask ci`.
- Because `loop/` is 10 independent crates sharing one `CARGO_TARGET_DIR`, configure the
  ten workspaces (`loop/ui`, `loop/agent`, …, `loop/install`) mapping to
  `../../.cargo-target` (the job's shared dir); verify the action's save phase handles the
  repeated target path; alternative is one `actions/cache@v4` step on
  `github.workspace/.cargo-target` with key
  `${{ runner.os }}-${{ matrix.target }}-${{ hashFiles('loop/*/Cargo.lock', 'tools/xtask/Cargo.lock', '.github/actions/setup-scarpa/action.yml') }}`,
  `restore-keys` prefix fallback, and deleting workspace crate artifacts before save to
  cut size.
- Budget: 10 GB repository cache limit. A shared **release-only** target is ~2.5 GB on
  Windows local; Linux/macOS similar; caching all four targets plus Cargo registry could
  exceed 10 GB and trigger LRU eviction. Priority order if capped: **Windows** (slowest
  job) → **linux-x64**/**linux-arm64** → macOS (already <7 min). Prune manually
  (`gh cache delete`) or let LRU handle after lockfile changes; add cache keys including
  target triple so caches never cross OS.
- Also cache the pinned Blood 0.0.23 archive (~tens of MB) inside the setup action keyed
  by `archive + sha256`; saves download+extract on every job (small, 5–15 s).
- Invalidation: cache key depends on all 10 lockfiles + `setup-scarpa` action; lockfile
  changes rebuild only changed deps via fallback `restore-keys` (rust-cache's cargo-metadata
  hash handles partial dependency changes well).
- Expected warm-run saving: **40–60%** of gate time after first run; first run pays
  upload (~one-time).

### D. sccache (optional, not first choice)

sccache (GitHub-Actions backend or saved directory) helps across branches and when target
caches miss/evict, but measured numbers show target-dir caching is faster for a single
workspace/run (28.4 s vs 35–40 s) and the first sccache run is slower (88–98 s vs 62 s)
([runners.io](https://www.runners.io/blog/sccache-github-actions-measured)). It also
consumes part of the same 10 GB cache budget and needs `RUSTC_WRAPPER`/server setup on
Windows. Keep as a fallback if target cache misses dominate (e.g., lockfile churn); not
recommended initially.

### E. Concurrency, path filters, and setup savings (cheap wins)

- `ci.yml`: `concurrency: { group: ci-${{ github.ref }}, cancel-in-progress: true }` —
  stops stale pushes from burning 4-runner matrices.
- `paths-ignore` on `push` for docs-only changes (`docs/**`, `*.md`), while release tags
  still run the full gate through `release.yml` (keep `pull_request` unfiltered or
  path-aware as needed).
- Linux setup `apt-get install` ~30–60 s; keep `--no-install-recommends`, consider a
  pinned minimal package list/apt cache; Blood archive cache; skip `apt-get update` only if
  runner image freshness allows (risky, not first).
- Windows/macOS setup is already ~6–10 s; NSIS no longer installed.

### F. `cargo-nextest` (modest)

Nextest runs test binaries in parallel and avoids Cargo's per-binary overhead; CI test
execution is maybe 1–3 min of the total, compile dominates. It also gives per-test
timeouts/retries and clearer output. Add after A–C if desired (needs installing the
`cargo-nextest` binary, ~5–10 s cached); expected saving small (<10%) until compile is
cached, then relatively more visible.

### G. Cargo workspace consolidation (Phase 2, structural win)

Turn `loop/` into one Cargo workspace (virtual manifest) with a single `Cargo.lock` and
target dir, and align exact-pinned shared deps where compatible:
- Unifies dependency resolution: currently 66 names have 2–4 versions across lockfiles
  (`syn` 4, `rustls` 3, `windows-sys` 3, `rand` 3, `thiserror` 3, …); a shared lockfile
  resolves compatible requirements once (exact incompatible pins like
  `rustls =0.23.46` vs `=0.23.48`/`=0.23.49` must be aligned to one version where APIs
  allow — relay 0.23.46 vs agent/speech 0.23.48 vs update 0.23.49; ring is shared).
- Enables `cargo test --workspace --release`, `cargo build --release --workspace` single
  invocation (better cargo scheduling across crates), `cargo nextest --workspace`,
  simpler `rust-cache` (`workspaces: "loop -> ../.cargo-target"`), simpler xtask path
  handling.
- Trade-offs: touches every crate manifest/lockfile, high oracle/test impact; do only
  after A–C are measured; stage behind a dedicated branch with full gate verification.
- Expected extra saving beyond shared target: eliminate remaining duplicate-version
  compiles (largest: `syn`/proc-macro stack, `rustls`/`ring` versions, `rand`,
  `windows-sys`); measure exact compile units before committing.

### H. Profile / link tuning

`loop/ui` and `loop/install` use `[profile.release] lto = "thin"`, `codegen-units = 1`.
This likely adds several minutes on 2-vCPU runners for one crate each. Options to measure:
- Benchmark ui/install release build with `CARGO_PROFILE_RELEASE_LTO=off`,
  `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16` vs current; check binary size/startup impact.
- If LTO's benefit is small (15 MB binary; startup measured ~350–500 ms), drop LTO/cgu=1
  from release or keep it only for tagged release builds (`release.yml`) while PR CI uses
  a faster profile; avoid compiling two profiles in one job.
- For local debug development: `CARGO_PROFILE_DEV_DEBUG=0`/`CARGO_PROFILE_TEST_DEBUG=0`
  reduces target size/link time on 14 GB disks (not for CI release tests).
- Windows Defender: excluding `CARGO_TARGET_DIR`/temp from real-time scanning can speed
  rustc I/O on `windows-latest`; test effect, no-op fallback if policy denies.

### I. Runner capacity and job topology

- **Repo visibility:** making the repository public changes Linux/Windows standard runners
  from 2 vCPU/8 GB to **4 vCPU/16 GB** (and macOS arm64 to 4 cores/14 GB) at no cost —
  roughly 1.5–2× faster compile for free. Product is open-source; decide when ready.
- **Larger hosted runners** (paid, 4–16 vCPU) or `ubuntu-24.04-arm` alternatives: cost vs
  minutes trade-off; private repo arm64 is slowest per core.
- **Split jobs:** on 2-vCPU runners, splitting UI tests from non-UI crates (or Blood from
  Rust) gives more aggregate vCPU in parallel and can lower wall time, at the cost of more
  billed minutes, extra checkouts/artifact passing, and duplicated setup; packaging needs
  all release binaries so a separate build job would have to upload artifacts to a
  packaging job. Only worth it if wall-clock matters more than billed minutes and after
  caching is exhausted.
- **Release workflow duplication:** the Release workflow currently reruns the full gate
  on `ubuntu-24.04` plus package jobs; with cache + release tests it is much cheaper. Keep
  the independent gate for tag integrity, but ensure it restores the default-branch cache
  (cache scoping) and uses `--release-tests`; alternatively require the tag commit to be
  an already-green `main` commit (policy change, not needed if gate is fast).

## 3. Recommended plan (ranked by impact / effort)

| Rank | Change | Effort | Expected effect | Risk |
|---|---|---|---|---|
| 1 | Release-profile tests on CI (`cargo xtask ci --release-tests`) with shared `CARGO_TARGET_DIR` and `CARGO_INCREMENTAL=0`; full suite verified in release | Medium | **-35–50%** cold gate; makes shared target fit 14 GB Linux disks | Low–medium (release test behavior; measure ui/install LTO) |
| 2 | `ci.yml` concurrency cancel-in-progress + docs-only `paths-ignore` | Small | Stops stale-run waste; docs pushes free | Low |
| 3 | Persistent dependency cache (`rust-cache@v2` multi-workspace → shared target, or actions/cache on `.cargo-target`) + Blood archive cache; monitor 10 GB budget and prune | Medium | **-40–60%** warm gate (Windows most; target 3–6 min) | Medium (cache size/10 GB eviction; action config) |
| 4 | Free unused runner SDKs on Linux (already added) + ensure shared target stays release-only; measure disk headroom | Done/verify | Prevents ENOSPC on 14 GB SSD | Low |
| 5 | Measure/remove or CI-override `lto="thin"` + `codegen-units=1` for ui/install; Windows Defender exclusion; nextest | Small–medium | 1–3 min per job; faster test run | Low–medium (binary perf/size check) |
| 6 | Cargo workspace consolidation + dependency pin alignment | Large | Extra cross-crate dedup; simpler cache/nextest; Phase 2 | Medium–high (lockfile/test churn) |
| 7 | Repo public / paid larger runners / split jobs | Policy/cost | Up to ~2× CPU free if public | Decision, not technical |

Target end state (hypothesis to validate): cold gate **Windows ~8–12 min, Linux x64 ~5–7
min, Linux arm64 ~6–9 min, macOS ~4–5 min**; warm-cache gate **Windows ~4–6 min, Linux
~3–4 min, arm64 ~4–5 min, macOS ~2–3 min**. Measure every change on the next CI run and
record actual times above.

## 4. Measurement checklist / experiments

1. Land A (release tests + shared target + concurrency/docs filters) and record per-step
   durations for all four jobs (cold cache) from Actions job JSON.
2. Add rust-cache; record cache restore/save sizes and times, warm job durations, and
   `gh cache list` total size against the 10 GB budget. Tune `cache-targets`/priorities if
   over budget.
3. Benchmark ui/install release builds with/without LTO/cgu1 locally (cold target dir)
   and check binary size + `--smoke` timings; choose profile policy.
4. Optional: compare `cargo nextest --release` vs `cargo test --release` on one runner.
5. Phase 2: evaluate workspace consolidation with a dependency duplicate report before
   editing manifests.

## References

- GitHub-hosted runner hardware: https://docs.github.com/en/actions/reference/runners/github-hosted-runners
- GitHub Actions dependency caching (10 GB/7-day): https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching
- `Swatinem/rust-cache` (workspaces input, pruning, keying): https://github.com/Swatinem/rust-cache
- Runners.io measured sccache vs target cache: https://www.runners.io/blog/sccache-github-actions-measured
- devtalan rust-cache sizes/eviction and job timings: https://devtalan.com/blog/rust-github-actions-cache
- compiler.dev / Mulchie Rust GitHub Actions guides: https://compiler.dev/guides/speed-up-rust-cargo-github-actions , https://mulchie.com/guides/rust-builds-in-github-actions
