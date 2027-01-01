# scarpa-update — build report (signed on-demand updater)

Date: 2027-01-01. Host: Windows x64, worktree on C:, cargo target dir on C:
(`scripts/env.ps1`), cargo/rustc 1.101.0. Crate: `loop/update` (`scarpa-update`, lib
`scarpa_update` + bin `scarpa-update`). Normative contract:
[docs/paper-loop/install-update.md](../paper-loop/install-update.md) ("Update artifact and
manifest", "`scarpa-update` crate"). User guide: [loop/update/README.md](../../loop/update/README.md).

North-star: consulted — every status/output keeps unconfirmed or rolled-back state explicit
(unknown current, `pending_boot`, `rollback_reason`, `last_apply_error`, payload presence)
rather than claiming an update is installed before boot-ok; no scope was added.

## Review 010 follow-up + Linux arm64 (combined)

- **Real project update public key.** `build.rs` now embeds the owner's committed project
  Ed25519 public key `2ce8823d9b7788f191c3054ea9d5298befe05ac955ee545ffa7be06b5735fa92`
  (private half only in the GitHub Actions secret `SCARPA_UPDATE_SIGNING_KEY`); no
  placeholder/discarded key remains. Release builds verify real manifests with no extra
  build-time env; runtime/build-time `SCARPA_UPDATE_PUBKEY` still overrides for tests/dev.
  A test pins the constant to the committed key, checks lowercase hex/32-byte/canonical
  point shape, checks default builds embed it, and checks a fresh key's signature is
  rejected under it (without the secret no valid project signature can be produced).
- **Stable channel refuses pre-release.** `validate_manifest` and `compare_for_check`
  reject a `stable` manifest whose SemVer has a pre-release suffix (`-alpha`, `-beta.1`,
  `-rc.1`, …) with typed `VersionAt`/`version`; `beta` accepts pre-release and stable
  versions; manifest channel mismatch is still refused in both directions. Tests cover all
  pre-release forms, beta pre-release/stable, and both mismatch directions.
- **`SCARPA_UPDATE_DATA_DIR`.** `resolve_data_dir` precedence is explicit `--data-dir` >
  non-empty `SCARPA_UPDATE_DATA_DIR` > platform default (whitespace-only falls back). CLI
  tests cover env-only download/status, `--data-dir` winning over env, and empty env
  falling back to the platform default. Boot-ok format remains documented as
  `{"schema":"scarpa.update.boot-ok/1","version":"<ver>","at":"<utc ISO8601 Z>"}` at
  `<data-dir>/boot-ok.json`.
- **`linux-arm64` target support.** `SUPPORTED_TARGETS` is now 4 targets
  (`windows-x64`, `macos-arm64`, `linux-x64`, `linux-arm64`); unsupported-target errors
  list all four. `manifest::target_for_platform("linux", "aarch64")` returns
  `Some(("linux-arm64", "aarch64-unknown-linux-gnu"))` (all four platform → target/triple
  pairs mapped; `host_target()`/`host_target_triple()` use it). `archive_kind_for_target`
  maps `linux-arm64` → tar.gz; `layout_for_target` maps `linux-arm64` → `Layout::FlatBin`
  (`bin/` swap siblings, same Linux defaults/paths as `linux-x64`). Tests cover platform
  mapping, 4-target/error-message validation, arm64 tar.gz flat extraction/staging/verify,
  layout/ui-binary paths, and CLI help listing the four targets.
- **Robustness fixes from running the independent suites** (independent test files were
  not edited): RFC 3339 `published_at` validation now checks real calendar/clock ranges
  (month/day including leap years, hour/minute/second, timezone offsets); protocol-relative
  `Location: //host/path` resolves to `http://host/path` (scheme separator `//` restored);
  `find_staged_dir` validates an explicit version as a SemVer single path component and
  refuses `..`/separators/absolute/escapes; `parse_public_key` refuses non-canonical
  compressed points (`y >= p`, e.g. 32×`ff`) and non-decompressing points.
- **Relaunch env (UI feature follow-up).** `spawn_ui` always passes
  `SCARPA_UPDATE_DATA_DIR=<resolved data_dir>` (made absolute) to launched UI processes —
  both the new-UI relaunch and the previous-UI relaunch after a health rollback — so a
  custom `--data-dir` UI writes `boot-ok.json` into the same directory the worker polls
  and the UI's `SCARPA_UPDATE_DATA_DIR > platform default` resolution agrees with the
  worker. New test file `tests/relaunch_env_tests.rs` (existing test files untouched) uses a
  fake UI script that records the env var and writes the marker through it: custom data dir
  relaunch succeeds with marker/state matching, and rollback relaunch records the same
  custom data dir for both spawns.

## Outcome

Supported targets: **`windows-x64`** (zip, flat binaries), **`macos-arm64`** (tar.gz with
`Scarpa.app/`), **`linux-x64`** and **`linux-arm64`** (tar.gz, flat binaries; Linux
`FlatBin` layout and defaults are shared). Implemented, tested and built in release on this
host:

- **Ed25519 tooling**: `keygen --out-key FILE [--force]` writes a JSON key file
  (`scarpa.update.key/1`, hex public + private seed, mode 0600 on Unix), `sign FILE --key FILE
  [--out FILE]` writes lowercase-hex signature + newline to `FILE.sig` (or `--out`), and
  verification is `verify_strict` over the exact manifest bytes. Public keys parse as 64-char
  hex or base64 (32 bytes; canonical compressed Edwards point required); signatures must be
  128 lowercase hex characters. Public key resolution: explicit API argument → runtime
  `SCARPA_UPDATE_PUBKEY` → build-time embedded `SCARPA_UPDATE_PUBKEY` (hex or base64) →
  committed project update public key.
- **`check`**: fetches manifest (≤ 256 KiB) and detached signature (≤ 4 KiB) from a URL or
  local path (`--manifest`, else `$SCARPA_UPDATE_MANIFEST`, else the default GitHub release
  URL), verifies Ed25519 **before parsing/trusting content**, validates schema
  `scarpa.update/1`, SemVer, RFC 3339 `published_at` (real calendar/clock ranges), channel,
  targets (4 supported ids), URLs, 64-hex SHA-256 and `0 < size ≤ 256 MiB`. `stable` refuses
  pre-release manifest versions; `beta` accepts pre-release and stable versions; channel
  mismatch is refused. Compares SemVer (prerelease precedence, build metadata ignored):
  equal → `up_to_date`, greater → `available` (`version`, `notes_url`, `size`, `sha256`,
  `url`, `published_at`), lower → typed refusal (`refusing downgrade`); garbage versions,
  channel mismatch, missing target and unsupported target are refused.
- **`download`**: re-fetches + verifies manifest/signature, selects target (default host
  target; `--target` allowed for staging other supported targets), refuses downgrades vs
  `--current`/state current, streams the artifact to a hidden temp staging dir with the
  256 MiB cap while hashing SHA-256, verifies byte size + checksum, extracts safely (zip for
  `windows-x64`; tar.gz for `linux-x64`/`linux-arm64`/`macos-arm64`), validates payload
  layout (macOS requires `Scarpa.app/`; every target needs ≥ 1 regular file and no
  symlinks), stores exact
  manifest bytes + signature alongside `staged.json`, then atomically swaps the temp dir to
  `<data>/staged/<version>/` (existing staged version preserved until rename succeeds;
  failures/cancel remove temp and leave previous staged state intact and no partial files).
- **`install`**: selects the highest staged version (or `--version`), re-verifies staged
  signature/version/target/payload against the stored signed manifest, refuses wrong host
  target, refuses a staged version not newer than state current, refuses while `pending_boot`
  is unresolved; writes `pending` atomically into `state.json`, then spawns a detached
  `scarpa-update apply` worker (new session/process group, null stdio) or runs the worker
  in-process with `--wait` (tests/callers wanting the result). Detects the invoking UI's
  parent pid if it is named `scarpa-ui`; otherwise the worker scans process names.
- **`apply`** (hidden worker, documented in `apply --help`): idempotent (nothing pending →
  success no-op; `pending_boot` → resume health without re-swap). Re-verifies staged payload
  against its stored signed manifest and refuses staged version ≠ manifest version ≠ pending
  version. Waits up to the short UI-exit timeout (default 5 s) for the UI process to exit;
  if it is still running it records `last_apply_error`, clears pending, cleans staging and
  exits 1 **without touching the payload** (never swaps while UI runs). Copies staged payload
  to a same-parent sibling first (`bin.next/` on Windows/Linux; `Scarpa.next.app/` on
  macOS), renames old → `.previous` and next → current; writes `state.json` (`current`,
  `previous`, `pending_boot`, plus pending/rollback/error fields) atomically. With
  `--relaunch`, clears `boot-ok.json`, launches the new UI with
  `SCARPA_UPDATE_DATA_DIR=<resolved data_dir>`, and waits up to 20 s for a matching
  `<data>/boot-ok.json` (`{"schema":"scarpa.update.boot-ok/1","version":"…","at":"<utc ISO8601 Z>"}`).
  Success clears `pending_boot` and cleans staging. Early new-process exit, missing marker
  timeout, spawn failure or cancel kills the child, swaps previous back (discarding the failed
  new payload), records `rollback_reason` + `last_rollback`, relaunches the previous UI,
  cleans staging and exits 1 with a typed `Health` error naming the rollback. Without
  `--relaunch` it swaps, leaves `pending_boot` set honestly (not boot-confirmed) and cleans
  staging; a later `apply --relaunch` resumes confirmation.
- **`rollback`**: refuses while a UI process is running; swaps current ↔ previous
  symmetrically (so rollback can be reversed), updates state (`current`, `previous`,
  `rollback_reason`, `last_rollback`), clears pending/pending_boot. Refuses typed when no
  previous payload exists.
- **`status`**: JSON or human report of `current`, `previous`, `pending`, `pending_boot`,
  `staged[]` (validity/signature check problem), `rollback_reason`, `last_rollback`,
  `last_apply_error`, `boot_ok` marker (or unreadable problem), `current/previous payload
  present`, `state_present`, `target`, dirs.
- **CLI**: `--version` prints `scarpa-update <version> (<target-triple>)`; all query commands
  accept `--json` (compact JSON on stdout; errors stay typed on stderr); exit 1 typed
  `scarpa-update for <path/url>: <reason>`, exit 2 usage `scarpa-update for usage: <reason>`.
- **Safety**: path-confined extraction/copy/swap; no touching of user plans, settings,
  models, `.scarpa-agent`/`.scarpa-bridge`; atomic temp+rename state/marker/staged writes;
  clean staging on apply success/failure/cancel; rollback available after a successful swap;
  no telemetry; network only on explicit `check`/`download`.

## Dependencies (pinned in `loop/update/Cargo.toml` + `Cargo.lock`)

| crate | version | role |
|---|---|---|
| `serde` / `serde_json` | `=1.0.230` / `=1.0.157` | manifest, state, staged, status, reports |
| `sha2` | `=0.10.9` | artifact SHA-256 while streaming |
| `ed25519-dalek` | `=2.2.0` | Ed25519 keygen/sign/verify (`verify_strict`) |
| `getrandom` | `=0.3.4` | OS CSPRNG seed + temp-file suffixes |
| `base64` | `=0.22.1` | base64 public-key parsing |
| `ureq` (`rustls-no-provider`, `rustls-webpki-roots`; default features off) | `=3.6.1` | bounded HTTP/HTTPS client; manual ≤ 5 redirect loop |
| `rustls` (`ring`, `std`, `tls12`; default features off) | `=0.23.49` | TLS provider without aws-lc-rs / OpenSSL; ring default provider installed once |
| `zip` (`deflate-flate2`; default features off) | `=9.5.1` | windows-x64 archive extraction |
| `flate2` | `=1.1.11` | tar.gz decompression |
| `tar` | `=0.4.47` | linux-x64 / linux-arm64 / macos-arm64 archive extraction |
| `ctrlc` | `=3.5.4` | Ctrl+C sets the cooperative cancel token |
| `sysinfo` | `=0.31.4` | UI process detection / pid liveness (zombie-aware) |
| dev: `tempfile` | `=3.27.0` | test temp dirs |

Fetched online at first build: `ed25519-dalek 2.2.0`, `ed25519 2.2.3`, `curve25519-dalek
4.1.4`, `signature 2.2.0`, `rustls 0.23.49`, `getrandom 0.4.4` (transitive), `windows-sys
0.61.2` (transitive). Already cached: `ureq 3.6.1`, `ring 0.17.14`, `webpki-roots 1.0.12`,
`zip 9.5.1`, `flate2 1.1.11`, `tar 0.4.47`, `sysinfo 0.31.4`, `ctrlc 3.5.4`, `serde`,
`serde_json`, `sha2`, `base64`, `tempfile`, `getrandom 0.3.4`. `Cargo.lock` is committed.

## Architecture and decisions

```
loop/update/
  build.rs       VERSION (repo-root VERSION if present, else SCARPA_VERSION / crate version),
                 TARGET triple, build-time SCARPA_UPDATE_PUBKEY (else committed project key),
                 emits PROJECT_UPDATE_PUBKEY + IS_PROJECT_DEFAULT
  src/
    error.rs     UpdateError variants, kind(), exit codes, `scarpa-update for <ctx>: <reason>`
    time.rs      UTC ISO-8601 formatter + basic RFC 3339 validator (no chrono)
    semver.rs    strict SemVer 2.0.0 parser + precedence (prerelease/build rules)
    manifest.rs  scarpa.update/1 parse/validate, 4 SUPPORTED_TARGETS, target_for_platform
                 (os/arch → (target id, triple)), channel/version rule, check, CheckReport
    sign.rs      keygen/sign/verify, hex/base64 key parsing, key file read/write, sign_file
    net.rs       NetworkOptions, CancelToken, URL validation, manual redirect loop, bounded
                 fetch/file read, streaming artifact download + SHA-256
    archive.rs   safe zip / tar.gz extraction, ExtractLimits, payload layout validation,
                 copy_payload_tree
    state.rs     platform dirs (+ SCARPA_UPDATE_DATA_DIR), Layout (FlatBin incl. linux-arm64 /
                 MacApp), State/pending/pending_boot/rollback record, atomic writes, boot-ok
    stage.rs     check_update, fetch_and_verify_manifest, download_update, staged metadata,
                 verify_staged (re-verify stored manifest + version/target/size/url/payload),
                 list_staged, find_staged_dir
    process.rs   UI process detection/wait (pid or names), parent-UI detection, spawn_ui
                 (fixture scripts via cmd/sh), detached worker spawn
    apply.rs     install_update, apply_update (worker + health), rollback_update, status_update
    lib.rs       module exports, VERSION/TARGET_TRIPLE/version_line
    main.rs      CLI parsing, help (apply hidden), --json, typed errors, exit codes
  tests/         common fixture + archive/sign/manifest/check-download/lifecycle/CLI tests
```

Design choices worth recording:

- **Signature before trust.** `fetch_and_verify_manifest` reads bounded manifest + sig bytes,
  verifies Ed25519 over the exact manifest bytes, and only then parses JSON/validates fields.
  Tests pin garbage bytes + bad sig → `Signature` (not `Manifest`), tampered bytes, wrong key,
  uppercase/short/non-hex sigs, missing sig file, and verify-before-parse.
- **Downgrade context.** `UpdateError::VersionAt` anchors downgrade/garbage-current refusals
  to the manifest path/URL so the CLI line is `scarpa-update for <manifest>: version: …`.
- **Network caps/timeouts.** Manifest ≤ 256 KiB, signature ≤ 4 KiB, artifact ≤ 256 MiB
  (enforced in manifest validation and streaming), connect 20 s, response-header 30 s, idle
  body 30 s, total 30 min, per-read poll 100 ms (tests override via options/CLI flags).
  Redirects are followed manually: max 5, each tightened by URL validation (https anywhere;
  plain http only for loopback `127.0.0.1`/`localhost`/`::1` test fixtures); redirect to a
  non-HTTPS non-loopback URL is refused. Because the per-read poll timeout can fire while
  waiting for response headers under load, `open_get` retries `PerRead`/`PerWrite` ticks
  within the response-timeout budget rather than misreporting a stalled body.
- **One stalled-body rule.** Body reads check cancel, idle deadline and total deadline at
  every poll tick; timeouts are typed `Timeout`, cancel is typed `Cancelled`; callers remove
  temp staging on every error.
- **Archive safety.** Refuses absolute/drive/backslash-escaped/`..` paths, `:` anywhere,
  NUL, trailing space/dot components, Windows reserved device names, path depth/length over
  limits, duplicate normalized entries, zip encryption, zip symlink/special unix modes, tar
  symlink/hardlink/special entry types; only regular files + directories; limits checked on
  declared sizes before reading and on actual bytes while reading (2048 entries, 512 MiB
  total extracted, 256 MiB per file, 32 components, 512 path chars). Tests exercise valid
  zip/tar.gz, traversal (both separators), absolute, drive, symlink, hardlink, duplicates
  (tar raw builder; zip writer itself refuses duplicate names), entry/file/total cap limits
  via custom `ExtractLimits`, invalid archive bytes, and payload layout/copy.
- **Staging layout.** `<data-dir>` is the updates cache/state dir itself (default table:
  `%LOCALAPPDATA%\Scarpa\updates`, `~/Library/Application Support/Scarpa/updates`,
  `$XDG_DATA_HOME/scarpa/updates` or `~/.local/share/scarpa/updates`). Precedence:
  explicit `--data-dir` > non-empty `SCARPA_UPDATE_DATA_DIR` env (trimmed; empty/whitespace
  falls back) > platform default. Inside: `state.json`, `boot-ok.json`
  (`{"schema":"scarpa.update.boot-ok/1","version":"<ver>","at":"<utc ISO8601 Z>"}`),
  `staged/<version>/payload/`, `staged.json`, `manifest.json`, `manifest.json.sig`.
  Hidden `.tmp-*`/`.old-*` siblings are used for atomic directory replace and are cleaned
  on failure. `find_staged_dir(--version)` accepts only a SemVer single path component and
  refuses `..`, separators, absolute paths or escapes.
- **State schema (`scarpa.update.state/1`).** Top-level `install_dir`, `current`, `previous`,
  `pending`, `pending_boot`, `rollback_reason`, `last_rollback`, `last_apply_error`; serde
  defaults keep missing fields sane. `save_state` writes a sibling temp file, fsyncs, then
  renames over `state.json`. Status reports `state_present`; a missing state is reported as
  unknown current, not guessed from installed files.
- **Staged payload version = manifest version.** Archives as specified carry binaries, not a
  version probe. `staged.json` records `version` and `manifest_version`; download stores the
  exact verified manifest + sig; `verify_staged` re-verifies the signature, requires
  `manifest.version == staged.version == staged.manifest_version`, channel/target entry
  sha256/size/url equality, payload layout, and `install`/`apply` additionally require
  `staged.version == pending.version` and target == host. This is the implemented meaning of
  "refuse if staged payload target version != manifest version".
- **Install/apply separation.** `install` only validates + marks pending + spawns the worker
  (or runs it in-process for `--wait`). The worker guards UI exit (short timeout; default
  5 s) before any swap; the payload is copied to a same-parent `next` offering first so the
  final renames are same-volume and atomic (Windows/Linux `bin/` ↔ `bin.previous/` via
  `bin.next/`; macOS `Scarpa.app/` ↔ `Scarpa.previous.app/` via `Scarpa.next.app/`). Swap
  errors restore the old payload and remove partial `next`.
- **Health/rollback.** `boot-ok.json` is cleared before relaunch; the worker polls it and
  the child handle every 50 ms. Success requires marker version == new version. Any failure
  (spawn, early exit, timeout, cancel) kills the new child, restores previous (removing the
  failed current), writes `rollback_reason` + `last_rollback`, relaunches previous UI
  (recording `last_apply_error` if that relaunch fails), cleans staging and returns a typed
  `Health` error. With `--relaunch` omitted, the swap leaves `pending_boot` unresolved
  instead of falsely waiting/rolling back without a running UI.
- **Apply failure cleanup.** A tampered/missing staged payload, target mismatch, UI-still-
  running timeout, cancel, or swap error clears pending, records `last_apply_error`, and
  cleans the staged version dir; pre-swap failure leaves the installed payload untouched.
- **Process handling.** `sysinfo` refreshes process names/pids; zombies/dead processes count
  as exited. `--ui-pid` tests a specific pid; otherwise names default to `scarpa-ui` /
  `scarpa-ui.exe` (normalized by stripping `.exe`). `spawn_detached_worker` uses
  `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP` on Windows and `setsid` pre-exec on Unix.
  `spawn_ui` executes fixture scripts through `cmd /C` (`.cmd`/`.bat`) or `/bin/sh` (`.sh`),
  real binaries directly, and always sets `SCARPA_UPDATE_DATA_DIR` to the resolved data dir
  (absolutized when `--data-dir` is relative) in the child environment; both the new-UI
  launch and the previous-UI relaunch after rollback use the same spawn path.
- **Project update key.** `DEFAULT_PROJECT_PUBKEY` in `build.rs` is the owner's real
  project update key `2ce8823d9b7788f191c3054ea9d5298befe05ac955ee545ffa7be06b5735fa92`;
  its private half is the GitHub Actions secret `SCARPA_UPDATE_SIGNING_KEY` and never
  enters the repository. Release builds embed this committed key directly (no
  `SCARPA_UPDATE_PUBKEY` build env needed); `SCARPA_UPDATE_PUBKEY` (runtime or build-time,
  hex/base64) still overrides for tests/dev. Tests pin the constant to the committed key,
  verify its parse/shape/canonical point, verify default builds embed it, and verify a
  freshly generated key's signature is rejected under it (the secret is unavailable to
  tests, so no positive project-key signature can be produced here).
