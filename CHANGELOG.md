# Changelog

All notable user-visible changes to Scarpa are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/) and the product follows
[Semantic Versioning](https://semver.org/) as described in
`docs/paper-loop/versioning.md`.

## [Unreleased]

### Fixed

- Bridge: accept the local relay's ephemeral self-signed certificate for loopback HTTPS
  URLs (`127.0.0.1`, `::1`, `localhost`), while keeping normal verification for all
  non-loopback HTTPS URLs.

## [0.1.0] - 2027-01-01

### Added

- Paper ↔ computable 2D plan loop: Blood plan core (`scarpa-loop`, SCMB schema 10 with
  model space, sheets and viewports; schema 8/9 migration), deterministic sensors
  (`scarpa-sense` DXF/raster), curve trace/fit/check (`scarpa-trace`) and eval harness.
- Native gpui desktop shell (`scarpa-ui`) with Tokyonight/Catppuccin themes, familiar
  drafting command line and aliases, all curve types, drafting aids (dynamic input, Ortho,
  polar tracking, object snap tracking, selection cycling), undo/redo, Error Inbox,
  PROPOSED ghosts, Preferences (speech models, voice, storage) and atomic open/save/plot.
- Start state with no plan open: New plan, in-app Open path entry, recent plans, and a
  bundled examples gallery (six architect studies + three UI-0 examples).
- Native OS title bars on every platform (Windows `WS_CAPTION`, macOS titled `NSWindow`,
  Linux server-side decorations with a minimal CSD fallback only when a Wayland compositor
  refuses them), state-driven window title, and Windows DWM caption theming that follows
  the app theme.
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
- Signed on-demand updater (`scarpa-update`): Ed25519-verified `scarpa.update/1` manifests
  for all supported targets, check/download/install/apply/rollback/status with safe
  extraction, atomic swap, first-launch boot-ok health check and automatic rollback.
- Native Rust self-extracting installer (`scarpa-install`) and uninstaller
  (`scarpa-uninstall`): single-file zstd setup verified (SHA-256) before writing; fast
  per-user install into the updater layout; Windows COM shortcut, HKCU registry and
  `.scarpa` association; Linux `.desktop`/MIME entries; macOS app bundle copy.
- Native installer and package pipeline: `cargo xtask ci/build/package/setup/manifest/
  sign-manifest/verify-manifest/version/release-notes`, Windows zip, macOS `.app`+DMG,
  Linux tar.gz/.deb/AppImage recipe, and the native `Scarpa-Setup-*` installers.
- Versioning and release: root `VERSION`, changelog-driven release notes, SemVer `0.x`
  policy, tag/changelog/channel checks, beta channel for prereleases, manifest signing
  verification against the committed project public key.
- Linux arm64 (`linux-arm64`) target: CI (`ubuntu-24.04-arm`), packages and update manifest.
- GitHub Actions CI and release workflows across Windows x64, macOS arm64, Linux x64 and
  Linux arm64 with pinned Blood 0.0.23 archives (SHA-256) and Rust 1.101.0.

### Changed

- Refocused Scarpa from a building-model/BIM core to the paper ↔ 2D plan loop; the earlier
  building-model work is preserved on the `archive/building-model-main` branch.
- Replaced `native-tls` with rustls across speech/agent/bridge/update; platform paths,
  executable discovery and test fixtures are cross-platform for all four targets.
- Linux x64 indexing and packaging now share one layout contract with the updater
  (`<root>/bin` for per-user installs; package-manager-managed `.deb` at
  `/usr/lib/scarpa/bin`).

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
- Updater: protocol-relative redirect handling, staged-version path confinement, RFC 3339
  range validation, stable-channel prerelease refusal, custom data-dir propagation to the
  relaunched UI.
- CI: build Blood core and release binaries before running Rust tests so clean runners have
  the installed-layout helper binaries.

[Unreleased]: https://github.com/anirudhravipati/scarpa/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/anirudhravipati/scarpa/releases/tag/v0.1.0
