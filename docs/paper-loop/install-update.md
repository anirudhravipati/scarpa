# Installation, packaging and update pipeline

Status: normative contract (2027-01-01). Decisions confirmed by the owner:
- Supported targets this phase: **Windows x64, macOS 15+ arm64, Linux x64, Linux arm64**.
- CI/releases: **GitHub Actions** on `github.com/anirudhravipati/scarpa`.
- Default update behaviour: **on-demand only** — no network at launch; updates are
  checked/installed only when the user asks (Preferences or `scarpa-update` CLI).
- Signing: **Ed25519-signed update manifests + SHA256SUMS now**; Windows Authenticode and
  macOS Developer ID / notarization hooks are wired in CI but optional until certificates
  exist (unsigned dev builds in the meantime).

## Supported OS matrix (decided)

| Target id | OS / runtime | Tier | Evidence / notes |
|---|---|---|---|
| `windows-x64` | Windows 10/11 x64 | Supported | Dev platform; all components build/test. Blood `windows-x64` is upstream-experimental but release + CI tested; LLVM/Clang needed at build time only. gpui 0.3.0 → DirectX 11. TTS: WinRT SAPI/OneCore. transcribe.cpp Windows x64 prebuilt. |
| `macos-arm64` | macOS 15+ Apple Silicon | Supported | Blood `macos-arm64` CI-tested release. gpui → Metal. transcribe.cpp `macos-arm64-metal` prebuilt. Requires portability pass (TTS, paths, binary discovery, rustls) and Apple Developer Program for notarization later. |
| `linux-x64` | x86-64, glibc ≥ 2.34 (Ubuntu 24.04+) | Supported | Blood `linux-x64` CI-tested release. gpui (wgpu) needs Vulkan or OpenGL and Wayland/X11 system libraries; test on oldest supported distro. transcribe.cpp `linux-x86_64` prebuilt. |
| `linux-arm64` | Linux aarch64, glibc ≥ 2.34 (Ubuntu 24.04 arm64+) | Supported | Blood `linux-arm64` release binary (`blood-0.0.23-linux-arm64.tar.gz`, cross-built + QEMU-smoked upstream). gpui (wgpu) arm64 Linux builds/tests on GitHub `ubuntu-24.04-arm` runners. transcribe.cpp ships linux-aarch64 CPU/Vulkan. Same FlatBin layout/paths as linux-x64. |
| — | Windows arm64, macOS x64, musl, 32-bit | Not supported | Blood `windows-arm64` is ABI-check cross-compile only; `macos-x64` cross-compile only; musl cross-compile only (and gpui stack assumes glibc). |
| — | Phone | OS-independent | The phone is a browser page served by the relay: iOS Safari / Android Chrome. No native mobile app. |

End users install self-contained binaries (no Blood/LLVM/Rust required).

## Cross-platform requirements (product changes)

### Paths (shared conventions; env overrides stay authoritative)

| Purpose | Windows | macOS | Linux |
|---|---|---|---|
| Settings | `%APPDATA%\Scarpa\settings.json` | `~/Library/Application Support/Scarpa/settings.json` | `$XDG_CONFIG_HOME/scarpa/settings.json` (fallback `~/.config/scarpa/settings.json`) |
| Models | `%LOCALAPPDATA%\Scarpa\models` | `~/Library/Application Support/Scarpa/models` | `$XDG_DATA_HOME/scarpa/models` (fallback `~/.local/share/scarpa/models`) |
| Update cache/state | `%LOCALAPPDATA%\Scarpa\updates` | `~/Library/Application Support/Scarpa/updates` | `$XDG_DATA_HOME/scarpa/updates` |
| Install dir | `%LOCALAPPDATA%\Programs\Scarpa` (per-user, no admin) | `/Applications/Scarpa.app` or `~/Applications/Scarpa.app` | user-chosen extracted dir (`~/.local/share/scarpa` default) or deb `/usr/lib/scarpa` |

- Existing env overrides (`SCARPA_SETTINGS_PATH`, `SCARPA_MODEL_DIR`, `SCARPA_LOOP_EXE`,
  `SCARPA_SPEECH_EXE`, ...) keep working. `SCARPA_UPDATE_MANIFEST` and
  `SCARPA_UPDATE_PUBKEY` exist for tests/dev only.
