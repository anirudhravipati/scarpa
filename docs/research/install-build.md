# Install, build, packaging and release pipeline — implementation record

Status: implementation record for `docs/paper-loop/install-update.md` and
`docs/paper-loop/start-state.md` (2027-01-01). This document records what was built,
where each pinned input came from, and what was measured locally. It does not widen the
supported matrix or claim code signing that does not yet exist.

## Single-source version and `--version` contract

- Repository-root [`VERSION`](../../VERSION) holds `0.1.0`; the release tag is `v<version>`.
- Shipped Rust crates carry a `build.rs` that reads `VERSION` (fallback `0.1.0`) and bakes
  `SCARPA_VERSION` and `SCARPA_TARGET` (`TARGET` from Cargo) into the binary.
- The Blood core reads `loop/src/build_info.blood`, regenerated from `VERSION` by
  `cargo xtask build` / `cargo xtask ci` before Blood runs (the checked-in copy carries the
  same `0.1.0` value so plain `blood check` / `blood build` still work). Its target triple
  is selected at compile time from `std.os.target()`: `.Windows` →
  `x86_64-pc-windows-msvc`, `.MacOs` → `aarch64-apple-darwin`, `.Linux` →
  `x86_64-unknown-linux-gnu`.
- Every shipped binary accepts `--version` and prints `<bin-name> <version> (<target-triple>)`
  with exit code 0:
  `scarpa-ui`, `scarpa-loop`, `scarpa-speech`, `scarpa-bridge`, `scarpa-relay`,
  `scarpa-agent`, `scarpa-update`. `-V` is accepted too; the Blood core and relay/agent/
  bridge also accept the `version` subcommand.
- Frozen-oracle note: `loop/tests/plan_tests.blood` asserts the old exact
  `scarpa-loop 0.1.0\n` from `scarpa.loop.cli.dispatch(["version"])`. Tests are frozen
  (not edited here), so the library dispatcher keeps that test-observed line while the
  shipped binary entry (`main` in `loop/src/main.blood`) prints the new
  `scarpa-loop <version> (<target-triple>)` line. The binary contract is verified by
  `cargo xtask ci` (`verify_versions`).

## Pinned toolchain

### Blood 0.0.23

Source: official GitHub release
`https://github.com/anomalyco/blood/releases/tag/v0.0.23` (compiler commit
`f3fc22cb0beab5bef698feaf274a7d472deb61af`), release notes and `SHA256SUMS.txt`.

| Target | Archive | SHA-256 |
| --- | --- | --- |
| Windows x64 | `blood-0.0.23-windows-x86_64.zip` | `5db3eb5c56217271f373b0000e5e6f8943a2eb22bf043af9d9da8aa95a2869dc` |
| macOS arm64 | `blood-0.0.23-macos-arm64.tar.gz` | `f211878a859e2c230a952092a10b07979783afc18d68ab321f4ea927c3e34355` |
| Linux x86-64 | `blood-0.0.23-linux-x86_64.tar.gz` | `22bc7b4896607dfc0d69dab91db54416b94367b81646e77d12054f682866ec9a` |

Download URL prefix: `https://github.com/anomalyco/blood/releases/download/v0.0.23/`.
`SHA256SUMS.txt` from the release has SHA-256
`94ebc7de3960f5c4b0279d58216e9520788a4a682a566a12838d08e8ea55ffbb`; the individual
digests above match it.

Archive layout (checked against Blood `docs/releasing.md` at the tag and a range read of
the Linux archive):

- Windows ZIP: `bin/blood.exe`, `bin/bdev.exe`, `share/blood/std-store-*`, root README,
  licenses, `uninstall.ps1`, `.blood-proof-mtimes`.
- Linux/macOS tar.gz: `blood`, `blood-dev`, `std-store/`, `share/`, README and licenses at
  the archive root.

`.github/actions/setup-scarpa/action.yml` downloads the pinned archive for the runner,
verifies its SHA-256 fail-closed (PowerShell `Get-FileHash` on Windows,
`sha256sum`/`shasum -a 256` elsewhere), extracts it under `$RUNNER_TEMP/blood`, adds
`bin/` (Windows) or the root (macOS/Linux) to `GITHUB_PATH`, and smoke-runs
`blood --version`.

