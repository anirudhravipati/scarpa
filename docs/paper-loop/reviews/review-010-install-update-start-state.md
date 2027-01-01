# Review 010 — install/update pipeline, versioning, cross-platform portability, UI start state

Scope: `git diff 1e2119f..HEAD` (3e0c903) against `docs/paper-loop/install-update.md`,
`versioning.md`, `start-state.md`, `phase2-bridge.md`, `speech.md`. Read-only review; no
product/test files changed.

**Verdict: CHANGES REQUESTED.** No P0 found. Four P1 findings block the update contract
end-to-end and the frozen-oracle rule; two P2 contract/doc mismatches. The portability,
UI start-state, versioning tooling and packaging code itself is largely solid.

## Findings

### P1 — Release binaries embed a dead placeholder update key; signed releases cannot verify
`loop/update/build.rs:10-16` says the default pubkey's private seed "was generated for this
crate and discarded"; `build.rs:42-47` embeds it when `SCARPA_UPDATE_PUBKEY` is unset.
Neither `.github/workflows/ci.yml` nor `release.yml` (package job env, `release.yml:82-97`)
sets `SCARPA_UPDATE_PUBKEY`, yet the release job signs the manifest with the real
`SCARPA_UPDATE_SIGNING_KEY` secret (`release.yml:130-149`). Shipped installers will verify a
real release manifest against the placeholder key and reject it (`sign.rs:108-172`,
`resolve_verifying_key` falls back to `EMBEDDED_PUBKEY`). `docs/research/update-build.md:277-281`
admits release CI "must inject `SCARPA_UPDATE_PUBKEY` at build time"; the workflow does not.
Fix: derive/require the pubkey in the package job (fail if missing) and add a check that the
built binary verifies a manifest signed by the same secret's key.

### P1 — Installer/packaging layout does not match the updater's `bin/` layout
Updater `Layout::FlatBin` expects `<install>/bin/scarpa-ui(.exe)` and swaps `bin/` ↔
`bin.previous/` (`loop/update/src/state.rs:29-85`, `ui_binary` :74-85; default Windows
install dir `%LOCALAPPDATA%\Programs\Scarpa` :141-161, Linux `~/.local/share/scarpa`
:166-170). Packaging installs the payload **flat** at the install root:
`packaging/windows/installer.nsi:20,33-34` (`SetOutPath "$INSTDIR"`, `File /r`),
`packaging/linux/package.sh:36-38` (flat tarball) and `:58-63` (deb payload flat in
`/usr/lib/scarpa`). Consequences on a real Windows/Linux install: `scarpa-update status`
reports `current_payload_present: false`; `install --relaunch` spawns
`<install>/bin/scarpa-ui` (nonexistent); after a manual `bin/` swap a second copy exists
while the shortcut/`/usr/bin` symlink still launches the stale root binary; the `.deb`
install (in `/usr/lib/scarpa`) is not discoverable by the default `~/...` install dir at all.
Tests use temp dirs ("FlatBin first-install/swap") so this never surfaced. Fix: install
payloads into `<install>/bin` (NSIS `$INSTDIR\bin`, tarball/deb layout) or make the updater
layout match the packaged layout, and add a test that applies an artifact produced by
`xtask package`.

### P1 — The UI never writes the `boot-ok` marker, so `install --relaunch` always rolls back
`install-update.md:155-158` requires the new UI to write `boot-ok.json` when the first frame
is up. Repo-wide, `write_boot_ok` is only defined in `loop/update/src/state.rs:341` and
called by tests; `loop/ui/Cargo.toml` does not depend on `scarpa-update`, and `Render`
(`loop/ui/src/shell.rs:9830-9850`) only prints first-frame timing. With `--relaunch`,
`confirm_boot_and_finish` (`loop/update/src/apply.rs:495-563`) spawns the real UI, waits
20 s for a marker that never appears, kills the healthy new UI and rolls back
(`handle_health_failure` :601-664). `docs/research/update-build.md:269-271` labels this a
"deferred" gap, but the contract slice explicitly includes it. Fix: pass the updates data
dir to the UI and write the marker on first frame (behind an env/flag so normal launches do
not write it), or carve the slice out of the contract explicitly.