- UI (`loop/ui/src/prefs.rs`, `shell.rs`) and bridge (`loop/bridge/src/settings.rs`) must
  use these rules; `loop/speech` models-dir helper must add the macOS Application Support
  branch (currently Windows + XDG only).

### Binary discovery (installed layout)

- Shipped binaries sit flat in one directory: `scarpa-ui`, `scarpa-loop` (Blood core),
  `scarpa-speech`, `scarpa-bridge`, `scarpa-relay`, `scarpa-agent`, `scarpa-update`
  (`.exe` on Windows; inside `Scarpa.app/Contents/MacOS/` on macOS).
- Lookup order for every helper binary: explicit env override → **beside the current
  executable** (same directory) → platform bundle directory → repo `build/` (dev fallback,
  existing behaviour). Never hard-code `.exe` — use `std::env::consts::EXE_SUFFIX` /
  `EXE_EXTENSION`.
- `scarpa-sense`, `scarpa-trace`, `scarpa-eval` are developer tools and are not shipped.
- **Built-in examples:** the installers package the small starter plans beside the binaries:
  `<install>/examples/` (macOS `Scarpa.app/Contents/Resources/examples/`) containing the nine
  `.scarpa` plans from `loop/ui/examples/` and `examples/architects/` plus `gallery.json`
  (see `docs/paper-loop/start-state.md`). The UI's no-file start state lists them.

### Version

- Single source: repository-root `VERSION` file (SemVer, currently `0.1.0`). Rust crates
  read it via build script (`SCARPA_VERSION`) or workspace inheritance; Blood core gets it
  generated/baked at build time (`scarpa-loop --version` prints `scarpa-loop <version>`).
- Every shipped binary accepts `--version` and prints `<bin-name> <version> (<target-triple>)`.
- Release tag is `v<version>`.
- SemVer policy, changelog duties, format-version rules and the bump/release flow are
  specified in `docs/paper-loop/versioning.md`.

### TTS across platforms

- Keep `WindowsTts` (WinRT SAPI/OneCore) on Windows.
- Add a `SystemTts` provider used on macOS/Linux (same `TtsProvider` trait, PCM16 16 kHz
  mono output via existing `decode_wav`/`to_16k_mono`):
  - macOS: `say -v <voice> -o <tmp.wav> --data-format=LEI16@16000` (voices via `say -v ?`).
  - Linux: `espeak-ng -w <tmp.wav> -v <voice> -s 165` (voices via `espeak-ng --voices`);
    typed error naming the missing binary if not installed.
  - Temp WAVs follow the existing exclusive-private-temp-WAV rules (removed on every path).
- `scarpa-speech tts` / `voices` use the native provider on each OS automatically; no
  silent fake synthesis. Neural cross-platform TTS (Piper/Kokoro) stays deferred.

### TLS / HTTP

- Replace `ureq` `native-tls` with `rustls` (+ webpki/rustls roots) in `loop/speech`,
  `loop/agent`, `loop/bridge` so Linux builds need no OpenSSL; relay already uses rustls.
- Keep bounded bodies/timeouts/no-redirects-to-non-https rules already in place.

### Tests and gate

- Tests use platform-aware executable names and fixture scripts (`.cmd` on Windows, shell
  script or Rust-native mocks elsewhere); no test requires PowerShell on macOS/Linux.
- Build/test gate moves to a cross-platform Rust `tools/xtask` (`cargo xtask ci`): Blood
  check/test/build + cargo test for `sense`, `eval`, `trace`, `ui`, `relay`, `agent`,
  `speech`, `bridge`, `update` + eval harness. `scripts/*.ps1` remain Windows dev helpers.
- Linux CI installs gpui system packages and runs UI tests under `xvfb-run` when needed.

## Update artifact and manifest

- Artifact per target (uploaded to the GitHub Release):
  - `windows-x64`: `scarpa-<ver>-windows-x64.zip` (flat binaries directory).
  - `macos-arm64`: `scarpa-<ver>-macos-arm64.tar.gz` containing `Scarpa.app/`.
  - `linux-x64`: `scarpa-<ver>-linux-x64.tar.gz` (flat binaries directory) + `scarpa_<ver>_amd64.deb`.
  - `linux-arm64`: `scarpa-<ver>-linux-arm64.tar.gz` (flat binaries directory) + `scarpa_<ver>_arm64.deb`.
- Manifest `scarpa-update.json` (also written as release asset):

