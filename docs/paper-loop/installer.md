# Native self-extracting installer (`scarpa-install`)

Status: normative contract (2027-01-01, owner request). Companion to
`docs/paper-loop/install-update.md`.

Owner decision: the **end-user installer must be fast and native** — written in Rust (Blood
stays the plan authority; installer needs OS glue: Windows registry/COM shortcuts, macOS
bundle, Linux desktop entries, fast extraction, so Rust is the right native tool), with
**no PowerShell / cmd / bash / NSIS / MakeNSIS at end-user install time**.

## Shape

- New crate `loop/install`, package `scarpa-install` (lib + bin; small companion
  uninstaller bin from the same crate). Built for every supported target
  (`windows-x64`, `macos-arm64`, `linux-x64`, `linux-arm64`).
- **Single-file self-extracting installer** per release:
  `Scarpa-Setup-<version>-<target>` (`Scarpa-Setup-<version>-<target>.exe` on Windows).
  xtask/CI builds the base stub, compresses the staged flat payload (the 7 shipped
  binaries + `examples/` + `gallery.json`), and appends it to a copy of the stub with a
  fixed footer:
  - magic `SCARPA-SETUP/1`, format/version, target id, product version,
    compressed size, uncompressed size, payload SHA-256, payload compression id;
  - the installer reads its own executable tail (`current_exe`), validates magic/bounds/
    SHA-256 **before writing anything**, and extracts directly from the appended stream.
  - Keep the base stub binary small (no embedded payload in the repo build artifact);
    only the release packaging step appends the payload.
- Payload format: deterministic archive of the staged payload (relative paths only,
  files only — no symlinks/absolute/`..`/duplicate entries; reuse/extend the updater's
  safe archive rules). Compression chosen by measured speed (zstd or miniz/flate2;
  decompression must sustain ≥ 150 MB/s on the CI runner; record the choice and numbers).
- **Install layout matches the updater exactly** (`Layout::FlatBin` / `Layout::MacApp`)
  so the first update works in place:
  - Windows: default root `%LOCALAPPDATA%\Programs\Scarpa`, payload under `<root>\bin`
    (binaries + `examples` + `gallery.json`).
  - Linux: default root `$XDG_DATA_HOME/scarpa` or `~/.local/share/scarpa`, payload
    under `<root>/bin`.
  - macOS: `Scarpa.app` bundle (`Contents/MacOS` binaries, `Contents/Resources/examples`)
    copied to `~/Applications/Scarpa.app` (or `--dir /Applications` if permitted); the
    DMG remains the drag-install experience, the Rust installer is the fast scripted/CLI
    path used by CI/tests and offered inside the DMG.

## CLI and behavior

`scarpa-install [--dir DIR] [--yes] [--launch] [--no-shell-integration] [--force]
[--json] [--quiet] [--bin-link] [--uninstall]`
- Default (no args): install to the platform default root; if already installed at the
  same or newer version, refuse honestly unless `--force` (points to `scarpa-update` for
  upgrades); existing `bin`/`Scarpa.app` is replaced atomically via a sibling staging
  directory (extract to `<root>/bin.next`-style temp, verify file count/SHA, rename;
  never leave partial installs; on failure remove temp and leave old install untouched).
- `--yes`: non-interactive (default for scripts/CI); `--json` prints one machine-readable
  result object (installed root, version, target, files, bytes, elapsed_ms); progress on
  stderr otherwise. `--quiet` suppresses progress.
- **Speed**: single process, no shelling out to PowerShell/cmd/bash/OS package tools;
  direct file writes; bounded parallel extraction across files where it helps; one
  contiguous payload read. Target on a typical SSD: cold install of the release payload
  **under 2 seconds** (warm under 1 s); measure and record in `docs/research/install-build.md`
  (end-to-end wall time from process start to installed layout present, including
  shortcut/association creation).
