# scarpa-update

Signed on-demand updater for Scarpa (library `scarpa_update` + CLI `scarpa-update`).
Normative contract: `docs/paper-loop/install-update.md` ("Update artifact and manifest",
"`scarpa-update` crate"). Build report and honest limits: `docs/research/update-build.md`.

```powershell
# From loop/update (dot-source scripts/env.ps1 first)
cargo test
cargo build --release
```

Quick CLI tour:

```text
scarpa-update --version
scarpa-update check --manifest URL_OR_PATH [--current VER] [--target ID] [--channel CH] [--json]
scarpa-update download --manifest URL_OR_PATH --data-dir DIR [--target ID] [--json]
scarpa-update install --data-dir DIR --install-dir DIR [--relaunch] [--wait] [--json]
scarpa-update status --data-dir DIR --install-dir DIR [--json]
scarpa-update rollback --data-dir DIR --install-dir DIR [--json]
scarpa-update keygen --out-key FILE [--force] [--json]
scarpa-update sign FILE --key FILE [--out FILE] [--json]
scarpa-update apply ...   # internal worker, hidden from main --help; see `apply --help`
```

- Supported targets (4): `windows-x64` (zip, flat binaries), `macos-arm64` (tar.gz with
  `Scarpa.app/`), `linux-x64` and `linux-arm64` (tar.gz, flat binaries; same `bin/` layout
  and Linux defaults). `target_for_platform("linux","aarch64")` maps to
  `("linux-arm64","aarch64-unknown-linux-gnu")`.
- Manifest schema `scarpa.update/1`, detached lowercase-hex Ed25519 signature over the exact
  manifest bytes (`<manifest>.sig`). Public key: `SCARPA_UPDATE_PUBKEY` (hex/base64, tests/dev
  override) else the committed project update public key embedded at build time
  (`2ce8823d9b7788f191c3054ea9d5298befe05ac955ee545ffa7be06b5735fa92`; private half only in
  the CI secret `SCARPA_UPDATE_SIGNING_KEY`).
- Channels: the manifest `channel` must match `--channel` (default `stable`). `stable` refuses
  pre-release versions (`-alpha`/`-beta`/`-rc`); `beta` accepts pre-release and stable versions.
- Data dir: `--data-dir` > non-empty `SCARPA_UPDATE_DATA_DIR` env > platform default
  (`%LOCALAPPDATA%\Scarpa\updates`, `~/Library/Application Support/Scarpa/updates`,
  `$XDG_DATA_HOME/scarpa/updates` or `~/.local/share/scarpa/updates`). It holds `state.json`,
  `boot-ok.json`, `staged/<version>/{staged.json,manifest.json,manifest.json.sig,payload/}`.
- Install root: Windows/Linux directory containing `bin/`; macOS directory containing
  `Scarpa.app/` (default `~/Applications`).
- `boot-ok.json` lives at `<data-dir>/boot-ok.json` and is written by the new UI (or
  `scarpa_update::write_boot_ok`) once its first frame is up:
  `{"schema":"scarpa.update.boot-ok/1","version":"<ver>","at":"<utc ISO8601 Z>"}`.
  Every UI process the apply worker relaunches (new version and the previous version
  after rollback) receives `SCARPA_UPDATE_DATA_DIR=<resolved data_dir>` in its environment
  so the marker lands in the same data dir even for a custom `--data-dir`.
- Exit codes: 0 success, 1 typed failure `scarpa-update for <path/url>: <reason>`, 2 usage
  `scarpa-update for usage: <reason>`.
