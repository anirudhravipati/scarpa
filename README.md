# Scarpa

**Scarpa is the two-way translator between paper and a computable 2D plan.**

An architect works between two things: paper — sketches, scans, redlines, a drawing set — and a
model that can compute. Scarpa closes that loop. A deterministic sensor reads the paper and measures
it; an agent translates between the two representations (proposing, naming, reconciling, checking,
never inventing numbers); the architect confirms; the Blood kernel computes the consequences on an
exact plan model; and Scarpa prints a drawing the architect can hold, mark up, and feed back in.

## Philosophy

- **The architect is the controller; the agent is the translator.** The machine proposes, the
  architect confirms. Agent output is `PROPOSED` / `ESTIMATE` until confirmed, and never counts,
  hashes or prints on an issued sheet.
- **A 2D plan tool, not a 3D building model.** Scarpa works the way architects already draw:
  layers, true-size model space, scaled sheets and viewports, a command line with familiar
  drafting aliases (`PL` = polyline, `P` = pan, `PLOT` = plot), and drafting aids — dynamic
  input, Ortho, Polar, object snap tracking and selection cycling — with familiar muscle memory.
  It reads and writes DXF (DWG deferred) and bypasses the manual transcription and checking loop.
  It deliberately stays a 2D plan tool, not a 3D building-model system.
- **The sensor measures; the kernel computes; the agent names.** Coordinates, lengths, areas,
  intersections, residuals and diffs come from deterministic geometry code — never from an LLM's
  vision and never from an LLM's arithmetic. Measured values carry residuals and calibration
  provenance. An agent may explain or propose over exact ids; it may not supply a number the
  kernel can compute.
- **The honesty register is the coupling.** Every statement carries its kind —
  `FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed`. Nothing is hidden, nothing is faked:
  unsupported file content opens honestly into an Error Inbox; missing capabilities say so;
  commands preview before committing; failures are typed.
- **Every operation is a command.** The UI, scripts and agents share one command registry.
  Anything the human can do should be callable by the agent too — with preview/commit, actor,
  permissions and audit. Preview is never commit; a proposal stays a proposal until accepted.
- **The paper is the world frame; the desk is local.** Phones, webcams and overhead cameras are
  interchangeable relays over local WiFi in the LocalSend spirit. The phone is also a visual and
  audio interface to the agent. No cloud account, no telemetry, no silent downloads; speech models
  and engines are chosen and fetched explicitly by the user.
- **Blood + Rust for everything.** Blood is the authority (plan model, exact geometry, commands,
  register, plotting, tests). Rust owns the native shell, pixels, deterministic sensors, agent
  runtime, speech, local relay, desktop bridge, updater, installer and eval harness. No Python in
  the product loop; open-source building blocks only.

## Install

Supported targets (pre-1.0; installers are unsigned until code-signing certificates exist):

| Target | Requirements | Release builds |
|---|---|---|
| `windows-x64` | Windows 10/11 x64 | `Scarpa-Setup-<ver>-windows-x64.exe`, portable zip |
| `macos-arm64` | macOS 15+ on Apple Silicon | `Scarpa-<ver>-macos-arm64.dmg` (`Scarpa.app` + setup helper) |
| `linux-x64` | x86-64, glibc ≥ 2.34 (Ubuntu 24.04+), Vulkan/OpenGL + Wayland/X11 | `Scarpa-Setup-<ver>-linux-x64`, `.deb`, tar.gz, AppImage recipe |
| `linux-arm64` | aarch64, glibc ≥ 2.34 (Ubuntu 24.04 arm64+), same graphics stack | `Scarpa-Setup-<ver>-linux-arm64`, `.deb`, tar.gz |

