# packaging/

Platform packaging scripts invoked by `cargo xtask package`. They consume the staged
flat payload produced by xtask (`dist/payload/<target>/`): shipped binaries at the
payload root plus `examples/` with the nine starter plans and a generated
`gallery.json`.

The payload layout matches the updater's `Layout` contract:

| Target | Update payload artifact | Installed layout | Script / outputs |
| --- | --- | --- | --- |
| `windows-x64` | `scarpa-<ver>-windows-x64.zip` (flat: binaries + `examples/` at zip root) | NSIS installs the flat payload into `%LOCALAPPDATA%\Programs\Scarpa\bin` (`Layout::FlatBin`: `<install_root>/bin` swapped with `bin.previous`); shortcut, `.scarpa` association and icon use `$INSTDIR\bin\scarpa-ui.exe`; uninstaller stays at `$INSTDIR\Uninstall.exe` | `windows/package.ps1`, `windows/installer.nsi` → zip + `Scarpa-<ver>-windows-x64-setup.exe` (NSIS when `makensis` exists) |
| `macos-arm64` | `scarpa-<ver>-macos-arm64.tar.gz` (archive root contains `Scarpa.app/`) | `Scarpa.app/` at the install root (`Layout::MacApp`: `<install_root>/Scarpa.app`, default `~/Applications/Scarpa.app`; `Contents/MacOS/scarpa-ui`) | `macos/package.sh`, `macos/Info.plist.in` → tar.gz + `Scarpa-<ver>-macos-arm64.dmg` |
| `linux-x64` | `scarpa-<ver>-linux-x64.tar.gz` (flat: binaries + `examples/` at archive root) | Manual install: extract into `~/.local/share/scarpa/bin` (`<install_root>=~/.local/share/scarpa`). `.deb` is package-manager-managed: payload in `/usr/lib/scarpa/bin`, `/usr/bin/*` symlinks to `../lib/scarpa/bin/*`, desktop `Exec=/usr/lib/scarpa/bin/scarpa-ui %F` | `linux/package.sh` (+ `scarpa.desktop`, `scarpa.xml`, `appimage.sh`) → tar.gz + `scarpa_<ver>_amd64.deb` |
| `linux-arm64` | `scarpa-<ver>-linux-arm64.tar.gz` (flat: binaries + `examples/` at archive root) | Same `Layout::FlatBin` layout/paths as `linux-x64` (`/usr/lib/scarpa/bin`, `~/.local/share/scarpa/bin` manual extract) | Same `linux/package.sh` with target `linux-arm64` → tar.gz + `scarpa_<ver>_arm64.deb` (`Architecture: arm64`) |

Linux notes:

- `linux/package.sh` takes an optional 4th target/arch argument
  (`linux-x64|x64|amd64|x86_64` → deb arch `amd64`; `linux-arm64|arm64|aarch64` → deb
  arch `arm64`; default `$SCARPA_TARGET_ID` or `linux-x64`). Artifact names include the
  target (`scarpa-<ver>-linux-arm64.tar.gz`) and deb arch (`scarpa_<ver>_arm64.deb`), and
  the control file writes `Architecture: amd64|arm64`. `linux-x64` output is unchanged.
- `linux/appimage.sh` accepts the same target/arch argument, sets `ARCH=x86_64` or
  `aarch64` for `appimagetool`, and defaults its output name to
  `Scarpa-<ver>-<linux-x64|linux-arm64>.AppImage`.
- The `.deb` install root `/usr/lib/scarpa` has the updater `bin/` layout, but it is
  owned by dpkg. Running `scarpa-update install --install-dir /usr/lib/scarpa` requires
  root and bypasses the package manager (dpkg would no longer track the swapped `bin/`);
  prefer package-manager upgrades for the `.deb` install.
- AppImage (`appimage.sh`, best effort) uses the same `/usr/lib/scarpa/bin` payload and
  `AppRun` path; AppImage self-update semantics are out of scope.
- CI builds/tests `linux-arm64` natively on the GitHub `ubuntu-24.04-arm` runner (not via
  QEMU in this repository; the pinned Blood arm64 archive is cross-built/QEMU-smoked
  upstream). `linux-arm64` is not built or executed on the Windows dev host.

Packaging scripts run their own layout checks before succeeding (zip flat root for
Windows, `Scarpa.app/Contents/MacOS/scarpa-ui` in the macOS tar.gz root, deb
`/usr/lib/scarpa/bin/scarpa-ui` + symlink + desktop Exec on Linux for both `amd64` and
`arm64`). `tools/xtask` also carries unit tests asserting these packaging layouts and the
four-target (`windows-x64`, `macos-arm64`, `linux-x64`, `linux-arm64`) artifact mapping.

Signing hooks are opt-in through environment variables only (never keys or certificates in
the repository):

- Windows Authenticode: `SCARPA_WINDOWS_CERT_PFX_BASE64`, `SCARPA_WINDOWS_CERT_PASSWORD`,
  optional `SCARPA_WINDOWS_TIMESTAMP_URL`.
- macOS: `SCARPA_MACOS_SIGN_IDENTITY`, optional `SCARPA_MACOS_NOTARY_PROFILE` or
  `SCARPA_MACOS_NOTARY_APPLE_ID` + `SCARPA_MACOS_NOTARY_TEAM_ID` +
  `SCARPA_MACOS_NOTARY_PASSWORD`.
- Release manifest: `SCARPA_UPDATE_SIGNING_KEY` (Ed25519 seed/keypair, hex or base64)
  read only by `cargo xtask sign-manifest`; `cargo xtask verify-manifest` verifies the
  result with the committed default update public key.

Flow and rationale: [`docs/research/install-build.md`](../docs/research/install-build.md).