- **`--version` source.** `build.rs` reads repo-root `VERSION` when present (`0.1.0` on
  this tree), else `SCARPA_VERSION`, else the crate version; target triple comes from
  Cargo's `TARGET`. The CLI prints `scarpa-update 0.1.0 (x86_64-pc-windows-msvc)`.

## CLI reference

```
scarpa-update --version
scarpa-update check    [--manifest URL|PATH] [--sig URL|PATH] [--current VER] [--target ID]
                       [--channel CH] [--json] [--connect-timeout-ms N] [--idle-timeout-ms N]
                       [--total-timeout-ms N]
scarpa-update download [--manifest URL|PATH] [--sig URL|PATH] [--target ID] [--channel CH]
                       [--current VER] [--data-dir DIR] [--install-dir DIR] [--json]
                       [--connect-timeout-ms N] [--idle-timeout-ms N] [--total-timeout-ms N]
scarpa-update install  [--install-dir DIR] [--data-dir DIR] [--relaunch] [--version VER]
                       [--wait] [--json] [--ui-pid PID] [--ui-name NAME]...
                       [--ui-exit-timeout-ms N] [--health-timeout-ms N] [--ui-bin PATH]
scarpa-update apply    ... (hidden worker; see `apply --help`; same test overrides plus
                       --relaunch|--no-relaunch)
scarpa-update rollback [--install-dir DIR] [--data-dir DIR] [--json] [--ui-pid PID]
                       [--ui-name NAME]...
scarpa-update status   [--install-dir DIR] [--data-dir DIR] [--json]
scarpa-update keygen   --out-key FILE [--force] [--json]
scarpa-update sign     FILE --key FILE [--out FILE] [--json]
```