- **Windows shell integration** (direct Win32, no scripts):
  - Start Menu shortcut `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Scarpa.lnk`
    pointing to `<root>\bin\scarpa-ui.exe` (COM `IShellLinkW` + `IPersistFile`).
  - HKCU `Software\Scarpa` (InstallDir, Version) and
    `Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa` (DisplayName,
    DisplayVersion, Publisher, InstallLocation, DisplayIcon, UninstallString calling the
    installed uninstaller, NoModify/NoRepair) so Apps & Features lists it per-user.
  - `.scarpa` association: HKCU `Software\Classes\Scarpa.Plan` (description, icon,
    `shell\open\command` = `"<root>\bin\scarpa-ui.exe" "%1"`), and
    `HKCU\Software\Classes\.scarpa` = `Scarpa.Plan` (string value) — no admin.
  - `--no-shell-integration` skips shortcut/registry writes (tests, portable use).
- **Linux**: installs payload into `<root>/bin`; writes
  `$XDG_DATA_HOME/applications/scarpa.desktop` (Exec `<root>/bin/scarpa-ui %F`,
  MimeType application/x-scarpa, Icon), installs MIME XML into
  `$XDG_DATA_HOME/mime/packages/scarpa.xml`, creates `<root>/install.json` manifest
  (version, target, files, created_at); optional symlink `~/.local/bin/scarpa-ui` when
  `~/.local/bin` exists or `--bin-link`; runs `update-desktop-database`/`update-mime-database`
  best-effort only if already present (not required); uninstall removes those entries.
- **macOS**: copies/validates `Scarpa.app` into `--dir` (default `~/Applications`) with
  atomic sibling swap; optional symlink `/usr/local/bin/scarpa-ui` only with `--bin-link`;
  uninstall removes the app (never user data).
- **Uninstall** (`scarpa-uninstall[.exe]`, installed small binary from the same crate, or
  `install --uninstall` alias if chosen): removes payload (`bin` / `Scarpa.app`),
  shortcuts, HKCU registry keys / `.desktop`/MIME entries / install manifest; refuses
  while UI/relay/agent processes from that install are running (bounded message); never
  touches plans, settings (`%APPDATA%\Scarpa`, XDG config, Application Support),
  models, audit dirs, or updater state (`updates/`). Exit 0/1/2 typed errors
  (`scarpa-install for <path>: <reason>` / usage), `--yes` non-interactive.
- Idempotent re-install with `--force` replaces payload cleanly; stale `bin.previous`/
  `bin.next` from updater are preserved/untouched as appropriate.

## Packaging / CI integration (after linux-arm64 lands)

- `cargo xtask setup [--target T] [--dist DIR]` (or extend `package`): builds stub in
  release, stages payload (flat + examples + gallery), compresses, appends footer, writes
  `Scarpa-Setup-<version>-<target>[.exe]`, and verifies by reading the footer back and
  checking SHA-256; included in `release.yml` assets for all 4 targets.
- Replace NSIS (`packaging/windows/installer.nsi`) as the primary Windows installer;
  the zip stays as update/portable artifact. Keep `.deb`/DMG/tar.gz; the DMG contains
  `Scarpa.app` plus the `Scarpa-Setup` helper (built for macos-arm64) as the scripted
  install path. `.deb` remains package-manager managed.
- `cargo xtask ci` builds + unit-tests `loop/install`; Windows integration test (temp
  `--dir` + `--no-shell-integration`) and payload/footer roundtrip tests run locally and
  in CI; Linux/macOS runtime tests run on CI runners; timing measured and recorded.
- Docs: `docs/research/installer-build.md` (design, timings, limits),
  `packaging/README.md`, `docs/paper-loop/install-update.md` link.

## Non-negotiable honesty

- Never claim installed/registered unless the layout + shell integration actually
  succeeded; partial failure cleans up temp and reports typed error.
- No hidden network access; no admin elevation; no telemetry.
- Unsigned until Authenticode/Developer ID certificates exist (documented; same signing
  policy as install-update.md).

## Deferred

- GUI wizard / MSI / MSIX / signed installers; macOS `.pkg` + notarized DMG;
  delta/optimized downloads; per-machine installs; source builds (only release payloads);
  auto-adding to PATH; custom app icon resource for shortcuts (use whatever icon the
  binaries carry until a branded icon is added).
