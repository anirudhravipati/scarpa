# Changelog

All notable user-visible changes to Scarpa are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/) and the product follows
[Semantic Versioning](https://semver.org/) as described in
`docs/paper-loop/versioning.md`.

## [Unreleased]

### Added

- Paper ↔ computable 2D plan loop: Blood plan core (`scarpa-loop`, SCMB schema 10 with
  model space, sheets and viewports; schema 8/9 migration), deterministic sensors
  (`scarpa-sense` DXF/raster), curve trace/fit/check (`scarpa-trace`) and eval harness.
- Native gpui desktop shell (`scarpa-ui`) with Tokyonight/Catppuccin themes, AutoCAD-style
  command line and aliases, all curve types, drafting aids (dynamic input, Ortho, polar
  tracking, object snap tracking, selection cycling), undo/redo, Error Inbox, PROPOSED
  ghosts, Preferences (speech models, voice, storage) and atomic open/save/plot.
- Start state with no plan open: New plan, in-app Open path entry, recent plans, and a
  bundled examples gallery (six architect studies + three UI-0 examples).
- Declarative agent SDK (`scarpa-agent`) with permissions, proposal store/audit, sandboxed
  Rhai code mode, mock/OpenAI-compatible providers; independent test/property suites.
- Speech crate (`scarpa-speech`): transcribe.cpp/whisper.cpp ASR, deterministic cleanup,
  TTS preparation, model catalog/downloader with SHA-256 verification, Windows SAPI/OneCore
  TTS and cross-platform SystemTts (macOS `say`, Linux `espeak-ng`).
- Local WiFi relay (`scarpa-relay`) with TLS + QR pairing, auth/lockout, phone interface
  (`/ws/phone`, Talk/Review/Camera/View), PTT utterance queue (`scarpa.phone.audio/1`) and
  TTS stop/epoch gating.
- Desktop bridge (`scarpa-bridge`): publishes phone state, processes prompts/proposals/PTT,
  runs agent turns, proposal accept/reject/edit with approver + audit, TTS replies.
- Updater crate (`scarpa-update`): Ed25519-signed `scarpa.update/1` manifests,
  check/download/install/apply/rollback/status with safe extraction and health rollback.
- Installation/update pipeline scaffolding: root `VERSION`, `--version` on all shipped
  binaries, `tools/xtask` build/test/package helpers, GitHub Actions CI/release workflows,
  Linux/macOS/Windows packaging scripts and bundled examples.

### Changed

- Refocused Scarpa from a building-model/BIM core to the paper ↔ 2D plan loop; earlier
  building-model work is preserved on the `archive/building-model-main` branch.
- Replaced `native-tls` with rustls across speech/agent/bridge; platform paths, executable
  discovery and test fixtures are cross-platform for Windows x64, macOS arm64 and Linux x64.

### Fixed

- Agent: `read:false`/`preview:false` preview leaks, proposal lock ownership races, stored
  plan path confinement, failed-run commit guard.
- Speech: allocation-safe WAV/resample, subprocess timeouts/cancel, stalled-download
  cleanup, BOM/corrupt-manifest handling, missing active model honesty.
- Relay/phone: TTS stop under backpressure, capture teardown on disconnect/pagehide,
  atomic snapshot writes, single-use pairing codes with lockout, `--no-tls` LAN guard, TTS
  memory budgets.
- UI Preferences: honest active-model state, async cancel, busy-state locking, `file_present`
  handling, status-error surfacing.

[Unreleased]: https://github.com/anirudhravipati/scarpa/commits/main