### P1 — `oracle-guard` is FLAGGED, not CLEAN
Ran `python scripts/oracle-guard.py --base 1e2119f --head HEAD` → exit 1, **FLAGGED**
(21 oracle files: 11 additions, 10 changes). Ten existing oracle files were modified:
`loop/agent/tests/{cli_tests,common/mod,property_tests,proposals_tests,sensor_tools_tests,session_safety_tests}.rs`
and `loop/speech/tests/{cli_tests,common/mod,invariant_tests,transcribe_tests}.rs`. The
guard reports each as `CHANGE (MIXED)`: "changed together with product file
.cargo/config.toml; a declaration … was present but a mixed change must be split".
Declarations exist in commit 418e007 (and 2d621c8), but `docs/testing/oracle-guard.md:109-146`
and `AGENTS.md` require an oracle change to be its own change, never sharing a diff with
product code. Additions (`tts_tests.rs` appended, `bridge/tests/*`, version portability
tests) are allowed. Also note `loop/speech/tests/invariant_tests.rs` changed an existing
assertion (`command_users == ["src/transcribe.rs"]` → sorted/multi-entry), not merely added.
Fix: split the agent/speech test-fixture edits into a separate oracle-only reviewed change
on a base without product edits, then rerun to CLEAN.

### P2 — Prerelease/stable channel rules are unimplemented and release workflow mislabels beta manifests
`versioning.md:31-37` says stable refuses pre-release versions and only beta accepts them.
`Manifest::compare_for_check` (`loop/update/src/manifest.rs:226-252`) checks only channel
string equality and SemVer precedence; no code in `loop/update/src` rejects a prerelease
manifest on `stable`. `tools/xtask/src/main.rs:1421` defaults `--channel` to `stable`, and
`release.yml:130-132` runs `cargo xtask manifest` with no channel argument, so a
`v0.2.0-beta.1` tag would publish a manifest with `"channel": "stable"` and a prerelease
version (and `releases/latest/download/scarpa-update.json` is the stable URL anyway). Fix:
derive channel from the tag in the release workflow, reject prerelease versions on stable
in the updater, and add tests for both.

### P2 — `versioning.md` names a non-existent xtask command
`versioning.md:73` says `release.yml` runs `cargo xtask release-check`; `xtask` has no
`release-check` (`tools/xtask/src/main.rs:160-168`), and the workflow actually runs
`cargo xtask version check --tag "$GITHUB_REF_NAME"` (`release.yml:25`). Update the
contract (or add an alias) so the documented command is real.

## Area verification (evidence)

- **Agent/speech/bridge portability:** `ureq` is `rustls-no-provider` + webpki roots with
  explicit ring providers in `agent/src/provider.rs:347-358`,
  `speech/src/models/download.rs:170-200`, `bridge/src/relay.rs:193-210`,
  `update/src/net.rs:169-187`; lockfiles contain no native-tls/openssl (checked; guarded by
  `agent/tests/version_portability_tests.rs:48-110` and `speech/tests/invariant_tests.rs`).
  Paths match the table (`ui/src/platform.rs:36-137`, `speech/src/models/store.rs:140-193`,
  `bridge/src/settings.rs:105-190`), env overrides authoritative. `SystemTts` implements
  macOS `say` / Linux `espeak-ng` with voice validation, exclusive private temp WAVs, typed
  missing-binary/timeout/cancel (`speech/src/tts.rs:405-1005`); CLI auto-selects native
  (`speech/src/main.rs:340-400`). `EXE_SUFFIX` used in UI core/speech discovery
  (`core_link.rs:105-129`, `prefs.rs:651-676`), agent catalog/sensor, update. Good.
- **Updater crate:** Ed25519 verify is lowercase-hex strict, `verify_strict`, signature
  checked before JSON parse (`sign.rs:133-172`, `stage.rs:70-120,401-460`); archive safety
  rejects absolute/`..`/drive/ADS/reserved names, symlinks/hardlinks, duplicates, encrypted
  zips, entries/bytes caps enforced on declared and actual sizes (`archive.rs:1-220`).
  Caps/timeouts/redirects/cancel present (`net.rs:17-31,108-140,212-290,428-530`). Swap,
  rollback and health handling are careful and atomic (`apply.rs:71-174,481-664`), UI-running
  guard works (`process.rs`). 46 tests pass (log). Main blockers are the P1s above.
