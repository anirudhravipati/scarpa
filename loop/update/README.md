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

- Manifest schema `scarpa.update/1`, detached lowercase-hex Ed25519 signature over the exact
  manifest bytes (`<manifest>.sig`). Public key: `SCARPA_UPDATE_PUBKEY` (hex/base64, tests/dev)
  else the build-time embedded key.
- Data dir (default platform table; `--data-dir` overrides): `state.json`, `boot-ok.json`,
  `staged/<version>/{staged.json,manifest.json,manifest.json.sig,payload/}`.
- Install root: Windows/Linux directory containing `bin/`; macOS directory containing
  `Scarpa.app/` (default `~/Applications`).
- `boot-ok.json` is written by the new UI (or `scarpa_update::write_boot_ok`) once its first
  frame is up: `{"schema":"scarpa.update.boot-ok/1","version":"<ver>","at":"<utc>"}`.
- Exit codes: 0 success, 1 typed failure `scarpa-update for <path/url>: <reason>`, 2 usage
  `scarpa-update for usage: <reason>`.
