# Install, build, packaging and release pipeline — implementation record

Status: implementation record for `docs/paper-loop/install-update.md`,
`docs/paper-loop/start-state.md` and `docs/paper-loop/versioning.md` (2027-01-01).
This document records what was built, where each pinned input came from, and what was
measured locally. It does not widen the supported matrix or claim code signing that does
not yet exist.

## Single-source version and `--version` contract

- Repository-root [`VERSION`](../../VERSION) holds `0.1.0`; the release tag is `v<version>`.
  `VERSION` is SemVer 2.0.0 in the contract shape `MAJOR.MINOR.PATCH` with optional
  pre-release `-(alpha|beta|rc).N` (`N >= 1`, no leading zeros); build metadata (`+...`)
  is never allowed. `cargo xtask version check` enforces that shape (see
  [Versioning tooling](#versioning-tooling) below).
- Shipped Rust crates carry a `build.rs` that reads `VERSION` (fallback `0.1.0`) and bakes
  `SCARPA_VERSION` and `SCARPA_TARGET` (`TARGET` from Cargo) into the binary.
- The Blood core reads `loop/src/build_info.blood`, regenerated from `VERSION` by
  `cargo xtask build` / `cargo xtask ci` before Blood runs (the checked-in copy carries the
  same `0.1.0` value so plain `blood check` / `blood build` still work). Its target triple
  is selected at compile time from `std.os.target()`: `.Windows` →
  `x86_64-pc-windows-msvc`, `.MacOs` → `aarch64-apple-darwin`, `.Linux` →
  `x86_64-unknown-linux-gnu`. On `linux-arm64` runners `cargo xtask build`/`ci` generates
  `target_triple()` with the literal `aarch64-unknown-linux-gnu` (Blood's
  `std.os.target()` distinguishes OS only, not CPU architecture), so
  `scarpa-loop --version` and `verify_versions` agree on arm64; generation on the other
  hosts is unchanged.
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
| Linux arm64 | `blood-0.0.23-linux-arm64.tar.gz` | `d91624e00ac7560d213b17b6e0e44bd147710971a15a4fbd6985bf6efb506d7e` |

Download URL prefix: `https://github.com/anomalyco/blood/releases/download/v0.0.23/`.
`SHA256SUMS.txt` from the release has SHA-256
`94ebc7de3960f5c4b0279d58216e9520788a4a682a566a12838d08e8ea55ffbb`; the individual
digests above match it.

Archive layout (checked against Blood `docs/releasing.md` at the tag and a range read of
the Linux archive; the arm64 Linux archive uses the same tar layout as x86-64):

- Windows ZIP: `bin/blood.exe`, `bin/bdev.exe`, `share/blood/std-store-*`, root README,
  licenses, `uninstall.ps1`, `.blood-proof-mtimes`.
- Linux/macOS tar.gz: `blood`, `blood-dev`, `std-store/`, `share/`, README and licenses at
  the archive root.

`.github/actions/setup-scarpa/action.yml` takes `target` plus the expected
`blood_archive`/`blood_sha256`, first validates the target → archive/SHA-256 mapping
(`windows-x64`, `macos-arm64`, `linux-x64`, `linux-arm64`) fail-closed, then downloads the
pinned archive for the runner, verifies its SHA-256 fail-closed (PowerShell
`Get-FileHash` on Windows, `sha256sum`/`shasum -a 256` elsewhere), extracts it under
`$RUNNER_TEMP/blood`, adds `bin/` (Windows) or the root (macOS/Linux) to `GITHUB_PATH`,
and smoke-runs `blood --version`. The upstream release notes describe the Linux arm64
Blood archive as cross-built and QEMU-smoked upstream.

### Rust, LLVM/Clang and runner matrix

- Rust `1.101.0` (validated locally: `rustc 1.101.0 (4fe83d837 2026-12-22)`), installed in
  workflows with `dtolnay/rust-toolchain@1.101.0`.
- Matrix: `windows-latest` (`windows-x64`), `macos-15` (`macos-arm64`), `ubuntu-24.04`
  (`linux-x64`), `ubuntu-24.04-arm` (`linux-arm64`).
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
  `libvulkan1`, `libasound2-dev`, `xvfb`, `xauth`. The same architecture-neutral apt list
  runs on both `ubuntu-24.04` (x64) and `ubuntu-24.04-arm` (aarch64) and logs
  `dpkg --print-architecture`/`uname -m`; all listed packages exist in the native Ubuntu
  24.04 arm64 repositories.

### Linux runtime dependencies

The tarball and `.deb` target x86-64 and aarch64 glibc ≥ 2.34 (Ubuntu 24.04+ on both
architectures). gpui 0.3.0's Linux backend renders through wgpu, so the runtime needs:

- a display server: Wayland (`libwayland-client0`, `libwayland-cursor0`) or X11/XWayland
  (`libx11-6`, `libxcb1`); keyboard handling needs `libxkbcommon0` /
  `libxkbcommon-x11-0`;
- a GPU stack: Vulkan (`libvulkan1`, a Vulkan ICD such as `mesa-vulkan-drivers`) or OpenGL
  (`libgl1`, `libegl1`, Mesa drivers);
- text/font support: `libfontconfig1`, `libfreetype6`;
- optional speech: `espeak-ng` for the system TTS provider (no silent fallback; the error
  names the missing binary).

The `.deb` `Depends` field carries these (with alternatives for Vulkan/OpenGL). The tar.gz
is the flat update payload (manually extracted into `~/.local/share/scarpa/bin`); users
must supply the same runtime packages themselves.

## `tools/xtask` (`cargo xtask ...`)

Invoked from the repository root through `.cargo/config.toml`
(`xtask = "run --manifest-path tools/xtask/Cargo.toml --"`). Dependencies are pinned in
`tools/xtask/Cargo.lock` (`serde_json =1.0.157`, `sha2 =0.10.9`, `base64 =0.22.1`,
`ring =0.17.14`).

| Command | What it does |
| --- | --- |
| `ci` | Runs `version check` (SemVer + CHANGELOG check described below); regenerates Blood build info; `blood check --all-errors`; `blood test --engine native --timeout 180`; `cargo test` in each present `loop/<crate>` (`sense`, `eval`, `trace`, `ui`, `relay`, `agent`, `speech`, `bridge`, `update`, `install`; `ui` under `xvfb-run -a` on Linux when available); builds the Blood core + all Rust crates (including `loop/install`, producing `scarpa-install`/`scarpa-uninstall`) into `build/`; runs `build/scarpa-eval` (with `SCARPA_LOOP_EXE`/`SCARPA_SENSE_EXE` pointed at `build/`); checks `--version` of every built shipped binary equals `<name> <VERSION> (<target-triple>)`. |
| `build` | Regenerates `loop/src/build_info.blood`, builds `build/scarpa-loop(.exe)` with Blood, builds each Rust crate with `cargo build --release`, and copies `scarpa-<crate>(.exe)` flat into `build/`. |
| `package` | Runs `build` (unless `--skip-build`), stages `dist/payload/<target>/` with shipped binaries + the nine flattened examples + a generated normalized `gallery.json`, then invokes the platform script under `packaging/`. Host detection covers `windows-x64`, `macos-arm64`, `linux-x64` and `linux-arm64` (`aarch64`); both Linux targets call `packaging/linux/package.sh <ver> <payload> <dist> <target>` and require `scarpa-<ver>-linux-{x64,arm64}.tar.gz` + `scarpa_<ver>_{amd64,arm64}.deb`. |
| `setup [--target TARGET] [--dist DIR] [--skip-build]` | Builds the bare `scarpa-install` release stub from `loop/install`, stages the same flat payload as `package`, appends the zstd-compressed deterministic archive + `SCARPA-SETUP/1` footer through `scarpa_install::append_setup`, then independently reads the written file back with `scarpa_install::read_setup_payload` and checks footer target/version/entry count plus payload/archive SHA-256 against the append report. Writes `Scarpa-Setup-<version>-<target>` (`.exe` only for `windows-x64`) into `dist/`. `--target` defaults to the host target and must equal it (installer stubs are built natively, not cross-compiled); unknown targets are rejected. |
| `manifest` | Reads packaged archives from `dist/` (override `--dist`), requires all four target archives, writes `dist/scarpa-update.json` (`scarpa.update/1`, targets `windows-x64`/`macos-arm64`/`linux-x64`/`linux-arm64` with URL, SHA-256, size) and `dist/SHA256SUMS.txt`. Supports `--version`, `--channel`, `--published-at`, `--notes-url`, `--base-url`; `SOURCE_DATE_EPOCH` supplies the timestamp when set. |
| `sign-manifest` | Reads `SCARPA_UPDATE_SIGNING_KEY` from the environment only (32-byte Ed25519 seed or 64-byte keypair, hex or base64, or the full JSON contents of a `scarpa.update.key/1` `scarpa-update keygen` key file; key-file private_key/public_key consistency is checked), signs the exact bytes of `dist/scarpa-update.json` with Ed25519 (`ring`), writes lowercase hex (128 chars, no trailing newline) to `dist/scarpa-update.json.sig`, and refreshes `dist/SHA256SUMS.txt`. Fails with a clear error naming `SCARPA_UPDATE_SIGNING_KEY` when the env secret/variable is missing, empty or malformed. |
| `verify-manifest [--manifest FILE] [--sig FILE] [--pubkey KEY]` | Verifies `dist/scarpa-update.json` (or `--manifest`) against its detached signature (default `<manifest>.sig`) with the committed default update public key: `DEFAULT_PROJECT_PUBKEY` parsed from `loop/update/build.rs` (fixed fallback `2ce8823d9b7788f191c3054ea9d5298befe05ac955ee545ffa7be06b5735fa92` if the source file cannot be read); `--pubkey` overrides for tests/dev. Exits 1 naming the compared key when the signature does not verify (mismatched `SCARPA_UPDATE_SIGNING_KEY` or tampered manifest). |
| `version` / `version show` | Prints `VERSION` plus the git short commit when available (`0.1.0 (cbcda8d)`), or just the version outside a git checkout. |
| `version check [--tag TAG]` | Validates `VERSION` against the SemVer contract shape. With `--tag TAG`: asserts `TAG == v<version>` and requires the exact `## [<version>]` heading in `CHANGELOG.md`. Without `--tag` (CI on `main`): accepts the exact `## [<version>]` heading, or `## [Unreleased]` while the release is still being prepared (a tag release still requires the exact section). |
| `version bump <major\|minor\|patch>` / `version bump pre <alpha\|beta\|rc>` | Rewrites `VERSION` atomically via a same-directory temp file + rename (Windows removes the old target first) and prints `old → new` plus the changelog/tag reminder. Numeric bumps drop any pre-release and increment the chosen component; `pre <channel>` keeps the base version and increments the same channel's number (`-beta.1` → `-beta.2`) or starts `-<channel>.1` from a stable version or another channel (`-beta.2` + `pre rc` → `-rc.1`). |
| `release-notes [--version VER] [--out FILE]` | Extracts the `CHANGELOG.md` section body for `VER` (default `VERSION`): text after `## [VER]` until the next `## [` heading, trimmed of surrounding blank lines and trailing link-reference definitions. Writes to `FILE` (creating parents) or stdout. Missing heading exits 1 with `CHANGELOG.md has no '## [<ver>]' heading`. |

### Release channel and signature verification

- `cargo xtask manifest --channel CH` writes `channel` into `scarpa-update.json`.
  `release.yml` derives it from the release version: `beta` for `-alpha.N` / `-beta.N` /
  `-rc.N` versions (matching the prerelease `--prerelease` flag) and `stable` otherwise, so
  a prerelease tag never publishes a manifest labelled `stable`.
- After signing, `release.yml` runs `cargo xtask verify-manifest`, which checks the
  signature with the committed default update public key `DEFAULT_PROJECT_PUBKEY` parsed
  from `loop/update/build.rs` (`2ce8823d9b7788f191c3054ea9d5298befe05ac955ee545ffa7be06b5735fa92`;
  the fixed fallback in xtask is the same value). A
  `SCARPA_UPDATE_SIGNING_KEY` secret whose key does not match that committed default fails
  the release job before `SHA256SUMS.txt` verification, release-notes extraction or
  publishing. The release job also has an explicit guard step with a `::error::` message
  when the signing secret is empty, and `sign-manifest` itself names
  `SCARPA_UPDATE_SIGNING_KEY` on a missing/empty/malformed value.
- The updater's own `scarpa-update check --manifest dist/scarpa-update.json --sig
  dist/scarpa-update.json.sig` verifies with the same embedded key; `verify-manifest`
  does the equivalent with `ring` without needing a built updater binary.

### Versioning tooling

`tools/xtask/src/main.rs` also carries pure-Rust versioning helpers with unit tests
(`cargo test --manifest-path tools/xtask/Cargo.toml`):

- `SemVer` parsing implements `MAJOR.MINOR.PATCH(-(alpha|beta|rc).N)?` exactly: numeric
  core with no leading zeros, pre-release channel one of `alpha`/`beta`/`rc`, pre-release
  number `>= 1` without leading zeros, no extra dot/hyphen segments, no build metadata
  (`+...`), no whitespace or `v` prefix. `read_version` validates `VERSION` through the
  same parser, so `build`/`package`/`manifest`/`ci` refuse a malformed `VERSION` too.
- `version bump` atomic rewrite writes `VERSION` with a trailing `\n` to
  `.VERSION.tmp-<pid>` in the repo root, flushes, and renames over `VERSION` (no temp file
  left on success or failure). The printed reminder names the next steps: move
  `## [Unreleased]` entries under `## [<new>] - YYYY-MM-DD`, add a fresh
  `## [Unreleased]`, commit as `Release v<new>`, create annotated tag `v<new>`, push both.
- `release-notes` is the single source of GitHub Release notes: the section body is read
  from `CHANGELOG.md`; no second hand-written copy is kept in the workflow.
- `xtask ci` runs `version check` before Blood/cargo work; the existing `verify_versions`
  step remains the binary `--version` smoke test against `VERSION`.
- Unit tests cover accepted/rejected SemVer shapes, numeric and pre-release bumps
  (including channel switches), atomic `VERSION` read/write with no temp leftovers,
  tagged vs untagged `version check` rules (tag match, exact changelog heading, Unreleased
  fallback on main), and `release-notes` section extraction boundaries/footer stripping.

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

### Native Rust setup installer (`Scarpa-Setup-*`, primary)

- `cargo xtask setup [--target T] [--dist DIR]` builds `loop/install` in release and
  produces the single-file self-extracting installer per contract
  `docs/paper-loop/installer.md`:
  - `Scarpa-Setup-<ver>-windows-x64.exe` (primary Windows installer),
  - `Scarpa-Setup-<ver>-linux-x64` and `Scarpa-Setup-<ver>-linux-arm64` executables,
  - `Scarpa-Setup-<ver>-macos-arm64` helper (offered inside the DMG and uploaded as an
    asset).
- The setup appends the deterministic `SCARPA-AR/1` archive of the same flat staged
  payload (7 shipped binaries + `examples/` + `gallery.json`; macOS assembles
  `Scarpa.app/`) compressed with zstd (level 1, default) plus the 256-byte
  `SCARPA-SETUP/1` footer; xtask verifies footer bounds, payload SHA-256 and archive
  SHA-256 by reading the file back through `scarpa_install::read_setup_payload`.
- Installed layout is exactly the updater layout: Windows/Linux `<root>/bin` +
  `install.json` + companion `scarpa-uninstall[.exe]` (`Layout::FlatBin`), macOS
  `<root>/Scarpa.app` (`Layout::MacApp`). No PowerShell/cmd/bash/NSIS runs at install
  time; unsigned until certificates exist (sign the finished `Scarpa-Setup-*`, after
  payload append).
- **Updater manifest targets are unchanged**: `scarpa-update.json` points only at
  `scarpa-<ver>-<target>.zip` / `.tar.gz` update archives, not at setup executables.
  Setup files are GitHub Release assets and are listed in `SHA256SUMS.txt` alongside
  archives, `.deb` packages, DMG and manifest/signature.

### Windows (`windows-x64`)

- `scarpa-<ver>-windows-x64.zip`: portable archive and updater payload with binaries at
  the zip root and `examples/` beside them (entries use forward slashes; no `bin/` prefix).
  `package.ps1` opens the finished zip and fails if `scarpa-ui.exe`, `scarpa-loop.exe` or
  `examples/gallery.json` is missing from the root or a `bin/` prefix appears.
- `Scarpa-Setup-<ver>-windows-x64.exe`: **primary** Windows installer built by
  `cargo xtask setup` (native Rust `scarpa-install` stub + appended payload). It installs
  the flat payload into `%LOCALAPPDATA%\Programs\Scarpa\bin` (`Layout::FlatBin`), creates
  the Start Menu shortcut, HKCU Apps & Features entry and `.scarpa` association directly
  via Win32 COM/registry (no scripts), and installs `scarpa-uninstall.exe`.
- `Scarpa-<ver>-windows-x64-setup.exe` (NSIS, `packaging/windows/installer.nsi`):
  **legacy/optional** installer, built by `package.ps1` only when `makensis` is present
  on the machine (CI/release runners do not install NSIS; `SCARPA_REQUIRE_NSIS=1` remains
  an opt-in local strictness switch). Its layout also writes `$INSTDIR\bin` and keeps
  the uninstaller at `$INSTDIR\Uninstall.exe`.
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
- `scarpa-<ver>-macos-arm64.tar.gz` contains `Scarpa.app/` at its root, matching updater
  `Layout::MacApp` (install root holds `Scarpa.app/`, default `~/Applications/Scarpa.app`;
  UI binary `Scarpa.app/Contents/MacOS/scarpa-ui`). `package.sh` lists the finished tar
  and fails unless `Scarpa.app/Contents/Info.plist`,
  `Scarpa.app/Contents/MacOS/scarpa-ui` and
  `Scarpa.app/Contents/Resources/examples/gallery.json` are present at that root.
- `Scarpa-<ver>-macos-arm64.dmg` is built with `hdiutil` (`UDZO`) from a staging folder
  containing `Scarpa.app` and an `/Applications` symlink. Pass the setup helper as the
  optional 4th argument (or `SCARPA_MACOS_SETUP_HELPER`) to
  `packaging/macos/package.sh` to copy `Scarpa-Setup-<ver>-macos-arm64` into the DMG root
  beside `Scarpa.app` (the `.tar.gz` update archive stays `Scarpa.app`-only for
  `Layout::MacApp`). The release workflow runs `cargo xtask setup`, rebuilds the DMG with
  the helper, and also uploads the helper as a standalone release asset.
- Optional signing: `SCARPA_MACOS_SIGN_IDENTITY` runs `codesign --force --deep --options
  runtime --timestamp`. Optional notarization: `SCARPA_MACOS_NOTARY_PROFILE` or
  `SCARPA_MACOS_NOTARY_APPLE_ID` + `SCARPA_MACOS_NOTARY_TEAM_ID` +
  `SCARPA_MACOS_NOTARY_PASSWORD` run `xcrun notarytool submit ... --wait` and
  `xcrun stapler staple` on the DMG. The release workflow optionally imports a `.p12` from
  `SCARPA_MACOS_CERT_P12_BASE64`/`SCARPA_MACOS_CERT_PASSWORD` secrets into a temporary
  keychain before packaging; with no secrets the build is unsigned.

### Linux (`linux-x64`, `linux-arm64`)

`packaging/linux/package.sh` takes an optional 4th target/arch argument (from xtask:
`linux-x64` or `linux-arm64`; also accepts `x64`/`amd64`/`x86_64` and
`arm64`/`aarch64`, default `$SCARPA_TARGET_ID`/`linux-x64`). `linux-x64` →
target `linux-x64`, deb arch `amd64`; `linux-arm64` → target `linux-arm64`, deb arch
`arm64`. Both use the same FlatBin install layout/paths described here.

- `scarpa-<ver>-linux-x64.tar.gz` / `scarpa-<ver>-linux-arm64.tar.gz`: flat **update
  payload** — binaries + `examples/` at the archive root (deterministic GNU tar flags when
  available). Manual install: extract into `~/.local/share/scarpa/bin` (`mkdir -p
  ~/.local/share/scarpa/bin && tar -xzf scarpa-<ver>-linux-<arch>.tar.gz -C
  ~/.local/share/scarpa/bin`), so `~/.local/share/scarpa` is a valid updater
  `Layout::FlatBin` root with `bin/scarpa-ui` and `bin/examples/`. Put
  `~/.local/share/scarpa/bin` on `PATH` (or symlink the binaries) yourself.
- `scarpa_<ver>_amd64.deb` / `scarpa_<ver>_arm64.deb`: built by `dpkg-deb --build
  --root-owner-group`; payload (binaries + `examples/`) in `/usr/lib/scarpa/bin` so
  `/usr/lib/scarpa` matches updater `Layout::FlatBin`. Symlinks in `/usr/bin/`
  (`scarpa-ui`, `scarpa-loop`, `scarpa-speech`, `scarpa-bridge`, `scarpa-relay`,
  `scarpa-agent`, `scarpa-update`) point to `../lib/scarpa/bin/<name>`;
  `usr/share/applications/scarpa.desktop` (MIME `application/x-scarpa`,
  `Exec=/usr/lib/scarpa/bin/scarpa-ui %F`); `usr/share/mime/packages/scarpa.xml`
  (`*.scarpa`, `SCMB` magic); doc copyright. The control file's `Architecture` is
  `amd64` or `arm64` matching the target. `package.sh` asserts the deb tree layout
  (binary path, examples, symlink target, desktop Exec) before building. `postinst`
  recreates the `/usr/bin` links when the package payload is present and refreshes
  mime/desktop databases; `postrm` removes `/usr/bin` links that still point into
  `/usr/lib/scarpa/bin` and refreshes the databases. `Depends` lists glibc ≥ 2.34,
  xkbcommon, Wayland/X11 libs, Vulkan or GL, fontconfig/freetype (all available for both
  architectures on Ubuntu 24.04).
  The `.deb` is package-manager-managed: `scarpa-update install --install-dir
  /usr/lib/scarpa` requires root and swaps `bin/` outside dpkg's tracking (dpkg would no
  longer own the updated files), so prefer dpkg/apt upgrades for a `.deb` install.
- Native Rust setup executables `Scarpa-Setup-<ver>-linux-x64` and
  `Scarpa-Setup-<ver>-linux-arm64` (built by `cargo xtask setup` on the matching runner)
  are the scripted/CLI installer path: default root `$XDG_DATA_HOME/scarpa` or
  `~/.local/share/scarpa`, flat payload in `<root>/bin` (`Layout::FlatBin`), `install.json`,
  desktop/MIME entries and optional `~/.local/bin/scarpa-ui` symlink
  (`docs/paper-loop/installer.md`).
- Best-effort AppImage recipe: `packaging/linux/appimage.sh` accepts the same target/arch
  argument (`ARCH=x86_64` or `aarch64`, default output
  `Scarpa-<ver>-<linux-x64|linux-arm64>.AppImage`), uses the same `/usr/lib/scarpa/bin`
  payload and `AppRun` path, builds an AppDir, and invokes `appimagetool` only when it and
  an icon (`SCARPA_APPIMAGE_ICON`) are provided, otherwise it skips with a message.
  AppImage self-update semantics remain out of scope.

## CI and release workflows

- `.github/workflows/ci.yml`: matrix `windows-latest` / `macos-15` / `ubuntu-24.04` /
  `ubuntu-24.04-arm` (targets `windows-x64`, `macos-arm64`, `linux-x64`, `linux-arm64`),
  each runs the composite setup action (validates target → pinned Blood archive/SHA-256
  mapping, restores/caches the pinned extracted Blood 0.0.23 toolchain keyed by archive
  SHA-256, Rust 1.101.0, LLVM/Clang, Linux gpui packages + xvfb on x64 and arm64 and
  reclaims unused preinstalled Linux SDKs; a best-effort Windows step excludes
  `.cargo-target`/`build`/`dist` from Defender; NSIS is no longer installed), restores the
  Cargo registry/git + shared `.cargo-target` cache, then runs
  `cargo xtask ci --release-tests`, then `cargo xtask package --skip-build`, then
  `cargo xtask setup --skip-build --target <target> --dist dist`, and uploads the packaged
  artifacts plus `Scarpa-Setup-*` per target. `concurrency` cancels superseded runs per
  ref; `paths-ignore` skips docs-only pushes/PRs (`docs/**`, `*.md`) — the release workflow
  is tag-only and unaffected.
- `.github/workflows/ci.yml`: `cargo xtask ci` runs `version check` first (untagged;
  current `VERSION` plus `## [Unreleased]` or `## [<version>]` in `CHANGELOG.md`). With
  `--release-tests` (or `SCARPA_CI_RELEASE_TESTS=1`) all ten crate test suites run under
  `cargo test --release`, sharing the release artifacts already needed for eval, version
  smoke, packaging and setup; CI jobs also use one shared
  `CARGO_TARGET_DIR=${{ github.workspace }}/.cargo-target`, `CARGO_INCREMENTAL=0`, and the
  CI gate overrides `CARGO_PROFILE_RELEASE_LTO=off` / `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`
  (release package jobs keep the repository's thin-LTO profile).
- `.github/workflows/release.yml` on tag `v*`:
  1. `gate`: sets up the pinned toolchain, restores the Cargo/Blood caches, runs
     `cargo xtask version check --tag "$GITHUB_REF_NAME"` before any build (SemVer shape,
     tag == `v<VERSION>`, exact `## [<version>]` CHANGELOG heading), then
     `cargo xtask ci --release-tests` (fast gate profile override, not published).
  2. `package` (four-target matrix: `windows-latest`, `macos-15`, `ubuntu-24.04`,
     `ubuntu-24.04-arm`): sets up, restores the shared Cargo/Blood caches, imports optional
     macOS certificate secret, runs `cargo xtask package` with
     `SCARPA_REQUIRE_ALL_SHIPPED=1` (keeping thin-LTO release binaries), builds the native
     setup with `cargo xtask setup --skip-build --target <target> --dist dist`, on macOS
     rebuilds the DMG with the setup helper, with optional signing secrets passed only as
     environment variables, and uploads artifacts including `Scarpa-Setup-*` (NSIS is not
     installed or required in CI/release; the zip/tar.gz/deb/DMG outputs are kept).
  3. `release`: downloads all artifacts into `dist/`, derives the manifest channel
     (`beta` for `-alpha.N` / `-beta.N` / `-rc.N` versions, `stable` otherwise) and runs
     `cargo xtask manifest --channel <channel>` (manifest targets remain the zip/tar.gz
     update archives, never setup executables), checks `SCARPA_UPDATE_SIGNING_KEY`
     explicitly with a `::error::` message naming the secret before signing, runs
     `cargo xtask sign-manifest` (which also reports the missing secret clearly), runs
     `cargo xtask verify-manifest` to confirm the signature verifies with the committed
     default update public key, verifies `sha256sum -c SHA256SUMS.txt` (which now lists
     `Scarpa-Setup-*` and `.deb` assets too), runs
     `cargo xtask release-notes --version "$(cat VERSION)" --out dist/release-notes.md`,
     and publishes the GitHub Release with `gh release create --notes-file
     dist/release-notes.md` (no `--generate-notes` copy). Tags whose version has
     `-alpha.N` / `-beta.N` / `-rc.N` pass `--prerelease`; stable versions do not.

### CI speedups and measured timings (2027-01-01/02)

Implemented from `docs/research/ci-speed.md` after the v0.1.0 release (public repo,
standard 4 vCPU/16 GB Linux/Windows runners):

- **Release-profile tests**: `cargo xtask ci --release-tests` / `SCARPA_CI_RELEASE_TESTS=1`
  runs `cargo test --release` for all ten crates; one release profile is built and reused
  for eval, version smoke, packaging and setup. Full suite verified locally on Windows:
  `cargo xtask ci --release-tests` → `xtask ci: OK` (Blood 109/109, all crate tests in
  release, eval 9/9 scenarios 106 steps, 7 version smoke binaries `0.2.0`). Release-test
  fixes were test-harness only (no product behavior weakened): UI CSD titlebar test no
  longer depends on gpui's debug-only `debug_selector` (uses a `cfg(test)`
  `on_children_prepainted` bounds probe); bridge/relay/speech banners/info expectations
  derive from the crate `VERSION` instead of hardcoded `0.1.0` or Cargo.toml package
  version.
- **Shared target + cache**: one `CARGO_TARGET_DIR=.cargo-target` per job (also used by
  `crate_release_dir`), `CARGO_INCREMENTAL=0`; `actions/cache@v4` stores
  `~/.cargo/registry`, `~/.cargo/git` and `.cargo-target` keyed by runner OS/target/
  `rust-1.101.0`/all `loop/*/Cargo.lock` + `tools/xtask/Cargo.lock` + setup action hash.
  Pinned Blood 0.0.23 extracted toolchain cached keyed by archive SHA-256. Observed cache
  sizes: Cargo 1.09 GiB (Windows), 0.87 GiB (macOS), 0.87 GiB (linux-x64), 0.85 GiB
  (linux-arm64); Blood ~0.11 GiB × 4 → ~4.1 GiB total, under the 10 GiB repo limit.
- **Concurrency/docs filters**: `ci.yml` cancels superseded runs per ref and ignores
  docs-only pushes/PRs (`docs/**`, `*.md`); confirmed owner docs commit `175db1f` created
  no CI push run while manual dispatch still runs full matrix. Release workflow stays
  tag-only, least-privilege (`contents: read`, release job `contents: write`), no secrets
  in `ci.yml`; fork PRs receive no secrets.
- **Gate profile override**: CI gate (`ci.yml` job env, `release.yml` gate only) sets
  `CARGO_PROFILE_RELEASE_LTO=off` and `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`; release
  package jobs keep the repo's `lto="thin"`, `codegen-units=1` so published binaries are
  unchanged. Local clean release-build measurements (Windows, empty target dir):
  `ui` 383.1 s / 15,807,488 B → 234.5 s / 17,311,744 B (**-38.8%** build time, +9.5% size);
  `install` 37.8 s / 754,176 B → 24.6 s / 1,100,800 B (**-34.9%** time, +346 KB).
- **Windows Defender**: best-effort `Add-MpPreference -ExclusionPath` for
  `.cargo-target`/`build`/`dist` in setup action (`continue-on-error` + try/catch no-op
  fallback).

GitHub Actions job timings (public 4 vCPU/16 GB runners; baseline run `53186907380` on
`72019ee` old flow no cache/debug tests; cold-cache new flow `53213142103` on `4479d14`;
warm-cache new flow `53215675177` manual dispatch on `175db1f`):

| Job | Baseline wall (gate step) | Cold cache wall (gate) | Warm cache wall (gate) | Warm vs baseline |
|---|---:|---:|---:|---:|
| windows-x64 | 18m33s (1064 s) | 20m07s (1124 s) | 5m42s (256 s) | **-69% wall / -76% gate** |
| macos-arm64 | 13m37s (774 s) | 16m59s (914 s) | 6m41s (335 s)* | **-51% wall / -57% gate** |
| linux-x64 | 14m22s (619 s) | 13m52s (642 s) | 6m08s (185 s) | **-57% wall / -70% gate** |
| linux-arm64 | 12m37s (661 s) | 10m18s (499 s) | 5m44s (214 s) | **-55% wall / -68% gate** |

\* macOS-arm64 warm job waited ~4m07s in the runner queue before starting (run dispatch
23:22:28 → runner start 23:32:32 → completion 23:39:13, 16m45s elapsed including queue).

Cold-cache runs pay the one-time cache save (8-40 s); warm runs restore Cargo cache in
12-41 s and `--release-tests` + shared target + fast gate profile cut gate steps from
~10-18 min to 3-6 min. Setup times vary with runner apt/network (Linux x64 139-215 s,
Linux arm64 63-71 s, macOS ~11-16 s, Windows ~23 s). Residual limits: macOS-arm64 hosted
runner capacity is sometimes constrained (release v0.1.0 required spaced `--failed`
reruns, and the warm run queued ~4 min); cache invalidation on lockfile changes pays a
cold rebuild; cold macOS was slower than baseline in the single sample (release test
setup dev-deps optimized) while warm macOS won; workspace consolidation (single
lockfile) remains Phase 2.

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
  (historical run: this host has no `makensis`; NSIS is legacy/optional now and the
  native Rust setup below is the primary Windows installer).
- `cargo xtask manifest` / `sign-manifest` — exercised on a temporary `dist/` with dummy
  9.9.9 artifacts: `scarpa-update.json` written with `scarpa.update/1`, three target rows
  (now four after adding `linux-arm64`; URL/SHA-256/size) and matching `SHA256SUMS.txt`;
  signing with a test 32-byte Ed25519
  seed wrote exactly 128 lowercase hex characters (no trailing newline) to
  `scarpa-update.json.sig` and refreshed `SHA256SUMS.txt` (including the `.sig` row);
  running without `SCARPA_UPDATE_SIGNING_KEY` exited 1 with
  `SCARPA_UPDATE_SIGNING_KEY is not set: cannot sign scarpa-update.json ...`.
- Shell scripts pass `bash -n` syntax checks (Git Bash). macOS/Linux packaging paths could
  not be executed on this Windows host; macOS `.app`/DMG/notary and Linux `.deb`/tar/desktop
  outputs are implemented per the contract and left to the macOS 15 / Ubuntu 24.04 CI
  matrix.

### Versioning follow-up (commit `cbcda8d` base, 2027-01-01)

Targeted runs on this Windows host after adding the `version` / `release-notes` tooling
and workflow wiring:

- `cargo test --manifest-path tools/xtask/Cargo.toml --offline` → **7 passed, 0 failed**
  (`semver_accepts_contract_shapes`, `semver_rejects_non_contract_shapes`,
  `numeric_bumps_work_and_drop_prerelease`,
  `pre_bumps_increment_same_channel_or_start_new_channel`,
  `version_file_reads_and_rewrites_atomically_without_leftovers`,
  `version_check_tag_semver_and_changelog_rules`,
  `changelog_section_extraction_stops_at_next_heading_and_footer`).
- `cargo xtask version` / `version show` → `0.1.0 (cbcda8d)`.
- `cargo xtask version check` (repo, untagged) → exit 0:
  `version check: OK 0.1.0 (unreleased; CHANGELOG.md has '## [Unreleased]'; a release tag requires '## [0.1.0]')`.
- `cargo xtask version check --tag v0.1.0` (repo) → exit 1:
  `version check failed: CHANGELOG.md has no '## [0.1.0]' heading (required for release tag v0.1.0)`
  — the current `CHANGELOG.md` only has `## [Unreleased]`; renaming it is the release step.
- Temporary-repo CLI exercise (`SCARPA_ROOT` with `VERSION=0.2.0` and a changelog carrying
  `Unreleased`, `## [0.2.0-beta.1] - 2027-01-02` and `## [0.2.0] - 2027-01-01`):
  `version check` and `version check --tag v0.2.0` exit 0; `--tag v0.2.0-beta.1` refused
  (`tag ... does not match VERSION 0.2.0`); `version bump pre beta` → `0.2.0-beta.1`,
  again → `0.2.0-beta.2`, `bump pre rc` → `0.2.0-rc.1`, `bump minor` → `0.3.0`; each
  printed the old → new line and changelog/tag reminder and left no temp files.
  `release-notes --version 0.2.0-beta.1 --out notes.md` wrote exactly the `### Added` /
  `### Fixed` body (heading, next section and link-reference footer excluded);
  `release-notes --version 9.9.9` exited 1 with the missing-heading error.
- `cargo xtask ci --skip-blood --skip-cargo --skip-eval` (version check + version smoke on
  this host; full crate suite not rerun here because other slices' `loop/ui` work is
  in-flight and uncommitted) → **exit 0, `xtask ci: OK`** (`build/xtask-version-smoke.log`):
  `version check: 0.1.0 (unreleased; CHANGELOG.md has '## [Unreleased]'; a release tag
  requires '## [0.1.0]')`; all seven shipped binaries in `build/` reported
  `version ok: <name> 0.1.0 (x86_64-pc-windows-msvc)`.
- `cargo xtask version check --tag` / `release-notes` / workflow steps were exercised
  locally as above; GitHub-hosted runs of `.github/workflows/release.yml` were not
  triggered from this host (no tag push), and the signing-secret error path now names
  `SCARPA_UPDATE_SIGNING_KEY` in both the workflow guard and `sign-manifest`.

### Review 010 follow-up (layout + release channel/signature verification, 2027-01-01)

- `cargo test --manifest-path tools/xtask/Cargo.toml --offline` → **10 passed, 0 failed**
  (previous 7 plus `verify_manifest_signature_accepts_matching_key_and_rejects_tampering`,
  `build_rs_default_pubkey_parser_reads_multiline_constant`,
  `packaging_layout_matches_updater_flatbin_and_macapp_contract`).
- `bash -n packaging/linux/package.sh`, `bash -n packaging/linux/appimage.sh`,
  `bash -n packaging/macos/package.sh` → exit 0 each (Git Bash); PowerShell parser check
  on `packaging/windows/package.ps1` → OK.
- Windows package smoke (`cargo xtask package --skip-build --dist <temp>`): exit 0;
  staged 7 binaries + 9 examples; `scarpa-0.1.0-windows-x64.zip` (17,606,207 B) passed the
  new zip self-check and contains seven `.exe` files at the root plus `examples/` (nine
  `.scarpa` + `gallery.json`), no `bin/` prefix; `makensis` absent so the NSIS installer
  was skipped (the installer layout is covered by the static test on `installer.nsi`:
  `SetOutPath "$INSTDIR\bin"`, shortcut/icon/open command on
  `$INSTDIR\bin\scarpa-ui.exe`, uninstaller at `$INSTDIR\Uninstall.exe`).
- Temp-dist manifest/sign/verify smoke with `VERSION 0.2.0-beta.1` and dummy archives:
  `cargo xtask manifest --dist <temp> --version 0.2.0-beta.1 --channel beta
  --published-at 2027-01-01T00:00:00Z` → exit 0, manifest written with
  `"channel": "beta"` and three target rows (four after the linux-arm64 follow-up below);
  `cargo xtask sign-manifest` with a keygen'd
  test seed → exit 0, 128-char lowercase hex signature; `cargo xtask verify-manifest
  --pubkey <test pubkey>` → exit 0 (`verified manifest signature ...`); default
  `cargo xtask verify-manifest` (committed `loop/update/build.rs` default
  `2ce8823d…`) → exit 1 with `Ed25519 verification failed (wrong key or tampered bytes)`
  and the compared key named (expected, because the smoke signed with a throwaway key);
  `build/scarpa-update.exe check --manifest ... --sig ... --current 0.1.0 --channel beta
  --target linux-x64` with `SCARPA_UPDATE_PUBKEY=<test pubkey>` → exit 0
  `update available: 0.2.0-beta.1 (current 0.1.0, channel beta, target linux-x64)`;
  without the env override → exit 1 signature failure. `sign-manifest` with no
  `SCARPA_UPDATE_SIGNING_KEY` → exit 1 naming the secret and how to configure it.
- Linux/macOS package scripts were not executed end-to-end on this Windows host
  (dpkg-deb/hdiutil absent; Git Bash cannot create native symlinks), so their deb/AppDir
  layout checks and macOS tar listing check are syntax-checked and unit-asserted, with
  real execution left to the Ubuntu 24.04 / macOS 15 CI matrix. The earlier Linux stub run
  reached the deb layout check and was blocked only by Git Bash copying instead of
  symlinking.

### Linux arm64 follow-up (2027-01-01)

Target added per updated `docs/paper-loop/install-update.md`: `linux-arm64`, triple
`aarch64-unknown-linux-gnu`, Blood archive `blood-0.0.23-linux-arm64.tar.gz` with pinned
SHA-256 `d91624e00ac7560d213b17b6e0e44bd147710971a15a4fbd6985bf6efb506d7e`.

- `tools/xtask`: `SUPPORTED_TARGETS` now has four entries; host detection maps
  `("linux", "aarch64")` → `("linux-arm64", "aarch64-unknown-linux-gnu")`;
  `package` calls `packaging/linux/package.sh ... linux-arm64` and requires
  `scarpa-<ver>-linux-arm64.tar.gz` + `scarpa_<ver>_arm64.deb`; `manifest` writes four
  targets (`windows-x64`, `macos-arm64`, `linux-x64`, `linux-arm64`); `artifact_name`
  covers the arm64 tar.gz; `write_blood_build_info` bakes the literal
  `aarch64-unknown-linux-gnu` triple on linux-arm64 hosts (unchanged content on other
  hosts, so the checked-in `loop/src/build_info.blood` stays identical on Windows).
- `packaging/linux/package.sh`: parameterized target/arch (linux-x64 → `amd64`,
  linux-arm64 → `arm64`); artifact names include target/arch
  (`scarpa-<ver>-linux-{x64,arm64}.tar.gz`, `scarpa_<ver>_{amd64,arm64}.deb`), control
  `Architecture: ${DEB_ARCH}`; `linux-x64` output names unchanged. `appimage.sh` takes the
  same target/arch, sets `ARCH=x86_64|aarch64`, and names its output per target.
- `.github/actions/setup-scarpa`: added required `target` input and a fail-closed
  target → `blood_archive`/`blood_sha256` mapping step with all four pinned entries;
  ci.yml/release.yml pass `target`; Linux apt dependency step runs unchanged on
  `ubuntu-24.04` and `ubuntu-24.04-arm` and logs the runner architecture. ci.yml and
  release.yml matrices include `os: ubuntu-24.04-arm`, `target: linux-arm64`,
  archive/SHA above.
- Local results (Windows x64 host):
  - `cargo test --manifest-path tools/xtask/Cargo.toml --offline` → **11 passed, 0 failed**
    (added `supported_targets_and_artifacts_cover_linux_arm64`; packaging layout test now
    asserts the linux target/arch parameterization and appimage arch/output);
  - `bash -n packaging/linux/package.sh`, `bash -n packaging/linux/appimage.sh`,
    `bash -n packaging/macos/package.sh` → exit 0 each; PowerShell parser check on
    `packaging/windows/package.ps1` → OK;
  - Windows package smoke (`cargo xtask package --skip-build --dist <temp>`) → **exit 0**;
    `scarpa-0.1.0-windows-x64.zip` 17,606,207 B passed the zip layout self-check
    (7 binaries at root + `examples/`); `makensis` absent so NSIS skipped;
  - 4-target manifest smoke with dummy archives (`0.2.0-beta.1`, `--channel beta`,
    `--published-at 2027-01-01T00:00:00Z`) → **exit 0**; `scarpa-update.json` contains
    four target rows including `linux-arm64` with URL
    `.../scarpa-0.2.0-beta.1-linux-arm64.tar.gz` and matching SHA-256/size; sign +
    `verify-manifest --pubkey <test key>` → exit 0 (128-char signature verified);
  - `cargo xtask ci --skip-blood --skip-cargo --skip-eval` → **exit 0, `xtask ci: OK`**
    with version smoke on all seven built binaries (Windows `0.1.0` triple);
    `loop/src/build_info.blood` had no working-tree diff after regeneration.
- Honest arm64 status: **linux-arm64 was not built, packaged or executed on this Windows
  host** (no aarch64 cross-toolchain/QEMU run). The actual arm64 build/test/package run is
  the GitHub Actions `ubuntu-24.04-arm` matrix entry (native arm64 runner); the pinned
  Blood linux-arm64 archive is documented upstream as cross-built and QEMU-smoked. The
  Linux packaging scripts were syntax-checked and covered by unit assertions only here.

### Native Rust installer wiring follow-up (2027-01-01)

- `tools/xtask`: added path dependency `scarpa-install = { path = "../../loop/install" }`;
  `CRATES` includes `install` so `cargo xtask ci` runs `loop/install` tests and builds
  `scarpa-install`/`scarpa-uninstall` in release; added `cargo xtask setup
  [--target TARGET] [--dist DIR] [--skip-build]` (native host-target stub + staged flat
  payload + zstd append via `scarpa_install::append_setup` + independent
  `read_setup_payload` readback checking footer target/version/entry count and both
  SHA-256 digests; cross-target requests fail clearly); added unit tests
  `setup_file_names_and_target_mapping` and `release_asset_list_includes_setup_helpers`;
  `is_release_asset` now includes `Scarpa-Setup-*` helpers (extension-less Linux/macOS
  too) and `.deb` files in `SHA256SUMS.txt`.
- `.github`: `setup-scarpa` no longer installs NSIS; `ci.yml` and `release.yml` build
  `Scarpa-Setup-*` via `cargo xtask setup --skip-build --target <target> --dist dist`
  after packaging and upload them. Release package job rebuilds the macOS DMG with the
  setup helper via `packaging/macos/package.sh <ver> <payload> <dist> <helper>`;
  `SCARPA_REQUIRE_NSIS` is gone from the release workflow (NSIS `installer.nsi` remains
  as legacy/optional). Release job manifest still targets only zip/tar.gz archives;
  `verify-manifest` unchanged.
- `packaging/macos/package.sh`: optional 4th arg / `SCARPA_MACOS_SETUP_HELPER` copies
  the native setup helper into the DMG root beside `Scarpa.app`; the `.tar.gz` update
  archive remains `Scarpa.app`-only.
- Local validation (Windows x64 host, 2027-01-01):
  - `cargo test --manifest-path tools/xtask/Cargo.toml --offline` → **13 passed, 0
    failed**; `cargo test --manifest-path loop/install/Cargo.toml --offline` → **69
    passed, 0 failed** (59 unit + 10 integration, including isolated-registry Windows
    shell-integration and setup install tests).
  - `cargo xtask setup --target windows-x64` → **exit 0**: built `scarpa-install.exe`
    stub (748,544 B), staged the flat payload (7 binaries + 9 examples + gallery), wrote
    `dist/Scarpa-Setup-0.1.0-windows-x64.exe` **19,958,593 B** (stub 748,544 B;
    compressed 19,209,793 B; archive 45,384,457 B; 17 files; zstd compression); readback
    verification passed — footer + payload SHA-256
    `fe9bcbe1245076a3c0e5b5807224a923397905fccb04ef4b599af77a5f1623c4` + archive
    SHA-256 `f072aadc5f32b7d257068880bd3345bbc5fe67a05c5022517af4f9cfad87bab6` OK.
  - Ran the produced setup into a fresh temp root:
    `Scarpa-Setup-0.1.0-windows-x64.exe --dir <temp> --no-shell-integration --yes
    --json` → **exit 0**, external wall **531 ms**, internal `elapsed_ms` **216 ms**
    (`read_verify_ms` 31, `decompress_ms` 121, `extract_ms` 46, `swap_ms` 18,
    `shell_ms` 0), 17 files / 45,383,713 bytes; layout confirmed
    `<root>/bin/{scarpa-ui,scarpa-loop,scarpa-speech,scarpa-bridge,scarpa-relay,scarpa-agent,scarpa-update}.exe`,
    `<root>/bin/examples/` (9 plans + `gallery.json`), `<root>/install.json`,
    `<root>/scarpa-uninstall.exe` — matching updater `Layout::FlatBin`.
  - `bash -n packaging/linux/package.sh`, `bash -n packaging/linux/appimage.sh`,
    `bash -n packaging/macos/package.sh` → exit 0 each; PowerShell parser check on
    `packaging/windows/package.ps1` → OK; `git diff --check` clean.
  - **Not tested locally**: Linux/macOS setup builds and runtime installs (no
    Linux/macOS host; run on the CI `ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`
    matrix), macOS DMG-with-helper rebuild, and Windows shell integration in this smoke
    (deliberately `--no-shell-integration`; the crate's isolated-registry integration
    test covers shell integration in `cargo test`). Setup executables are unsigned until
    Authenticode/Developer ID certificates exist; sign the finished `Scarpa-Setup-*`
    file after payload append.

Known limits: Windows Authenticode and macOS Developer ID/notarization are hooks only until
certificates exist; `linux-arm64` is built/tested on CI `ubuntu-24.04-arm` (not on the
Windows host), Windows arm64, macOS x64, musl and 32-bit are not built; native setup
installers for Linux/macOS are built and tested on CI runners only; the AppImage recipe is
best effort; NSIS is legacy/optional on developer machines with `makensis` (CI/release use
the native Rust setup instead); package-manager `.deb` installs are not a supported target
for the in-app updater (use dpkg/apt upgrades there; updater installs use
`<install_root>/bin` for tarball/ZIP installs and `~/Applications/Scarpa.app` on macOS).