- **xtask/CI/packaging:** pinned Blood 0.0.23 archive names + SHA-256 match
  `docs/research/install-build.md:44-67` and `ci.yml:17-31`; 3-OS matrix, Linux gpui/xvfb
  deps, NSIS, optional Authenticode/macOS signing/notary hooks are wired; Windows/Linux/macOS
  packaging scripts produce the contract names; xtask `ci/build/package/manifest/
  sign-manifest/version/release-notes` behave as documented (including atomic VERSION bump,
  tag/changelog checks, release-note extraction). Only the P1 pubkey/layout and P2 prerelease
  gaps.
- **VERSION/CHANGELOG:** root `VERSION` = `0.1.0`; every shipped Rust crate has `build.rs`
  reading root `VERSION` with `0.1.0` fallback; Blood `build_info.blood` is generated by
  xtask (checked-in copy matches); `CHANGELOG.md` follows Keep a Changelog with Unreleased
  sections. All seven shipped binaries print `<bin> 0.1.0 (x86_64-pc-windows-msvc)`
  (`build/xtask-ci.log`, `build/xtask-version-smoke.log`).
- **UI start state:** `reset_to_home` deletes the working copy, clears doc/title/viewport
  (`shell.rs:1275-1316`); no-arg launch boots into it (`shell.rs:1218-1231`). Gallery parse/
  discovery/fallback matches the contract (`gallery.rs:46-306`), examples open with
  `doc_path = None`, `example_source` set, SAVE refuses the source path and records recent
  only after save-as (`shell.rs:1452-1553,2388-2452`); recent plans cap 8 / path 1024 /
  exact dedupe / persisted atomically / up to 5 shown with missing-file honest error
  (`prefs.rs:26-53,369-402`, `shell.rs:7230-7345`); HOME gates dirty plans with confirm
  (`shell.rs:1605-1615`); clear recent persists; typed gallery warnings. gpui tests cover
  start state, example save-as guard, fallback/`--home`, title tracking, CSD fallback
  (`shell.rs:12731-13115`). `home-dark.png`/`home-light.png` added. Native bar: explicit
  `TitlebarOptions` + `WindowDecorations::Server`, dynamic title via `set_window_title`,
  CSD bar rendered only when `Decorations::Client` (`main.rs:166-180`,
  `shell.rs:448-465,9837-9848`). Good.
- **Gate/evidence spot-check:** `build/xtask-ci.log` (written 15:03, after HEAD commit
  14:57): 961 cargo tests across 85 binaries, Blood 109/109, eval 9/9, `xtask ci: OK`,
  version smoke all seven. Not rerun in full per instruction.

## Residual risks / honest gaps

- macOS and Linux were not executed on this host; the CI matrix is unproven until run.
  `setup-scarpa`'s Linux package list has not been validated against gpui 0.3's actual link
  requirements; macOS `say` synthesis (`system_tts_real_engine_voices_and_synthesis_when_available`)
  runs for the first time in CI and assumes `say -o *.wav --data-format=LEI16@16000` yields
  a WAV container `decode_wav` accepts. Linux CI does **not** install `espeak-ng`, so the
  Linux real synthesis path only asserts the missing-binary error and is never exercised.
- CSD fallback is verified by gpui test simulation only, not a real GNOME/Wayland
  compositor; native title bars on macOS/Linux are unverified (screenshots are Windows).
- Updater: no real HTTPS/GitHub download, real UI relaunch, or packaged-artifact apply was
  exercised; all tests use loopback HTTP and fake UI scripts. Signing key provisioning,
  beta channel feed/URLs, Windows single-instance/file locks and code signing/notarization
  remain unproven. macOS notarization staples only the DMG after the tarball is already
  built (the tarred app is not stapled).
- UI Preferences → Updates surface and shell commands remain a documented follow-up slice
  (`install-update.md:192-202`), so end users have no in-app way to run the updater yet.