`--target ID` accepts `windows-x64 | macos-arm64 | linux-x64 | linux-arm64` (default: this
host via `target_for_platform`). `--channel` defaults to `stable` (refuses pre-release
versions); `beta` accepts pre-release and stable. `--data-dir` beats non-empty
`SCARPA_UPDATE_DATA_DIR`, which beats the platform default.

Exit codes: 0 success; 1 typed `scarpa-update for <path/url>: <reason>` (runtime errors with
`--json` leave stdout empty and keep the typed stderr line); 2 usage
`scarpa-update for usage: <reason>`. `--json` outputs compact JSON on stdout for check,
download, install, apply, rollback, status, keygen and sign.

## Tests and build results (measured 2027-01-01)

`cargo test --offline --no-fail-fast` (debug, loop/update): **84 passed, 0 failed, 0 ignored,
0 warnings**, exit 0 — **53 crate-owned** tests plus **31 independent-pod** tests
(`independent_tests.rs` 26 + `independent_property_tests.rs` 5; those files are read-only and
were not edited). Per target:

| target | tests | coverage |
|---|---|---|
| unit (`src/lib.rs`) | 2 | hex encode/decode errors, public-key hex/base64/bad parsing, canonical-point refusal |
| `archive_tests` | 6 | safe path rules; valid zip/tar.gz + mac app layout; linux-arm64 tar.gz flat layout + `archive_kind_for_target`; malicious zip (traversal, absolute, drive, symlink) + limits; malicious tar (traversal, absolute, drive, symlink, hardlink, duplicate) + limits; invalid bytes; copy tree |
| `check_download_tests` | 9 | loopback HTTP check + signature failures/order; 256 KiB cap, stalled manifest idle timeout, cancel token during stall; 5 redirects allowed / 6 refused / non-HTTPS + `file://` + non-loopback HTTP refused; zip staging + verify_staged + wrong key; macos tar.gz app bundle staging; **linux-arm64 tar.gz flat staging + verify**; checksum/size mismatch preserve previous staged state + no temp leftovers; malicious archive + stalled artifact timeout cleanup; downgrade/channel/missing-target/pre-cancel + atomic same-version replace |
| `cli_tests` | 7 | `--version`, help (apply hidden, `apply --help`, all 4 targets listed), usage exit 2 cases; keygen/sign/check with env pubkey + typed errors/downgrade/wrong key; HTTP check/download/status `--json` + human; install `--wait --relaunch` + status + rollback JSON; `SCARPA_UPDATE_MANIFEST` env override + `--json` error shape; **`SCARPA_UPDATE_DATA_DIR` env override + `--data-dir` precedence + empty-env fallback**; install health failure typed error + rollback status |
| `lifecycle_tests` | 12 | install `--wait --relaunch` success swap/status/idempotent apply/manual rollback + symmetric rollback; health failure (early exit) rollback + `rollback_reason`/`last_rollback`/payload restore/staging clean; health timeout (sleeping fake UI) rollback; no-relaunch `pending_boot` + resume confirm; UI-running abort untouched + UI-exits-before-timeout wait success; rollback refusals/no-state status/corrupt state; wrong target, staged version ≠ manifest version (VersionAt), tampered manifest signature, not-newer refusal; detached worker spawn (`CARGO_BIN_EXE_scarpa-update`) reaches applied; tampered staged during pending clears pending/cleans staging; atomic state writes + boot-ok roundtrip + corrupt boot-ok; macOS Layout swap/rollback/restore on any host; **linux-arm64/windows-x64/linux-x64 FlatBin layout paths** + first-install/swap/restore |
| `manifest_tests` | 9 | SemVer ordering/prerelease/build; SemVer garbage list; manifest valid + 11 validation mutations + cap; check available/up_to_date/downgrade context/prerelease/channel/missing target/garbage current/unsupported target (error lists all 4); signature verified before manifest trust (tamper/wrong key/garbage+forged sig/uppercase/missing sig); local manifest cap; base64 pubkey; **stable refuses pre-release / beta accepts pre-release+stable / channel mismatch**; **4 SUPPORTED_TARGETS + `target_for_platform("linux","aarch64") == Some(("linux-arm64","aarch64-unknown-linux-gnu"))` + arm64 manifest check** |
| `sign_tests` | 6 | sign/verify roundtrip + tamper/wrong key/uppercase/short/non-hex/empty; hex+base64 pubkey forms; key file roundtrip/overwrite refusal/force/tamper/schema; sign_file default+custom output; distinct keygen signs; **committed project pubkey constant exact-match, shape/parse, default embed, fresh-key signature rejected** |
| `relaunch_env_tests` (new) | 2 | fake UI records `SCARPA_UPDATE_DATA_DIR` and writes `boot-ok.json` through it: custom non-default `--data-dir` relaunch succeeds with marker/state in that dir; health-failure rollback relaunch gives the same custom dir to both new and previous UI spawns |
| `independent_tests` (read-only) | 26 | independent contract/adversarial suite (manifest/archive/signature/HTTP/lifecycle/CLI); all pass |
| `independent_property_tests` (read-only) | 5 | seeded bounded property tests (paths, manifest mutations, SemVer order, zip/tar trees, signature tamper); all pass |

