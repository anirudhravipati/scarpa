# packaging/

Platform packaging scripts invoked by `cargo xtask package`. They consume the staged
flat payload produced by xtask (`dist/payload/<target>/`): shipped binaries at the
payload root plus `examples/` with the nine starter plans and a generated
`gallery.json`.

| Target | Script | Outputs |
| --- | --- | --- |
| `windows-x64` | `windows/package.ps1` (+ `windows/installer.nsi`) | `scarpa-<ver>-windows-x64.zip`, `Scarpa-<ver>-windows-x64-setup.exe` (NSIS when `makensis` exists) |
| `macos-arm64` | `macos/package.sh` (+ `macos/Info.plist.in`) | `Scarpa.app` inside `scarpa-<ver>-macos-arm64.tar.gz`, `Scarpa-<ver>-macos-arm64.dmg` |
| `linux-x64` | `linux/package.sh` (+ `scarpa.desktop`, `scarpa.xml`, `appimage.sh`) | `scarpa-<ver>-linux-x64.tar.gz`, `scarpa_<ver>_amd64.deb`, best-effort AppImage recipe |

Signing hooks are opt-in through environment variables only (never keys or certificates in
the repository):

- Windows Authenticode: `SCARPA_WINDOWS_CERT_PFX_BASE64`, `SCARPA_WINDOWS_CERT_PASSWORD`,
  optional `SCARPA_WINDOWS_TIMESTAMP_URL`.
- macOS: `SCARPA_MACOS_SIGN_IDENTITY`, optional `SCARPA_MACOS_NOTARY_PROFILE` or
  `SCARPA_MACOS_NOTARY_APPLE_ID` + `SCARPA_MACOS_NOTARY_TEAM_ID` +
  `SCARPA_MACOS_NOTARY_PASSWORD`.
- Release manifest: `SCARPA_UPDATE_SIGNING_KEY` (Ed25519 seed/keypair, hex or base64)
  read only by `cargo xtask sign-manifest`.

Flow and rationale: [`docs/research/install-build.md`](../docs/research/install-build.md).