### Rust, LLVM/Clang and runner matrix

- Rust `1.101.0` (validated locally: `rustc 1.101.0 (4fe83d837 2026-12-22)`), installed in
  workflows with `dtolnay/rust-toolchain@1.101.0`.
- Matrix: `windows-latest` (`windows-x64`), `macos-15` (`macos-arm64`), `ubuntu-24.04`
  (`linux-x64`).
- LLVM/Clang is required at build time only (Blood links native binaries; `ring` builds C).
  Windows: ensure `C:\Program Files\LLVM\bin` (`choco install llvm` when absent) and check
  `clang.exe`/`lld-link.exe`. macOS: system/Xcode `clang` (Homebrew LLVM if missing).
  Ubuntu: `clang`, `llvm`, `lld`, `libclang-dev`.
- Linux gpui system packages installed in CI: `pkg-config`, `libfontconfig1-dev`,
  `libfreetype6-dev`, `libx11-dev`, `libxcb1-dev`, `libxcb-render0-dev`,
  `libxcb-shape0-dev`, `libxcb-xfixes0-dev`, `libxcb-xkb-dev`, `libxcb-shm0-dev`,
  `libxrandr-dev`, `libxi-dev`, `libxcursor-dev`, `libxinerama-dev`,
  `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxkbcommon-x11-0`, `libxkbcommon0`,
  `libwayland-dev`, `libwayland-client0`, `libwayland-cursor0`, `libwayland-egl1`,
  `libvulkan-dev`, `libgl1-mesa-dev`, `libegl1-mesa-dev`, `mesa-vulkan-drivers`,
  `libvulkan1`, `libasound2-dev`, `xvfb`, `xauth`.

### Linux runtime dependencies

The tarball and `.deb` target x86-64 glibc ≥ 2.34 (Ubuntu 24.04+). gpui 0.3.0's Linux
backend renders through wgpu, so the runtime needs:

- a display server: Wayland (`libwayland-client0`, `libwayland-cursor0`) or X11/XWayland
  (`libx11-6`, `libxcb1`); keyboard handling needs `libxkbcommon0` /
  `libxkbcommon-x11-0`;
- a GPU stack: Vulkan (`libvulkan1`, a Vulkan ICD such as `mesa-vulkan-drivers`) or OpenGL
  (`libgl1`, `libegl1`, Mesa drivers);
- text/font support: `libfontconfig1`, `libfreetype6`;
- optional speech: `espeak-ng` for the system TTS provider (no silent fallback; the error
  names the missing binary).

The `.deb` `Depends` field carries these (with alternatives for Vulkan/OpenGL). The tar.gz
is a flat binaries directory; users must supply the same runtime packages themselves.

## `tools/xtask` (`cargo xtask ...`)

Invoked from the repository root through `.cargo/config.toml`
(`xtask = "run --manifest-path tools/xtask/Cargo.toml --"`). Dependencies are pinned in
`tools/xtask/Cargo.lock` (`serde_json =1.0.157`, `sha2 =0.10.9`, `base64 =0.22.1`,
`ring =0.17.14`).

| Command | What it does |
| --- | --- |
| `ci` | Regenerates Blood build info; `blood check --all-errors`; `blood test --engine native --timeout 180`; `cargo test` in each present `loop/<crate>` (`sense`, `eval`, `trace`, `ui`, `relay`, `agent`, `speech`, `bridge`, `update`; `ui` under `xvfb-run -a` on Linux when available); builds the Blood core + all Rust crates into `build/`; runs `build/scarpa-eval` (with `SCARPA_LOOP_EXE`/`SCARPA_SENSE_EXE` pointed at `build/`); checks `--version` of every built shipped binary. |
| `build` | Regenerates `loop/src/build_info.blood`, builds `build/scarpa-loop(.exe)` with Blood, builds each Rust crate with `cargo build --release`, and copies `scarpa-<crate>(.exe)` flat into `build/`. |
| `package` | Runs `build` (unless `--skip-build`), stages `dist/payload/<target>/` with shipped binaries + the nine flattened examples + a generated normalized `gallery.json`, then invokes the platform script under `packaging/`. |
| `manifest` | Reads packaged archives from `dist/` (override `--dist`), requires all three target archives, writes `dist/scarpa-update.json` (`scarpa.update/1`, targets `windows-x64`/`macos-arm64`/`linux-x64` with URL, SHA-256, size) and `dist/SHA256SUMS.txt`. Supports `--version`, `--channel`, `--published-at`, `--notes-url`, `--base-url`; `SOURCE_DATE_EPOCH` supplies the timestamp when set. |
| `sign-manifest` | Reads `SCARPA_UPDATE_SIGNING_KEY` from the environment only (32-byte Ed25519 seed or 64-byte keypair, hex or base64), signs the exact bytes of `dist/scarpa-update.json` with Ed25519 (`ring`), writes lowercase hex (128 chars, no trailing newline) to `dist/scarpa-update.json.sig`, and refreshes `dist/SHA256SUMS.txt`. Fails with a clear error when the env key is missing or malformed. |