Releases are published as GitHub Releases tagged `v<version>` on `anirudhravipati/scarpa` (the
repository is currently private; until a release tag is published, build from source — see
[Building and testing](#building-and-testing)).

- **Windows x64** — run `Scarpa-Setup-<ver>-windows-x64.exe`. It is a fast native single-file
  installer that verifies its embedded payload (SHA-256) before writing, installs per-user into
  `%LOCALAPPDATA%\Programs\Scarpa\bin` with no admin required, creates the Start Menu shortcut,
  registers the `.scarpa` association and adds an Apps & Features uninstall entry. The zip is the
  portable/update payload. Unsigned for now — SmartScreen may warn.
- **macOS arm64** — open the `.dmg` and drag `Scarpa.app` into Applications, or run the bundled
  `Scarpa-Setup-<ver>-macos-arm64` helper to install into `~/Applications`. Unsigned and not
  notarized yet — Gatekeeper may require right-click → Open.
- **Linux x64 / arm64** — run the self-extracting `Scarpa-Setup-<ver>-linux-<arch>` (installs to
  `~/.local/share/scarpa/bin`, writes `.desktop`/MIME entries; `--bin-link` optional), or install
  the `.deb` (`sudo apt install ./scarpa_<ver>_amd64.deb` / `_arm64.deb`), or extract the `.tar.gz`
  flat payload into `~/.local/share/scarpa/bin`. `.deb` installs are package-manager managed;
  the self-extracting installer targets the per-user layout used by the updater.

**First run** opens an empty Start state — no file is open. Choose **New plan**, type a path in
**Open**, pick one of the nine built-in **examples** (six architect studies + three UI-0 fixtures),
or reopen a recent plan. Speech models are never bundled or fetched silently: download them
explicitly from **Preferences → Speech**. On-demand updates use Ed25519-signed manifests verified
by `scarpa-update` with atomic swap/rollback and first-launch health check (no update check runs at
launch; the Preferences → Updates surface is deferred).

The phone is not installed: it is a browser page served by the local relay (`scarpa-relay`) over
your WiFi (iOS Safari / Android Chrome).

Windows arm64, macOS x64 and musl builds are not supported.

## The loop

```
PAPER (sketch, scan, DXF, redline)
   │  deterministic sensor (Rust): vector parse or raster measure + exact fit + residual
   ▼
SENSED DRAWING (measured primitives + intersection report + calibration provenance)
   │  Blood plan kernel: imported as PROPOSED; exact 2D operations; consequences
   ▼
PLAN MODEL (confirmed exact entities, layers, sheets, viewports, text)
   │  feedback (Blood): counts, measures, intersections, diffs, checks, plots
   ▼
PAPER OUT (SVG / sheet plot at scale) ──▶ mark up ──▶ PAPER again
```

The agent sits across the whole loop through the same command registry, proposing edits and
reading the register — and can be defined by users through a declarative SDK, not one hard-coded
personality.

## What works today (0.1.0)

- **Blood plan authority (`scarpa-loop`)** — `.scarpa` binary plan files (SCMB v1, **schema 10**:
  model space plus sheets and viewports; schema 8/9 migrate on open). Exact 2D geometry: lines,
  polylines with per-vertex bulges, arcs, circles, ellipses/elliptical arcs, clamped-uniform
  splines degree 1–3, text; flattening proves a 50 µm sagitta bound or refuses typed. Layer,
  drawing, modify (move/copy/rotate/trim/extend/offset/erase), sheet/viewport, batch command
  execution, report, SVG sheet rendering and `--version`.
- **Deterministic sensors and fitting** — `scarpa-sense` parses DXF (lines, bulges, ellipses,
  splines, layers), generates synthetic sheets, and measures raster images (paper-corner
  homography, stroke trace, line fit, residual); `scarpa-trace` fits/checks/overlays curve models;
  `scarpa-eval` runs the end-to-end scenario harness.
- **Native drafting shell (`scarpa-ui`, gpui)** — Tokyonight dark and Catppuccin light themes;
  viewport with all curve types and PROPOSED ghosts; model/sheet tabs and viewport composition;
  command line with familiar drafting aliases (`PL`, `P`, `PLOT`, …); drawing/modify tools;
  dynamic input, Ortho, Polar, OSNAP,
  object snap tracking and selection cycling; undo/redo; atomic open/save/plot; Error Inbox;
  Proposals review/accept; Preferences (theme, speech model catalog/download/status with honest
  active-model state, voice, storage, settings); **start state** when no plan is open (New plan,
  in-app Open path, recent plans, bundled examples gallery); **native OS title bar** on every
  platform (`WS_CAPTION` on Windows, `NSWindow` titled on macOS, server-side decorations on Linux,
  minimal CSD fallback only when a Wayland compositor refuses native decorations), state-driven
  title, and Windows DWM theming that follows the app theme.
- **Declarative agent SDK (`scarpa-agent`)** — agents are validated `scarpa.agent/1` JSON
  definitions (built-ins `drafter`, `checker`, `paper-reader`, user-definable); permissions
  `never | confirm | auto` (auto restricted to a non-destructive allowlist); proposal store and
  append-only audit (`.scarpa-agent/audit.jsonl`); sandboxed Rhai **code mode**; mock and
  OpenAI-compatible providers; `read:false`/`preview:false` never open or leak plan data.
- **Speech (`scarpa-speech`)** — push-to-talk transcription via transcribe.cpp GGUF models
  (preferred) or whisper.cpp fallback; deterministic cleanup styles (`polished`, `casual`, `notes`,
  `verbatim`; numbers and dimensions never silently rewritten) and TTS preparation; verified model
  catalog + atomic SHA-256 downloader (models are never bundled or fetched silently); Windows
  SAPI/OneCore TTS and cross-platform SystemTts (macOS `say`, Linux `espeak-ng`).
- **Local relay and phone interface (`scarpa-relay`)** — HTTPS with self-signed certificate, QR /
  fingerprint pairing, single-use pairing codes with per-source lockout, tokens; `/ws/phone`
  interface bus (`scarpa.phone/1`) with Talk / Review / Camera / View screens served as a browser
  page; push-to-talk `SCA1` PCM16 utterance queue (`scarpa.phone.audio/1`), TTS `SCV1` chunks with
  stop/epoch gating and memory budgets; atomic `--out` snapshots; loopback-only plain HTTP unless
  explicitly overridden.
- **Desktop bridge (`scarpa-bridge`)** — the headless desktop host that connects the relay to the
  agent and speech: publishes phone state, consumes intents, runs agent turns, handles proposal
  accept/reject/edit with approver and audit, turns PTT audio into transcript → agent turn, and
  speaks replies through TTS; survives relay restarts; own append-only audit
  (`.scarpa-bridge/audit.jsonl`).
- **Installation, update and versioning** — one product version in root `VERSION` (SemVer,
  `CHANGELOG.md`); every shipped binary prints `<name> <version> (<target-triple>)`;
  `scarpa-update` checks/downloads/verifies/installs/stages/rolls back updates from Ed25519-signed
  `scarpa.update/1` manifests (on-demand only — no network at launch), with atomic swap, first-launch
  health check (`boot-ok`) and automatic rollback; `scarpa-install` is a fast single-file native
  Rust self-extracting installer (zstd, SHA-256 verified before writing; Win32 shortcuts/registry/
  `.scarpa` association; Linux desktop/MIME; macOS app bundle copy) with `scarpa-uninstall`.
  `cargo xtask ci/build/package/setup/manifest/sign-manifest/verify-manifest/version/release-notes`
  drive local builds and GitHub Actions CI/release.
- **Built-in examples** — six architect nominal studies (`examples/architects/`: Scarpa, Wright,
  Kahn, Le Corbusier, Aalto, Utzon — original authored geometry, not surveys or the architects'
  drawings) plus three UI-0 fixtures, bundled with the installers and listed in the app's start
  state (`examples/gallery.json`).

## Building and testing

Prerequisites (build time only — end users install self-contained binaries):
[Blood](https://blood-lang.org/) **0.0.23**, Rust stable **1.101.0**, LLVM/Clang (and on Linux the
gpui system packages: X11/Wayland, Vulkan/OpenGL, xkbcommon, fontconfig, etc.). CI pins the exact
Blood release archive SHA-256 per platform in `.github/actions/setup-scarpa`.

```sh
cargo xtask ci        # full gate: Blood check/test + every Rust crate + eval + version smoke
cargo xtask build     # build scarpa-loop (Blood) and all shipped binaries into build/
cargo xtask package   # platform packages (zip / .deb / .app+DMG / tar.gz) into dist/
cargo xtask setup     # native Rust self-extracting installer into dist/
cargo xtask version   # version tooling (show / check / bump / release-notes)
```

On Windows development shells, `. .\scripts\env.ps1` puts the pinned toolchain on `PATH` and keeps
Cargo/Blood caches under `C:\Users\ravip\River Pilot\.scarpa-cache`. See [BUILD.md](BUILD.md) for
the exact commands, per-crate test invocations and release flow.

## Repository map

| Path | What it is |
|---|---|
| `loop/src/*.blood`, `loop/tests/` | Blood plan authority: exact 2D geometry, schema-10 plan/SCMB codec, commands, SVG, CLI, native tests |
| `loop/ui/` | gpui desktop shell (`scarpa-ui`), examples, screenshots, capture helpers |
| `loop/sense/`, `loop/trace/`, `loop/eval/` | deterministic sensors, curve fitting/overlay, eval harness |
| `loop/agent/` | declarative agent SDK, code mode, proposals/audit, built-in agents |
| `loop/speech/` | ASR/TTS providers, cleanup/TTS prep, model catalog/downloader |
| `loop/relay/`, `loop/bridge/` | local WiFi relay + phone page; desktop bridge host |
| `loop/update/`, `loop/install/` | signed updater; native Rust installer/uninstaller |
| `tools/xtask/`, `packaging/`, `.github/` | build/gate/package/setup/version tooling, OS packaging, CI + release workflows |
| `examples/` | `architects/` studies, `paper/` public-domain HABS corpus, `gallery.json` |
| `docs/paper-loop/` | normative contracts and decisions for this product (plan file, curves, UI, agent SDK, speech, relay, phone, bridge, install/update, versioning, installer, start state, team process) |
| `docs/research/` | build reports with measured numbers and honest limits (UI, agent, speech, relay, bridge, install/update, installer, …) |
| `docs/north-star.md`, `PRODUCT.md`, `DESIGN.md` | direction, product truth, design tokens |
| `VERSION`, `CHANGELOG.md` | product version source and changelog |

The earlier building-model core (formerly ArchSim) is archived on branch
`archive/building-model-main`. Its legacy files still present in the tree (`src/`, `viewer/`,
`tests/`, `package.blood`, old fixtures under `examples/` and old design-eval docs) are **not** part
of the paper-loop build or claims.

## Status and honest limits

Scarpa is pre-1.0 (`0.x` SemVer) and under active construction. What is not claimed yet:

- **Deferred plan/UI features:** dimensions/hatches/blocks authoring UI, xrefs/underlays, viewport
  drag/resize UI, OS native file dialogs, drag-and-drop open, IME, screen-reader/Narrator coverage,
  large-scene performance; PDF input was explicitly stopped; DWG is deferred (DXF is exchange).
- **Agent/speech wiring:** the bridge is headless; hosting it inside the gpui app with a Preferences
  → Updates/relay status surface is next. Real LLM provider runs, real ASR model audio accuracy on
  this loop, and transcribe.cpp engine download integration remain lightly tested; neural TTS
  (Piper/Kokoro) is deferred. Default tests use mock providers/speech/TTS.
- **Phone:** tested on loopback with headless Chrome and fake media captures; no real phone-on-WiFi
  hardware run yet. View tab overlay and streaming partial transcripts are deferred.
- **Platforms:** CI builds/tests Windows x64, macOS arm64, Linux x64 and Linux arm64, but macOS and
  Linux have not been executed on this Windows development host; installers and update manifests
  are unsigned until Authenticode / Developer ID certificates exist; OS code signing and
  notarization hooks are wired but inactive. Windows native titlebar theming is app-driven; macOS
  and Linux titlebars follow the system/WM theme.
- **Installer timings** (~0.2–0.4 s payload install, ~0.8–1.1 s with full Windows shell integration)
  were measured on a warm file cache on one SSD; Linux/macOS runtime timings await CI runners.
- **No real office pilot / real project plans yet**; the six architect studies and UI-0 fixtures are
  authored examples.

## Licence

Scarpa is free software: you can redistribute it and/or modify it under the terms of the
**GNU Affero General Public License as published by the Free Software Foundation, either
version 3 of the License, or (at your option) any later version** (**AGPL-3.0-or-later**).
See [LICENSE](LICENSE) for the full text. It is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
A PARTICULAR PURPOSE.

Source: https://github.com/anirudhravipati/scarpa. AGPL is a strong copyleft licence with a
network clause: anyone who distributes a modified Scarpa, or runs a modified version as a
network service (including the local relay/phone interface), must offer users the
corresponding source under the same licence.

Third-party components keep their own licences: bundled IBM Plex fonts (SIL OFL 1.1, see
`loop/ui/assets/fonts/IBM-Plex-LICENSE.txt`), gpui (Apache-2.0), transcribe.cpp (MIT,
downloaded separately), and user-downloaded speech models (their own attribution/NOTICE
files). See [THIRD_PARTY.md](THIRD_PARTY.md).

## Documentation

- **Product & philosophy:** [PRODUCT.md](PRODUCT.md), [DESIGN.md](DESIGN.md),
  [docs/north-star.md](docs/north-star.md)
- **Contracts:** [docs/paper-loop/README.md](docs/paper-loop/README.md) (start here),
  [plan schema 10 / model space + sheets](docs/paper-loop/schema10-modelspace-sheets.md),
  [agent SDK](docs/paper-loop/agent-sdk.md), [speech](docs/paper-loop/speech.md),
  [relay](docs/paper-loop/relay.md), [phone interface](docs/paper-loop/phone-interface.md),
  [bridge](docs/paper-loop/phase2-bridge.md), [install/update](docs/paper-loop/install-update.md),
  [versioning](docs/paper-loop/versioning.md), [installer](docs/paper-loop/installer.md),
  [start state](docs/paper-loop/start-state.md), [team process](docs/paper-loop/team-process.md)
- **Build reports:** [docs/research/](docs/research/) — measured results, timings and honest
  deferred lists for every slice
- **History:** old building-model work: branch `archive/building-model-main`