Local fixture: tests bind a `TcpListener` on `127.0.0.1:0` and serve routes in-process
(redirects, stalls, status codes, bodies) — **no real network**. Fake processes: platform-aware
fake UI scripts (`.cmd` on Windows via `cmd /C`, `.sh` on Unix, no PowerShell required on
macOS/Linux) write `boot-ok.json`, exit immediately, or sleep; one test spawns a sleeping fake
as the UI-running guard and one exercises the detached worker path.

Release build: `cargo build --release --offline` ok, exit 0; `scarpa-update.exe` 3,549,696
bytes, SHA-256 `D02093A5D7C1C4F12481AFF4855F2286AAD8126B9AA28F918783EF30DC0C4221`;
`scarpa-update --version` → `scarpa-update 0.1.0 (x86_64-pc-windows-msvc)`.

## Deferred and not verified

- **No real network run**: no live HTTPS GitHub release, TLS handshake, redirect chain to
  GitHub, or real artifact download was exercised; all HTTP tests are loopback plain HTTP.
  rustls/ring + webpki roots compile and are wired, but HTTPS is unverified on this host.
- **No real UI process / relaunch integration**: tests use fake `.cmd` scripts; the real
  `scarpa-ui` binary, its first-frame `boot-ok` call, Windows single-instance/file-lock
  behaviour during swap, and real app-bundle permissions/signatures were not exercised.
  The `SCARPA_UPDATE_DATA_DIR` relaunch environment contract is covered by fake UI scripts
  in `relaunch_env_tests.rs`.