```json
{
  "schema": "scarpa.update/1",
  "version": "0.2.0",
  "channel": "stable",
  "published_at": "2027-01-01T00:00:00Z",
  "notes_url": "https://github.com/anirudhravipati/scarpa/releases/tag/v0.2.0",
  "targets": {
    "windows-x64": {"url": "https://...zip", "sha256": "<64 hex>", "size": 123},
    "macos-arm64": {"url": "https://...tar.gz", "sha256": "<64 hex>", "size": 123},
    "linux-x64": {"url": "https://...tar.gz", "sha256": "<64 hex>", "size": 123},
    "linux-arm64": {"url": "https://...tar.gz", "sha256": "<64 hex>", "size": 123}
  }
}
```

- Detached signature `scarpa-update.json.sig`: lowercase hex Ed25519 signature over the
  exact manifest bytes. Public key is embedded at build time (`SCARPA_UPDATE_PUBKEY`, hex
  or base64; default in repo is the project update key). Private key never enters the repo
  — it is a GitHub Actions secret (`SCARPA_UPDATE_SIGNING_KEY`), accepted as a 32-byte
  Ed25519 seed (or 64-byte keypair) in hex/base64 or as the full JSON contents of a
  `scarpa-update keygen` key file (`scarpa.update.key/1`). `scarpa-update keygen` /
  `scarpa-update sign` are the release tooling.
- SHA-256 sums in `SHA256SUMS.txt` accompany every release.
- Default manifest URL (overridable in settings `updates.manifest_url` or CLI `--manifest`):
  `https://github.com/anirudhravipati/scarpa/releases/latest/download/scarpa-update.json`
  (stable). Beta channel would use a `beta` prerelease tag manifest; client rejects a
  manifest whose `channel` differs from the requested channel.

## `scarpa-update` crate (`loop/update`)

Library + CLI, typed errors `scarpa-update for <path/url>: <reason>` (exit 1) and usage
(exit 2), `--json` on every query command. Bounded: manifest ≤ 256 KiB, artifact ≤ 256 MiB,
connect/total timeouts, max 5 HTTPS redirects, cancel token; no telemetry; network only on
explicit `check`/`download`.

Commands (draft, implementer may refine flags but keep semantics):
- `scarpa-update --version`
- `scarpa-update check [--manifest URL|PATH] [--current VER] [--target ID] [--channel CH] [--json]`
  — fetch + verify signature before trusting content; compare SemVer; report
  `up_to_date | available {version, notes_url, size, sha256}`; refuses downgrade/garbage.
- `scarpa-update download [--manifest ...] [--install-dir DIR] [--json]`
  — download artifact with size cap, verify size + sha256 + signature, extract safely
  (no absolute/`..`/symlink entries; bounded file count/size) into
  `<data>/updates/staged/<version>/`, write `staged.json`; atomic; failures leave previous
  staged state intact and no partial files.
- `scarpa-update install [--install-dir DIR] [--relaunch] [--json]`
  — mark staged version as pending and spawn a detached apply worker (`scarpa-update apply`)
  after the current UI exits (short timeout if it does not); worker swaps the payload:
  - Windows/Linux: `bin/` → `bin.previous/`, staged payload → `bin/` (staged copied to a
    sibling `bin.next/` inside the install root first so the final rename is same-volume
    and atomic).
  - macOS: `Scarpa.app` → `Scarpa.previous.app`, staged `Scarpa.app` copied to a sibling
    `.next.app` then renamed into place. Same parent directory required.
  - Writes `state.json` (`current`, `previous`, `pending_boot`), relaunches if asked.
  - First-launch health: the new UI writes a `boot-ok` marker (version + time) once the
    first frame is up. The worker waits up to 20 s for it; if the new process exits or no
    marker appears, it swaps back to `previous`, records `rollback_reason`, and relaunches
    the previous version. `scarpa-update status` reports staged/pending/current/previous
    /last rollback honestly.
- `scarpa-update rollback [--install-dir DIR] [--json]` — manual swap back to previous.
- `scarpa-update keygen --out-key FILE` / `sign FILE --key FILE` (dev/release tooling).
- `scarpa-update apply ...` — internal worker entry (hidden from help, documented for tests).