Notes:

- `cargo xtask build --skip-blood` / `--skip-cargo` and `ci --skip-blood` /
  `--skip-cargo` / `--skip-eval` are available for narrow reruns.
- Crates absent from a checkout (`loop/update` until it lands) are skipped with an explicit
  message rather than failing. Setting `SCARPA_REQUIRE_ALL_SHIPPED=1` makes payload staging
  fail if any shipped binary (including `scarpa-update`) is missing; the release workflow
  sets it.
- Packaging verifies `scarpa-ui` and `scarpa-loop` exist and that `examples/gallery.json`
  is present in the staged payload.

## Packaging

Common staged payload (`dist/payload/<target>/`): shipped binaries flat at the root
(`scarpa-ui`, `scarpa-loop`, `scarpa-speech`, `scarpa-bridge`, `scarpa-relay`,
`scarpa-agent`, `scarpa-update`; `.exe` on Windows) plus `examples/` containing the nine
starter plans flattened and a generated `gallery.json` (`scarpa.gallery/1`) whose `file`
fields are the basenames and which omits `source_path`. If repo-root `examples/gallery.json`
exists, its titles/subtitles/descriptions/badges are reused; otherwise the canonical
metadata written in `tools/xtask/src/main.rs` is used. The nine files are the six
`examples/architects/*.scarpa` studies and the three `loop/ui/examples/*.scarpa` UI-0
examples. The architect-study blurbs keep the honesty note (original authored geometry,
not a survey or the architect's drawing).

### Windows (`windows-x64`)

- `scarpa-<ver>-windows-x64.zip`: portable archive with binaries at the zip root and
  `examples/` beside them (entries use forward slashes).
- `Scarpa-<ver>-windows-x64-setup.exe`: NSIS installer built with `makensis` when present
  (`packaging/windows/installer.nsi`); per-user `RequestExecutionLevel user`, default
  `%LOCALAPPDATA%\Programs\Scarpa`, Start Menu shortcut, required payload section plus an
  optional `.scarpa` file-association section (HKCU `Software\Classes`), uninstaller that
  removes only install files and its own registry keys. `SCARPA_REQUIRE_NSIS=1` turns a
  missing `makensis` into an error (release workflow sets it; CI installs NSIS via
  Chocolatey in the setup action).
- Optional Authenticode: `SCARPA_WINDOWS_CERT_PFX_BASE64` + `SCARPA_WINDOWS_CERT_PASSWORD`
  (and optional `SCARPA_WINDOWS_TIMESTAMP_URL`, default DigiCert) drive `signtool.exe` over
  payload binaries and the installer. With no cert env, the script prints that it built an
  unsigned dev build.

### macOS (`macos-arm64`)

- `Scarpa.app/`: `Contents/MacOS/` holds the flat shipped binaries;
  `Contents/Resources/examples/` holds the examples + `gallery.json`;
  `Contents/Info.plist` is generated from `packaging/macos/Info.plist.in` with
  `CFBundleShortVersionString`/`CFBundleVersion` from `VERSION`,
  `LSMinimumSystemVersion` 15.0, `CFBundleExecutable` `scarpa-ui`, and
  `CFBundleDocumentTypes`/`UTExportedTypeDeclarations` for `.scarpa`
  (`com.scarpa.plan`).
- `scarpa-<ver>-macos-arm64.tar.gz` contains `Scarpa.app/` at its root.
- `Scarpa-<ver>-macos-arm64.dmg` is built with `hdiutil` (`UDZO`) from a staging folder
  containing `Scarpa.app` and an `/Applications` symlink.
- Optional signing: `SCARPA_MACOS_SIGN_IDENTITY` runs `codesign --force --deep --options
  runtime --timestamp`. Optional notarization: `SCARPA_MACOS_NOTARY_PROFILE` or
  `SCARPA_MACOS_NOTARY_APPLE_ID` + `SCARPA_MACOS_NOTARY_TEAM_ID` +
  `SCARPA_MACOS_NOTARY_PASSWORD` run `xcrun notarytool submit ... --wait` and
  `xcrun stapler staple` on the DMG. The release workflow optionally imports a `.p12` from
  `SCARPA_MACOS_CERT_P12_BASE64`/`SCARPA_MACOS_CERT_PASSWORD` secrets into a temporary
  keychain before packaging; with no secrets the build is unsigned.

### Linux (`linux-x64`)

- `scarpa-<ver>-linux-x64.tar.gz`: flat binaries directory + `examples/` (deterministic
  GNU tar flags when available).
- `scarpa_<ver>_amd64.deb`: built by `dpkg-deb --build --root-owner-group`; binaries and
  examples in `/usr/lib/scarpa/`, symlinks in `/usr/bin/` (`scarpa-ui`, `scarpa-loop`,
  `scarpa-speech`, `scarpa-bridge`, `scarpa-relay`, `scarpa-agent`, `scarpa-update`),
  `usr/share/applications/scarpa.desktop` (MIME `application/x-scarpa`,
  `Exec=/usr/lib/scarpa/scarpa-ui %f`), `usr/share/mime/packages/scarpa.xml`
  (`*.scarpa`, `SCMB` magic), doc copyright, and mime/desktop database refresh hooks in
  postinst/postrm. `Depends` lists glibc ≥ 2.34, xkbcommon, Wayland/X11 libs, Vulkan or
  GL, fontconfig/freetype.
- Best-effort AppImage recipe: `packaging/linux/appimage.sh` (run separately or with
  `SCARPA_BUILD_APPIMAGE=1`); it builds an AppDir and invokes `appimagetool` only when it
  and an icon (`SCARPA_APPIMAGE_ICON`) are provided, otherwise it skips with a message.
  AppImage self-update semantics remain out of scope.

## CI and release workflows

- `.github/workflows/ci.yml`: matrix `windows-latest` / `macos-15` / `ubuntu-24.04`, each
  runs the composite setup action (pinned Blood archive verified by SHA-256, Rust 1.101.0,
  LLVM/Clang, NSIS on Windows, Linux gpui packages + xvfb), then `cargo xtask ci`, then
  `cargo xtask package --skip-build`, and uploads the packaged artifacts per target.
- `.github/workflows/release.yml` on tag `v*`:
  1. `gate`: checks the tag equals `v<VERSION>`, sets up the pinned toolchain, runs
     `cargo xtask ci`.
  2. `package` (3-OS matrix): sets up, imports optional macOS certificate secret, runs
     `cargo xtask package` with `SCARPA_REQUIRE_ALL_SHIPPED=1` and
     `SCARPA_REQUIRE_NSIS=1`, with optional signing secrets passed only as environment
     variables, and uploads artifacts.
  3. `release`: downloads all artifacts into `dist/`, runs `cargo xtask manifest`, runs
     `cargo xtask sign-manifest` with `SCARPA_UPDATE_SIGNING_KEY` (fails clearly if the
     secret is absent), verifies `sha256sum -c SHA256SUMS.txt`, and publishes the GitHub
     Release (`gh release create`) with archives, installers/DMG, manifest, signature and
     `SHA256SUMS.txt`.

Default manifest URL (`https://github.com/anirudhravipati/scarpa/releases/latest/download/scarpa-update.json`)
and on-demand update behaviour are specified in `docs/paper-loop/install-update.md`;
`cargo xtask manifest` writes the matching `scarpa.update/1` document with
`notes_url`/download URLs under `https://github.com/anirudhravipati/scarpa/releases/...`.

## Local validation (Windows x64, 2027-01-01)

Toolchain on the host: Blood `0.0.23 (#5451f8f8, store vintage #ce5d0f30)`, LLVM 23.1.7,
Rust `1.101.0` (`cargo 1.101.0`). Measured on the working tree:

- `cargo xtask build` (exit 0; second run after other slices' crate edits landed):
  `loop/src/build_info.blood` generated (`0.1.0`); Blood built `build/scarpa-loop.exe`
  (`scarpa.loop.main.main`); `cargo build --release` succeeded for `sense`, `eval`,
  `trace`, `ui`, `relay`, `agent`, `speech`, `bridge` and `update`; all ten binaries
  copied flat into `build/`: `scarpa-agent.exe` 7,773,184 B, `scarpa-bridge.exe`
  8,447,488 B, `scarpa-eval.exe` 2,037,760 B, `scarpa-loop.exe` 1,367,552 B,
  `scarpa-relay.exe` 5,054,976 B, `scarpa-sense.exe` 813,056 B, `scarpa-speech.exe`
  3,262,464 B, `scarpa-trace.exe` 2,119,680 B, `scarpa-ui.exe` 15,714,816 B,
  `scarpa-update.exe` 3,539,968 B.
- `cargo xtask ci` → **exit 0, `xtask ci: OK`** (final run log `build/xtask-ci-final.log`):
  - `blood check --all-errors` → `ok: check`;
  - `blood test --engine native --timeout 180` → `109 of 109 passed` (the pre-existing
    `plan_tests.blood` version assertion still passes via the dispatcher, see frozen-oracle
    note above);
  - `cargo test` all nine crates: **958 passed, 0 failed** across 85 test binaries —
    sense 100, eval 75, trace 90, ui 101, relay 152, agent 159, speech 197, bridge 38,
    update 46 (including the project's own version/portability tests for agent, relay,
    speech, bridge, update and ui);
  - `scarpa-eval`: `TOTAL 9 scenarios: 9 passed, 0 failed; 106 steps`,
    `RESULT: PASS`, report written to `build/eval-report.json`;
  - version smoke: all seven shipped binaries printed
    `<name> 0.1.0 (x86_64-pc-windows-msvc)` with exit 0 and empty stderr.
- `cargo xtask package --skip-build` → exit 0: staged 7 shipped binaries + 9 examples
  (with normalized `gallery.json`, root `honesty` note and metadata preserved) into
  `dist/payload/windows-x64/`; wrote `dist/scarpa-0.1.0-windows-x64.zip` containing the
  seven `.exe` files at the archive root and `examples/` with the nine `.scarpa` plans +
  `gallery.json`; printed `makensis not found: skipped NSIS installer (portable zip built)`
  (this host has no `makensis`; the release workflow sets `SCARPA_REQUIRE_NSIS=1` and
  installs NSIS).
- `cargo xtask manifest` / `sign-manifest` — exercised on a temporary `dist/` with dummy
  9.9.9 artifacts: `scarpa-update.json` written with `scarpa.update/1`, three target rows
  (URL/SHA-256/size) and matching `SHA256SUMS.txt`; signing with a test 32-byte Ed25519
  seed wrote exactly 128 lowercase hex characters (no trailing newline) to
  `scarpa-update.json.sig` and refreshed `SHA256SUMS.txt` (including the `.sig` row);
  running without `SCARPA_UPDATE_SIGNING_KEY` exited 1 with
  `SCARPA_UPDATE_SIGNING_KEY is not set: cannot sign scarpa-update.json ...`.
- Shell scripts pass `bash -n` syntax checks (Git Bash). macOS/Linux packaging paths could
  not be executed on this Windows host; macOS `.app`/DMG/notary and Linux `.deb`/tar/desktop
  outputs are implemented per the contract and left to the macOS 15 / Ubuntu 24.04 CI
  matrix.

Known limits: Windows Authenticode and macOS Developer ID/notarization are hooks only until
certificates exist; Linux arm64, Windows arm64, macOS x64, musl and 32-bit are not built;
the AppImage recipe is best effort; NSIS is optional on developer machines without
`makensis`.
