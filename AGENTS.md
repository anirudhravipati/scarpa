# Agent notes for this repository

Scarpa is the **paper ↔ computable 2D plan loop** — a Blood-language plan authority with Rust
vectors, native UI, sensors, agents, speech, local relay, bridge, updater and installer.
[README.md](README.md) states the philosophy and what is built; [BUILD.md](BUILD.md) gives the
exact build/test/package commands. `main` (GitHub `anirudhravipati/scarpa`, default branch) is this
product. The earlier building-model/BIM core is archived on `archive/building-model-main`; legacy
files still in the tree (`src/`, `viewer/`, `tests/`, `package.blood`, old `examples/*` fixtures,
`docs/design-eval/`, old phase docs) are **not** part of the paper-loop build — do not extend them
unless a task explicitly asks.

## Read first

- **[docs/north-star.md](docs/north-star.md)** before any decision the task does not force — what
  an output claims, defaults that could overstate knowledge, user-visible vocabulary, boundaries.
- **Contracts:** [docs/paper-loop/README.md](docs/paper-loop/README.md) is the index. Relevant
  ones: `schema10-modelspace-sheets.md`, `curves-slice.md`, `agent-sdk.md`, `speech.md`, `relay.md`,
  `phone-interface.md`, `phase2-bridge.md`, `install-update.md`, `versioning.md`, `installer.md`,
  `start-state.md`, `team-process.md`, `decisions.md`.
- **Build reports:** `docs/research/*-build.md` record measured results, evidence and honest
  deferred lists for each slice (`install-build`, `installer-build`, `update-build`, `ui0-build`,
  `relay-phone-build`, `phase2-bridge-build`, `agent-sdk-build`, `speech`).
- **Product/design truth:** `PRODUCT.md`, `DESIGN.md` (Tokyonight dark, Catppuccin light tokens).

## Non-negotiable architecture rules

- **Blood is the plan authority** (`loop/src/*.blood`, `loop/tests/`): plan model, exact geometry,
  command catalog/registry, register, SCMB plan file (currently schema 10; schema 8/9 migrate),
  SVG/report/render, Blood tests. Rust owns OS/pixels/sensors/agents/speech/relay/bridge/update/
  install/eval. **No Python in the product loop**; no web/JS stack beyond the embedded minimal phone
  page served by the relay.
- **The sensor measures, the kernel computes, the agent names.** Never let an LLM vision or
  arithmetic supply coordinates, lengths, intersections, diffs or any number the kernel can
  compute. Measured values carry residuals/calibration provenance.
- **Agent proposes, architect confirms.** Agent output stays `PROPOSED` until accepted; no silent
  commit; preview ≠ commit. `read:false` / `preview:false` permissions must never leak plan data
  or hashes; agent/work products are audited.
- **Honesty register is binding:** `FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed`. Never
  silently drop or fake unsupported content — open it into the Error Inbox with typed refusal.
  `PROPOSED` never prints on an issued sheet. Missing capabilities say so; reports state what was
  not executed.
- **Command parity:** every human app operation should be a registered command the agent can call
  with the same permissions/audit semantics. Preview/commit, actor, typed errors.
- **Local-first, open-source, no cloud by default:** no telemetry, no silent downloads; speech
  models/engines are user-chosen and downloaded with SHA-256 verification; updater checks only when
  the user asks (no network at launch); open-source dependencies/fonts only (no paid DWG library;
  DXF exchange, DWG deferred).
- **Formats are versioned independently:** `.scarpa` SCMB schema 10, `scarpa.sensed/1`,
  `scarpa.agent/1`, `scarpa.settings/1`, `scarpa.phone/1`,
  `scarpa.phone.audio/1`, `scarpa.update/1`, `scarpa.update.state/1`, `scarpa.update.boot-ok/1`,
  `scarpa.install/1`, `scarpa.gallery/1`. Product version is `VERSION` only.

## Build, test, gate