Safety rules: never apply while the UI process is running; never touch user plans,
settings, models or `.scarpa-agent`/`.scarpa-bridge` data; refuse if staged payload target
version != manifest version; path-confined operations; atomic pointer/state writes;
idempotent apply; clean staging on success/failure/cancel; rollback must always be
available after a successful swap.

## Packaging and CI

- **End-user installer:** native single-file self-extracting Rust installer
  (`scarpa-install`) per target — fast, no PowerShell/NSIS/bash at install time; see
  `docs/paper-loop/installer.md`.
- `tools/xtask` (Rust): `cargo xtask ci`, `cargo xtask build`, `cargo xtask package`,
  `cargo xtask manifest`, `cargo xtask sign-manifest`, `cargo xtask setup`. Packaging
  scripts under `packaging/` invoked by xtask:
  - Native Rust self-extracting setup installers built by `cargo xtask setup`:
    `Scarpa-Setup-<ver>-windows-x64.exe` is the **primary Windows installer**;
    `Scarpa-Setup-<ver>-linux-{x64,arm64}` executables; `Scarpa-Setup-<ver>-macos-arm64`
    helper included in the DMG and uploaded as an asset. Update manifest targets stay the
    zip/tar.gz archives; setup files are release assets in `SHA256SUMS.txt`. Unsigned
    until cert exists.
  - Windows: portable zip + legacy per-user NSIS installer
    (`Scarpa-<ver>-windows-x64-setup.exe`, built only when `makensis` is already present;
    CI/release no longer install NSIS and use the native Rust setup as primary). Start
    Menu shortcut, optional `.scarpa` file association.
  - macOS: `Scarpa.app` bundle (Info.plist with `CFBundleDocumentTypes` for `.scarpa`,
    `Info.plist` version from `VERSION`, `Contents/MacOS/` binaries) + DMG (`hdiutil`,
    optionally containing the native setup helper); optional codesign/notarytool hooks
    activated by env secrets only.
  - Linux: tarball + `.deb` (dpkg-deb) + best-effort AppImage recipe + native setup
    executables; `.desktop` file and MIME type; document Vulkan/OpenGL + Wayland/X11
    runtime deps.
- `.github/workflows/ci.yml`: matrix `windows-latest`, `macos-15` (arm64), `ubuntu-24.04`,
  `ubuntu-24.04-arm`; pinned Blood `0.0.23` release archive per OS with pinned SHA-256
  from the official release notes (linux-x86_64 `22bc7b48…`, linux-arm64 `d91624e0…`,
  macos-arm64 `f211878a…`, windows-x86_64 `5db3eb5c…`), pinned Rust, LLVM/Clang, Linux
  gpui system deps + xvfb; runs `cargo xtask ci`; builds packages on PRs as artifacts.
- `.github/workflows/release.yml` on tag `v*`: gate → build → package all four targets
  (including `Scarpa-Setup-*` native setup installers) → sign manifest with
  `SCARPA_UPDATE_SIGNING_KEY` (fail clearly if secret missing) → `SHA256SUMS.txt` →
  GitHub Release with manifest, sig, archives, native setup installers, installers/DMG.

## UI Preferences → Updates (follow-up slice, after updater crate lands)

- Shows current app + core versions, channel/source, last check result.
- `Check for updates` (explicit only), release notes link, size, download progress with
  Cancel, `Install and restart` / `Install on next exit`, staged/pending/rollback state,
  `Roll back to <version>` when a previous version exists.
- All states honest: never says installed until `status` confirms; failures become typed
  `UPDATE` Error Inbox rows; no network on launch.
- New shell commands (`UPDATES`, `UPDATE CHECK`, `UPDATE INSTALL`, `UPDATE ROLLBACK`) map to
  the same operations; agent command-registry parity for app commands is deferred with the
  existing Preferences parity gap.

## Deferred / not claimed

- Windows Authenticode and macOS Developer ID/notarization (hooks only until certificates).
- Auto-check at launch / background auto-download (explicitly chosen off; on-demand only).
- Windows arm64, macOS x64, musl builds.
- AppImage self-update semantics (tarball/deb installs use the updater directory layout).
- Neural cross-platform TTS (Piper/Kokoro); current cross-platform TTS is system voices.
- transcribe-cli engine catalog/download in Preferences (env var remains; bridge accepts
  engine path) — tracked with the ASR/TTS wiring backlog.
- Multi-user machines / system-wide installs; code-signed MSI/MSIX.