- **macOS/Linux runtime untested on this Windows host**: macOS app-bundle extraction and
  swap/rollback/restore functions are unit-tested on temp dirs (`Layout::MacApp`);
  linux-arm64/linux-x64 tar.gz flat staging and `Layout::FlatBin` are unit/integration
  tested on temp dirs; but no macOS, Linux x64 or Linux arm64 host ran the binary on this
  host; Unix `setsid` worker detach and `.sh` fake UI path were not run here. `linux-arm64`
  is now a supported target in code/manifest/layout; Windows arm64, macOS x64 and musl
  remain unsupported per contract.
- **Signing key provisioning**: the committed project update public key is
  `2ce8823d9b7788f191c3054ea9d5298befe05ac955ee545ffa7be06b5735fa92`; its private half is
  the owner-managed GitHub secret `SCARPA_UPDATE_SIGNING_KEY` and is not in the repo.
  Release builds embed the committed public key directly, so no `SCARPA_UPDATE_PUBKEY`
  build env is required; tests/dev may override through `SCARPA_UPDATE_PUBKEY`. Tests
  cannot sign as the project without the secret (they verify the constant/shape and that a
  fresh key's signature is rejected). The key file format used by `keygen`/`sign` is an
  unencrypted JSON file with mode 0600 on Unix (no KMS/HSM or encrypted key support).
- **Packaging/CI/release pipeline** (`tools/xtask`, `packaging/`, `.github/workflows`,
  `SHA256SUMS.txt`, Authenticode/notarization, installers, `.deb`/AppImage) is outside this
  crate's paths and not built. The updater consumes the manifest/archive layout the
  contract defines; it does not create releases or `SHA256SUMS.txt`.
- **UI Preferences → Updates slice and shell commands** (`UPDATES`, `UPDATE CHECK`, etc.)
  are a follow-up; the crate exposes the library API and CLI only. `write_boot_ok(data_dir,
  version)` is provided for the UI's first-frame call.
- **Staged version is checked against the signed manifest copy, not by executing a
  `--version` probe of bundled binaries** (archives carry no version metadata per contract).
- **No-relaunch health wait**: the worker waits 20 s only when relaunching; without
  `--relaunch` the swap leaves `pending_boot` set until a later `apply --relaunch` or
  `rollback`. This is a deliberate reading of the contract so an unlaunched update is never
  auto-rolled back after 20 s.
- **UI-still-running timeout**: after the short UI-exit timeout the worker aborts untouched
  and cleans staging (rather than swapping anyway) to honor "never apply while the UI
  process is running"; the user must re-download if they retry later.
- **Encrypted zip entries** are refused (never supported); zip compression supported via
  deflate; tar.gz via flate2. Archive extraction enforces one fixed set of caps (tests use
  smaller `ExtractLimits` to exercise them; CLI has no flag to change caps).
- **No auto-check / background auto-download** (on-demand only by contract); no telemetry;
  no code signing of the produced binaries; no multi-user/system-wide install handling.