Toolchain: **Blood 0.0.23** (release archive pinned with SHA-256 per platform in
`.github/actions/setup-scarpa/action.yml`), **Rust 1.101.0**, LLVM/Clang, plus Linux gpui system
packages + `xvfb` on Linux runners. Windows dev shells: `. .\scripts\env.ps1` (puts Blood/LLVM/cargo
on PATH; keeps caches under `C:\Users\ravip\River Pilot\.scarpa-cache`, including
`CARGO_TARGET_DIR` — use it, don't create stray crate-local `target/` dirs).

```sh
cargo xtask ci        # FULL GATE: version check + Blood check/test + all Rust crates + eval + version smoke
cargo xtask build     # blood build scarpa-loop + release builds into build/
cargo xtask package   # platform packages into dist/
cargo xtask setup     # native Rust self-extracting installer into dist/
cargo xtask version   # show | check [--tag] | bump major|minor|patch|pre <alpha|beta|rc>
cargo xtask release-notes --version X --out FILE
```

- Gate components: Blood `check --all-errors` + native test suite; `cargo test` for `sense`,
  `eval`, `trace`, `ui`, `relay`, `agent`, `speech`, `bridge`, `update`, `install`; `scarpa-eval`
  harness (9 scenarios / 106 steps); version smoke on all 7 shipped binaries. Run the full gate
  before claiming done; run targeted crate tests while iterating (source `scripts/env.ps1` on
  Windows so `CARGO_TARGET_DIR` is shared).
- Default tests must stay bounded and offline-friendly: mocks for agent providers, ASR/TTS engines,
  local loopback HTTP/WS fixtures; no real model downloads, no real network, no external phone.
- Platform matrix: `windows-x64`, `macos-arm64`, `linux-x64`, `linux-arm64` (GitHub runners
  `windows-latest`, `macos-15`, `ubuntu-24.04`, `ubuntu-24.04-arm`). macOS/Linux runtime cannot be
  executed on a Windows host — say so honestly; keep platform paths/exe discovery via
  `std::env::consts::EXE_SUFFIX` and the platform helpers.
- Shipped binary version contract: `<name> <version> (<target-triple>)` from root `VERSION` for
  `scarpa-ui`, `scarpa-loop`, `scarpa-speech`, `scarpa-bridge`, `scarpa-relay`, `scarpa-agent`,
  `scarpa-update`.

## Frozen oracle and testing process

The test oracle is frozen against the agent that writes the code: a change that touches product
code may not change, delete, loosen or re-pin a check, golden, budget, tolerance or expectation in
the same diff; workers may add checks and scenarios. Any change to an existing oracle is its own
reviewed change by someone other than the author, and loosening a threshold is forbidden.

- Run `python scripts/oracle-guard.py --base origin/main --head HEAD` before pushing (exit 0
  CLEAN, 1 FLAGGED, 2 error).
- Oracle set includes `loop/**/tests/**` and `loop/eval/**` (except README) plus the legacy oracle
  paths in `docs/testing/oracle-guard.md`.
- **Testing: tests are authored by an independent test/property pod** separate from the
  implementer; property-based tests are required for every slice; implementer tests are not a
  substitute. Report bugs without fixing them in the pod; implementers fix and add regression
  tests; do not weaken assertions to pass.
- **Oracle-change procedure:** put modified existing oracle files in their own commit (no product
  files in that diff), with a commit message line starting `Oracle-change:` naming the
  check/requirement and the reason. Push the product commit first so the guard range for the oracle
  commit is oracle-only. New test files (pure additions) are allowed with product code. Never edit
  existing tests to make a failing behavior pass.
- Routine independent code reviews are required every slice (`docs/paper-loop/reviews/`); the
  manager gates on actual build/test runs regardless of which model an agent used.

## Versioning, release, keys

- Root `VERSION` is the single product version (SemVer; `0.x` rules: MINOR may break and must be
  in the changelog, PATCH compatible fixes, pre-releases `-alpha.N/-beta.N/-rc.N`; stable channel
  refuses prereleases). Full policy: `docs/paper-loop/versioning.md`.
- Every user-visible change adds a bullet under `## [Unreleased]` in `CHANGELOG.md`. Release flow:
  bump `VERSION`, move changelog section to `## [X.Y.Z] - date`, commit `Release vX.Y.Z`, annotated
  tag `vX.Y.Z`, release workflow runs `cargo xtask version check --tag "$GITHUB_REF_NAME"` → gate
  → package → manifest → sign → `verify-manifest` → GitHub Release; prerelease tags use manifest
  channel `beta`. After a stable release, bump main to the next planned MINOR.
- **Update signing:** project Ed25519 public key is committed in `loop/update/build.rs`
  (`2ce8823d9b7788f191c3054ea9d5298befe05ac955ee545ffa7be06b5735fa92`); the private seed is only the
  GitHub secret `SCARPA_UPDATE_SIGNING_KEY` (never commit it; never print it). `SCARPA_UPDATE_PUBKEY`
  env override is for tests/dev only. Manifests are verified **before parsing**; archives are
  extracted with safe path/entry/cap rules; no network on `status`.
- **Install layouts are coupled to the updater:** Windows/Linux FlatBin = `<install-root>/bin`
  (plus `bin.previous`/`bin.next` swap siblings); macOS MacApp = `<install-root>/Scarpa.app`.
  Windows default root `%LOCALAPPDATA%\Programs\Scarpa`, Linux `$XDG_DATA_HOME/scarpa` or
  `~/.local/share/scarpa`, macOS `~/Applications`. Never break packaging/installer/updater layout
  agreement or move user data (settings/models/plans/audit/`updates/`) into the install root.
- **First-launch health:** UI writes `<data-dir>/boot-ok.json`
  (`scarpa.update.boot-ok/1`, version, UTC time) after the first frame; updater `apply --relaunch`
  waits and rolls back otherwise. Data dir: `SCARPA_UPDATE_DATA_DIR` env > platform default
  (`%LOCALAPPDATA%\Scarpa\updates`, `~/Library/Application Support/Scarpa/updates`,
  `$XDG_DATA_HOME/scarpa/updates` or `~/.local/share/scarpa/updates`). The updater passes
  `SCARPA_UPDATE_DATA_DIR` to the relaunched UI.
- **Native installer:** `loop/install` (`scarpa-install` stub + appended zstd payload/footer
  `SCARPA-SETUP/1`, SHA-256 verify before write; `scarpa-uninstall`) is the primary end-user
  installer — no PowerShell/cmd/bash/NSIS at install time; `packaging/` scripts are build-time for
  `.deb`/DMG/tar.gz/zip/AppImage (NSIS legacy). Keep installer/updater layout and shell integration
  consistent; installer/update assets unsigned until certificates exist.

## Licence and third-party notices

- Scarpa is **AGPL-3.0-or-later** (`LICENSE`); it is free software with a strong copyleft and a
  network-use clause. Keep licence/NOTICE information accurate (see `THIRD_PARTY.md`); do not
  add dependencies, bundled assets or engines whose licences are incompatible with AGPL-3.0
  distribution, and do not remove attribution/licence files (IBM Plex fonts OFL 1.1, HABS
  public-domain NOTICE, etc.). Source must remain available to network users of modified builds.

## Working style

- Read the task, acceptance criteria, contracts and tests before deciding; the task wins over the
  north star; report disagreements honestly.
- Keep changes consistent with surrounding code/patterns; preserve user work; commit frequently
  to `main` and push (small coherent commits; oracle changes separate). Do not commit build
  outputs (`build/`, `dist/`, `target/`, `.scarpa-cache`, downloaded models, private keys).
- Update the relevant `docs/paper-loop` contract and `docs/research/*-build.md` report when
  behavior/evidence changes; reports state what was actually run vs not run and remaining limits.
- Team process, skills, review cadence, gap audits and model routing: `docs/paper-loop/team-process.md`.
  New work uses the documented routing; every slice gets independent review and independent tests.
- Security: typed errors (`scarpa-… for <path>: <reason>`, usage exit 2); path confinement for all
  agent/update/install file operations; bounded sizes/timeouts/cancel; never log secrets/raw audio.
