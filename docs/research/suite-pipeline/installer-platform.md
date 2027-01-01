# Installer / platform distribution — whole-suite lifecycle (design memo)

Date: 2027-01-01. Role: installer / platform distribution engineer. Design-only; no code edits.
Inputs: `_brief.md`, `_addendum-agent-follow-me.md`, `_addendum-visual-sensors.md`, `architecture.md` (§3, §5–6),
`qa-oracle.md` (§5, §13), `docs/paper-loop/{installer,install-update,versioning,start-state,relay}.md`,
`docs/research/{installer-build,install-build,update-build}.md`, `tools/xtask/src/main.rs`, `loop/install/src/*`,
`loop/update/src/*`, `loop/ui/src/{main,shell,prefs,platform}.rs`, `loop/relay/src/{main,tls,token}.rs`, `packaging/*`,
`.github/workflows/*`. Labels: **[F]** fact read in code/docs today; **[P]** proposal; **[Q]** open question.

## 0. Bottom line

- **[F]** The *contract* already says an install is the 7 shipped binaries + `examples/` + `gallery.json`
  (`docs/paper-loop/installer.md:18-19,31-40`; `install-update.md:43-56`; `versioning.md:12-20`), and the updater
  swaps the whole payload at once. The *implementation* does not enforce that set anywhere except the release
  workflow's `package` step: staging, version smoke, installer extraction, packaging scripts and the updater's
  layout check all accept a partial payload. That is the single concrete reason "the installer installs the whole
  suite" is not yet true. The suite is also expected to **grow**: addendum 4 introduces a `scarpa-vision` crate/
  binary (8 shipped binaries, `architecture.md:366,457,586-587`) and runtime sensors must cover `scarpa-sense`
  (`install-update.md:52` currently dev-only; `architecture.md:359-362` has `scarpa-agent` invoking it and
  `scarpa-trace` as subprocesses). Membership must therefore be a *generated, versioned manifest*, not "7"
  hardcoded in a dozen loops.
- **[P] One suite rule, enforced at every gate**: a canonical, generated **suite manifest** (`scarpa.suite/1`)
  listing the required binaries + `examples/gallery.json` + the 9 example `.scarpa` files; today's set is the 7
  (`scarpa-ui`, `scarpa-loop`, `scarpa-speech`, `scarpa-bridge`, `scarpa-relay`, `scarpa-agent`, `scarpa-update`)
  and the target set with addendum 4 is **8** by shipping `scarpa-vision` as a real CLI (the suite links
  `scarpa-vision`/`scarpa_sense`/`scarpa_trace` as libraries in-process). `scarpa-sense`/`scarpa-trace`/
  `scarpa-eval` stay dev-only **only if no shipped binary spawns them at runtime**; otherwise they join the suite
  manifest. Install, update, package, setup and `xtask ci` refuse a payload missing any declared member; no silent
  omission and no "partial installer" artifact. Standalone helper CLIs stay in `bin/` (headless/dev/tests) but
  never get their own shortcuts, desktop entries or product identity — one product, "Scarpa".
- **[P] No model weights or OCR assets in the installer.** OCR/vision models are user-chosen, user-downloaded
  into the existing models dir with SHA-256 verification, explicit licence, and a typed `sensor_unavailable` path
  when absent — never bundled silently, never touched by install/update/uninstall except the opt-in data purge.
  Local-only feedback/diagnosis and derived-artifact stores live under user data/cache dirs, never the install
  root, with no telemetry.
- **[P] Lifecycle**: no services, daemons, autostart or firewall rules installed. `scarpa-ui` is the only entry
  point; it owns the suite as supervised child processes (relay and bridge started lazily when the relay/phone
  feature is first used, not at first launch), enforces single-instance via per-user IPC, and stops children
  before update/uninstall. Uninstall/update guards become install-root path-scoped across *all* payload binaries
  (uninstall already is; update is not).
- **[P] Version-lock**: one VERSION, one payload, one swap, plus a post-stage version probe of all 7 binaries
  (`--version` equals `<name> <version> (<target>)`) before an update is accepted and after a swap before boot-ok.
- **[P] Provider credentials (addendum)**: generalize beyond "follow me". The installer never holds, prompts for,
  or writes provider secrets. Config (provider profiles, model choice, non-secret settings) lives in the user
  settings dir; secrets come from env or OS keychain only; first-run provider setup is a UI surface with an
  honest offline-by-default posture and a plain disclosure of what leaves the machine.

## 1. Audit — what is actually shipped today

| Stage | What is required today | Gap |
|---|---|---|
| Build (`xtask build`) | Builds 10 crates into `build/` (`CRATES`, `main.rs:36-38`, no `vision` yet); missing binary is only a warning (`main.rs:1116-1155`, warn `1149-1152`). | Stale/missing binary in `build/` is not distinguished from a fresh one; a new `loop/vision` crate must be added to `CRATES`/`SHIPPED_BINS` or it silently never ships. |
| Suite membership | The 7 names are hardcoded in at least six places: `xtask` `SHIPPED_BINS` (`main.rs:25-33`), installer exec-mode list (`loop/install/src/payload.rs:122-133`), `.deb` symlink/postinst/postrm loops (`packaging/linux/package.sh:91,133,152`), packager doc lists, `versioning.md:12-13`, `install-update.md:44-47`. Only the Windows zip / macOS bundle / setup archive copy "whatever is in the payload dir" generically (`package.ps1:78-83`; `macos/package.sh:44-50`). `architecture.md:460` currently assumes the installer required-layout set stays `ui+loop` (contradicts this memo's SUITE proposal; align when approving). | Adding an 8th binary (`scarpa-vision`) leaves some surfaces stale (missing `/usr/bin` link, missing exec bit, no version smoke unless list updated). Design should stop duplicating the list. |
| Version smoke | Loops `SHIPPED_BINS` (7, `main.rs:25-33`) but **skips any binary not built** (`main.rs:1217-1251`, skip `1224-1227`). | `xtask ci` can pass with 5 of 7 shipped binaries; contradicts `versioning.md:19-20,94-95`; an 8th binary adds to the smoke list only after `SHIPPED_BINS` is updated. |
| Dev tools vs runtime | `install-update.md:52` says `scarpa-sense`, `scarpa-trace`, `scarpa-eval` are dev-only, yet `loop/agent/src/sensor.rs` invokes `scarpa-sense`/`scarpa-trace` as subprocesses with env overrides and `loop/agent` ships (`architecture.md:359-362`; `qa-oracle.md:300-303`). | A shipped `scarpa-agent` in an installed payload has no `scarpa-sense`/`scarpa-trace` beside it, so its sensor tools cannot work installed; either link the libraries or ship the binaries (§2, §5). |
| Payload staging | Copies each of 7, **warns and omits** a missing one unless `SCARPA_REQUIRE_ALL_SHIPPED=1`; hard-fails only on `scarpa-loop`+`scarpa-ui` (`main.rs:1506-1554`, `1516-1534`, `1538-1544`). Always stages 9 examples + generated `gallery.json` (`1560+`). | Partial payload is the default for local `cargo xtask package`/`setup`. |
| Release workflow | `SCARPA_REQUIRE_ALL_SHIPPED: "1"` is set **only** on the `cargo xtask package` step (`.github/workflows/release.yml:116-130`, env at `119`). The following `cargo xtask setup --skip-build` (`132-134`) and DMG rebuild (`136-150`) re-run without it. CI sets it nowhere (`.github/workflows/ci.yml:70-77`). | Setup installer can be built from a re-staged payload without the all-7 guarantee; CI does not enforce it at all. |
| Packaging scripts | Windows checks `scarpa-ui.exe`, `scarpa-loop.exe`, `examples/gallery.json` (`packaging/windows/package.ps1:21-25`, zip check `91-98`). Linux tarball/deb checks `scarpa-ui`, `scarpa-loop`, `examples/gallery.json` (`packaging/linux/package.sh:46-53`, `100-116`). macOS checks ui/loop/gallery + Info.plist (`packaging/macos/package.sh:24-31`, `74-82`). | Same 2-of-7 pattern; `.deb` symlinks/postinst do list 7 (`package.sh:91-95,133-137`) but only if files exist. |
| Windows legacy NSIS | Still built by `package.ps1:105-120` when `makensis` exists. | Second installer shape with its own layout/uninstaller (`$INSTDIR\Uninstall.exe`); should be off by default and clearly legacy. |
| Native setup (`cargo xtask setup`) | Builds stub, stages payload, appends zstd archive + footer, readback-verifies SHA-256 (`main.rs:1402-1504`). Stub checks footer/archive before writing. | Does not check membership beyond what `stage_payload` allowed; no per-file manifest in or beside the payload. |
| Installer layout check | FlatBin requires `scarpa-ui[.exe]` + `scarpa-loop[.exe]`; macOS requires those two + Info.plist and all entries under `Scarpa.app/` (`loop/install/src/extract.rs:35-91`). Executable mode logic already knows all 7 names (`loop/install/src/payload.rs:122-133`). | A setup carrying 2 binaries would install successfully. `install.json` records only a file list, no hashes or suite list (`loop/install/src/install.rs:31-40`). |
| Update staging/layout | `validate_payload_layout` requires only "a directory with ≥1 regular file" (plus `Scarpa.app/` on macOS) (`loop/update/src/archive.rs:500-526`; called at `stage.rs:270,464`). Staged version is checked against the signed manifest string, not binaries (`update-build.md:234-240,372-374`). | An update archive missing relay/bridge (or all but one binary) passes verification and would be swapped in. |
| Update process guard | Matches process **names** `scarpa-ui`/`scarpa-ui.exe` only, global (not path-scoped) (`loop/update/src/process.rs:14,49-80`; used at `apply.rs:392-413`, rollback `894-905`). | Running `scarpa-relay`/`scarpa-bridge` (e.g. detached relay window or orphans) is not seen: Windows rename can fail, or a mixed-version helper survives the swap. Another install root's `scarpa-ui` also blocks the update. |
| Uninstall guard | Path-scoped on the payload dir; covers every binary under it (`loop/install/src/process.rs:22-45,68-95`), bounded wait, refuses typed. | Does not inspect updater swap siblings (`bin.previous`, `bin.next`, `Scarpa.previous.app`), and uninstall leaves those old binaries behind (`uninstall.rs:1-4`; `installer-build.md:52-53`). |
| Licence / identity | Product is AGPL-3.0-or-later (`AGENTS.md`); `.deb` copyright file says **Apache-2.0** (`packaging/linux/package.sh:118-125`). `.desktop` declares `Icon=scarpa` (`packaging/linux/scarpa.desktop:7`) but no icon file is installed by the `.deb` or present under `packaging/linux/`; `Info.plist.in` has no `CFBundleIconFile`/`.icns`; shortcut uses the UI exe icon (`installer-build.md:291-297`). | Wrong licence in a shipped package (legal defect), missing branded icons. |

Also verified good: uninstall never touches plans/settings/models/audit/updates/swap siblings (`installer-build.md:48-53`),
Windows shell integration is one Start Menu shortcut `Scarpa.lnk` + one Apps & Features entry + `.scarpa` association
(`manager/report:293-306`; `loop/install/src/win_shell.rs:57-64`), no desktop shortcut, no services registered, and
`SHA256SUMS.txt` includes setup/deb/DMG assets (`main.rs:1773-1794`).

## 2. Suite install contract (proposal)

**[P] SUITE-1: canonical membership = generated `suite.json` (`scarpa.suite/1`).** One list of required suite
members in one repo source (a tiny shared crate or `SUITE` constant consumed by xtask and compiled into
`loop/install`/`loop/update`, with a test that xtask, both crates, `versioning.md` and `examples/gallery.json`
agree). At package time xtask emits `suite.json` in the payload (next to the binaries; `Contents/Resources/` on
mac): `{schema:"scarpa.suite/1", version, target, binaries:[{name, sha256, size}], resources:[{path, sha256,
size}]}` for every shipped binary (with target suffix), `examples/gallery.json` and the 9 `.scarpa` basenames — and
**no model weights, OCR assets, certificates, or secrets**. Required members today: `bin/` (FlatBin) or
`Scarpa.app/Contents/MacOS/` (mac) = 7 binaries; target with addendum 4 = 8 (add `scarpa-vision`). Membership is
checked by name + regular-file-ness + digest; the gallery must parse with `schema: scarpa.gallery/1` and list
exactly the 9 shipped files.

**[P] SUITE-2: strict by default, derived from the one list.** `stage_payload` fails (no warning path) if any
member in `SUITE` is absent from `build/`; `verify_versions` fails if any is absent; `package` and `setup` fail on
the same set; packaging scripts and `.deb` symlink loops iterate the shared list instead of hardcoded names; fail
unless all members + gallery are present before writing any artifact. Remove the "0 of 7 / 2 of 7" escape hatch;
keep `cargo xtask build` non-fatal so developers can build one crate, but packaging is where an installable product
begins. Set the env at workflow **job** level or delete the env switch entirely (preferred). Retire NSIS from the
default `package` path (keep the `.nsi` file and an explicit opt-in flag for legacy comparison only). Prebuild
test dependencies still build dev tools (`sense`, `trace`) for tests, but tests must not be the reason a binary is
in or out of the suite.

**[P] SUITE-3: install record and report.** Bump the FlatBin install manifest to `scarpa.install/2`
(`install.rs:31-40`) carrying: `version`, `target`, the full suite record (binary/resource names + per-file
`{path, size, sha256}`), `bundled_models: []` (explicit: nothing model-like is bundled), `created_at`. Copy
`suite.json` into `Scarpa.app/Contents/Resources/` for macOS and cover it in the same record. `scarpa-install
--json` reports `schema/files/bytes` plus `suite: {binaries: N, examples: 10, models_bundled: 0, complete: true}`
(N is 7 today, 8 with `scarpa-vision`); never report `installed` unless the full declared suite validated. After
extraction into staging, verify every member exists as a regular file and verify per-file SHA-256 against the
archive/manifest entries before the swap. `scarpa-update status --json` reports the same suite completeness for
current/previous. `install-update.md:44-56` and `versioning.md:12-13` must name `scarpa-vision` when it ships.

**[P] SUITE-4: update refuses partial/mixed payloads and survives suite growth.** `validate_payload_layout`
(`archive.rs:500-526`) requires the full suite for the target (extra readme/licence files allowed; a missing
member rejected). For forward growth (7→8→…), the signed `scarpa-update.json` target entry carries the new
version's suite list + per-file digests (additive optional field under `scarpa.update/1`, or `scarpa.update/2` if
the manifest parser is strict — check `loop/update/src/manifest.rs` before choosing). Rules: the staged payload
must contain (a) every member the *running updater* knows as required, and (b) every member the *signed manifest*
declares, each matching the declared digest; extra unknown binaries are refused unless declared. So an old 7-list
updater can apply a newer 8-binary release because the signed manifest declares the extra binary, and a 7-binary
archive can never be represented as the 8-binary release. In `apply` (and rollback target), before committing the
swap: probe every staged shipped binary with `--version` and require the exact `versioning.md:14-16` line for the
manifest version and target; `scarpa-ui --version` exits before opening any window (`loop/ui/src/main.rs:94-96,138`),
and the others are CLI headless, so this is safe. On mismatch, discard staged payload, record a typed failure,
never swap. Measure the N-probe cost (7 today, 8 with vision) on Windows/macOS/Linux; do not state a number until
measured on CI runners.

**[P] SUITE-5: user-facing surface.** One product identity "Scarpa": Windows Start Menu `Scarpa.lnk` → `scarpa-ui.exe`
(already), no desktop shortcut by default; macOS single `Scarpa.app` with `CFBundleIconFile` + `.icns`, helper
executables never appear in Launchpad/Dock; Linux one `scarpa.desktop` (`Exec=<root>/bin/scarpa-ui %F`, no
`NoDisplay` — helpers get no `.desktop` at all; the `.deb`'s `/usr/bin/scarpa-*` symlinks remain for terminals/dev/
headless and are documented as such in `--help`/README). Apps & Features / dpkg / uninstaller show one entry.
Naming/paths stay as today (flat `bin/`, `Scarpa.app`). Fix the `.deb` copyright to AGPL-3.0-or-later + upstream
licence text, and ship the icon on all three platforms (or drop `Icon=scarpa` until it exists).

**[P] SUITE-6: uninstall & guard.** Keep the payload-dir guard (already covers **any** binary under the payload,
so `scarpa-vision` is covered the moment it ships: `loop/install/src/process.rs:22-45,70-95`). Extend the guard to
updater swap siblings inside the same root (`bin.previous`, `bin.next`, `Scarpa.previous.app`, `Scarpa.next.app`)
and delete those siblings as suite-owned bits on uninstall; they are old binaries, not user data. Guard message
names the actual running helper(s). No `--force` bypass (already the rule, `installer-build.md:369-373`). Uninstall
never deletes models/feedback/vision artifacts except under the explicit `--purge-user-data` flag (§5, §3).

**[P] SUITE-7: version lock.** Every artifact from one VERSION: installer build, `suite.json`/`install.json`
`version`, Windows `HKCU\Software\Scarpa\Version`, `Info.plist`, and each binary's `--version` (including
`scarpa-vision`). `scarpa-ui` at launch reads `install.json`/`suite.json` and compares its own compiled version,
verifies declared members exist, and probes sibling helpers it starts; mismatch is a typed Error Inbox row and the
helper is not run (fail closed, no silent mixed-version suite). Runtime helper discovery for suite-spawned
processes must be "beside current exe" only (`loop/ui/src/prefs.rs:672-677` is the pattern;
`install-update.md:48-51`), never PATH/build fallbacks when running from an installed payload. OCR/vision model
assets are versioned separately from the app (§5): an app update never deletes an incompatible model, it marks it
incompatible with a typed row and keeps last-known-good info.

## 3. Launch / runtime lifecycle hooks the platform must support

These are hooks the installer/platform provides for the desktop/relay design; the UX itself belongs to those memos.

- **[P] No services/daemons/autostart/tray by default.** Nothing is registered at install (no Windows service,
  Run key, Task Scheduler; no macOS LaunchAgent/LoginItem; no systemd user unit, no cron). Everything runs only
  while `scarpa-ui` runs. Closing the last window quits the app today (`main.rs:162`, `QuitMode::LastWindowClosed`);
  if the relay window can stay detached, the process lives until the last Scarpa window closes or Quit is chosen.
  Autostart/tray are future opt-ins only if the principal asks; they would be per-user settings, not installer state.
- **[P] Single instance + second launch.** Currently absent: every launch opens a new window and a new process
  (`main.rs:138-235`), so double-clicking a `.scarpa` while Scarpa runs spawns a second UI and a second relay
  fighting for port 47653. Design: per-user primary-instance endpoint (Windows named pipe
  `\\.\pipe\scarpa-ui-<user-sid-hash>`; Unix domain socket under `$XDG_RUNTIME_DIR/scarpa/` or
  `$TMPDIR/scarpa-<uid>/`, macOS `~/Library/Application Support/Scarpa/run/`), holding pid, install identity
  (root path + version), and a tiny JSON-lines protocol: `ping`, `open <abs-path>`, `focus`, `quit-for-update`.
  A second `scarpa-ui [path]` forwards `open`/`focus` to the primary and exits 0 (typed message if the path is
  unreadable). If the running primary is a **different install root or version**, do not forward across roots:
  print a typed error naming the running install and exit 1 (prevents mixed-version suite). Stale endpoints
  (dead pid) are reclaimed. Tests/CI/snapshots need an explicit isolation switch (`--no-instance` or
  `SCARPA_INSTANCE_ID`), otherwise gpui tests would collide; `--smoke` implies no-instance unless flagged.
  Single-instance is per-user, not per-install: one Scarpa at a time.
- **[P] Child-process ownership.** `scarpa-ui` starts `scarpa-relay` and `scarpa-bridge` only when the phone/relay
  feature is enabled (or its last state says enabled), not at launch — this avoids a firewall prompt on ordinary
  first launch. Children get a parent-death guarantee (Windows job object with kill-on-job-close; on Unix a
  supervisor pipe the child watches + explicit kill on clean quit) so a crashed UI leaves no relay/bridge running.
  Speech helpers (`scarpa-speech` list/download/tts) and `scarpa-agent` one-shot/loop runs are on-demand children or
  workers; any long-lived engine (ASR/TTS, e.g. transcribe.cpp) lives in the same supervision set. Current UI
  already spawns `scarpa-speech` for model download (`prefs.rs:1091-1111`) without a suite supervisor — that
  pattern should move under one supervisor so quit/uninstall/update see every child.
- **[P] First-run health / suite status.** `boot-ok.json` stays first-frame UI health for update rollback
  (`loop/ui/src/shell.rs:585-591,9861`; `platform.rs:189-196`; semantics in `update-build.md:113-120`). Do **not**
  gate rollback on relay/bridge readiness (port blocked or no LAN must not roll back a good build). Add a separate
  runtime status (in-memory plus `scarpa-ui --suite-status --json` for diagnostics/tests, optionally
  `<data>/suite-status.json` written at shutdown/periodically) listing each helper: path, compiled version,
  state (`not-started|starting|ready|failed|stopped`), typed reason, relay bind/port (no token by default; token
  only if explicitly requested for loopback diagnostics — never logged).
- **[P] Data directories (user data never in install root).** Keep existing rules (`platform.rs:77-105,143-186`;
  `update/state.rs:92-133`; `bridge/settings.rs:107-146`): settings `%APPDATA%\Scarpa` /
  `~/Library/Application Support/Scarpa` / `$XDG_CONFIG_HOME/scarpa`; models `%LOCALAPPDATA%\Scarpa\models` /
  `Application Support/Scarpa/models` / `$XDG_DATA_HOME/scarpa/models`; updates `%LOCALAPPDATA%\Scarpa\updates` /
  `Application Support/Scarpa/updates` / `$XDG_DATA_HOME/scarpa/updates`. **New suite dirs**: audit + workspaces
  (`%LOCALAPPDATA%\Scarpa\audit`, `...\workspaces`; macOS `Application Support/Scarpa/...`; Linux
  `$XDG_DATA_HOME/scarpa/...`), rolling media/time-stamped frame buffer (from media memo) under the **cache** dir
  (`%LOCALAPPDATA%\Scarpa\cache\media`, `~/Library/Caches/Scarpa/media`, `$XDG_CACHE_HOME/scarpa/media`),
  bounded by size/age, never synced, cleared on clean quit/uninstall unless the user opts to keep it.
  **[F] Conflict**: on Linux the default install root is `$XDG_DATA_HOME/scarpa` (`install/target.rs:134-145`)
  while models/updates live under that same root (`platform.rs:101-102`; `update/state.rs:120-131`). Today it is
  safe only because uninstall/update touch `bin/` and siblings, not siblings of `bin/`. **[P]** separate install
  root from data on Linux (e.g. payload at `$XDG_DATA_HOME/scarpa/app` or `~/.local/share/scarpa-app`, keep data
  at `$XDG_DATA_HOME/scarpa`) in the same slice, with refusal/migration for existing installs (0.2.0 is pre-release;
  if no installed base matters, just change and document under Changed). **[Q]** confirm.
  **[F]** Agent/bridge standalone CLIs default their state into the *plan's folder* (`<workspace>/.scarpa-agent`
  proposals/audit/work, `loop/agent/src/proposals.rs:35-45`, `sensor.rs:540-649`; `.scarpa-bridge/audit.jsonl`,
  `bridge/src/audit.rs:163-170`). When the UI owns the agent/bridge it must pass explicit data-dir paths
  (`--workspace`-style override already exists in `cli.rs:41-45`) so no dot-directories are written next to user
  plans; keep the CLI default for standalone use and document it.
- **[F] Relay binding/ports/secrets today**: default `--port 47653 --bind 0.0.0.0` (`loop/relay/src/main.rs:32-33`),
  per-session random 128-bit token + single-use 6-digit code with TTL 1800 s (`relay/src/token.rs:12-25`;
  `main.rs:46,57-61`), TLS via an **ephemeral** self-signed cert generated per relay session
  (`relay/src/tls.rs:42-77`; `relay.md:31-34`). Nothing is persisted: no cert/token files exist on disk today.
  **[P]** Port: keep 47653 as default with fallback to an OS-assigned port when busy (relay already supports
  `--port 0`, `main.rs:32`), primary reports the actual port to the UI; do not scan or silently pick another
  fixed port. Persistence: if a stable cert is wanted so the phone only accepts the warning once, store cert+key
  under the user data dir with user-only permissions (Windows ACL current user only, Unix `0600`, dir `0700`) and
  rotate on demand; never in the install root; fingerprint still shown in QR. **[Q]** persistent cert vs ephemeral
  is a relay/phone decision; installer only guarantees the storage location if chosen.
- **[P] Firewall expectations (honest, no silent rules).** The installer never adds firewall rules (no admin, and
  LAN exposure must be user-visible). Windows: the first LAN bind of the relay binary triggers Defender Firewall's
  per-app prompt (typically naming `scarpa-relay.exe`; private networks only unless the user ticks more). If the
  user denies, loopback still works and LAN pairing fails — the relay window must show "LAN blocked by firewall"
  with the typed bind/connect evidence it has and plain guidance (allow the app for private networks, or use
  loopback/dev mode); it must not claim it can detect the OS rule state unless it can. macOS: Application
  Firewall may prompt for unsigned/ad-hoc `Scarpa.app` to accept incoming connections; Gatekeeper quarantine is a
  separate first-run hurdle (see §6). Linux: ufw/firewalld commonly block incoming 47653 **silently**; there is no
  prompt — report "no phone connected yet; check that port 47653/tcp is allowed on the LAN" without pretending to
  know the firewall. Lazy start means the prompt appears only when the user turns on the relay, never on first app
  launch.
- **[P] Update while detached relay window or helpers are open.** Policy: a detached relay window is a window of
  the single UI process; update install asks the primary instance to quit the whole app (same confirm flow as
  File→Quit, but titled for update). The apply worker then waits bounded for **all** processes whose executable is
  inside the install root (including swap siblings) — replacing the name-based UI-only guard — before swapping;
  if anything remains it aborts untouched with a message naming the process. `--relaunch` starts one `scarpa-ui`
  (no args, or the open plan path) so the new version starts its own fresh relay/bridge children. Rollback uses
  the same guard. Windows cannot replace a running exe, so the guard is correctness, not politeness.
- **[P] Clean uninstall.** Default keeps all user data (plans anywhere, settings, models, audit, updates state,
  media cache, workspaces) and removes only: payload dir, installed uninstaller, `install.json`, shell entries
  (existing root-matched removal), updater swap siblings, and installed `~/.local/bin`/`/usr/local/bin` links.
  Add an explicit opt-in `--purge-user-data` that prints exactly which data dirs it will remove and requires
  `--yes`; default is no. On Windows the installed uninstaller still cannot delete itself (`installer-build.md:526-532`);
  keep the honest report and optionally schedule delete-on-reboot later. On Linux `.deb`, removal is dpkg's job;
  document "quit Scarpa before dpkg/apt upgrade" and add a `prerm` warning when `scarpa-ui` runs (do not block the
  package manager upgrade; dpkg has no clean "refuse" story) — the UI relaunch then starts matching helpers.

## 4. Provider credentials & configuration (addendum — general agent runtime)

Scope note: this is **not** a "follow me" feature. The agent runtime must accept any request through the same loop
and the same provider layer; installer/platform duties are configuration storage, secret handling, first-run setup
and honest network disclosure. **[F]** today: `scarpa.agent/1` specs carry `model {provider, model, base_url,
api_key_env, …}` (`loop/agent/src/spec.rs:72-79`); only `mock` and `openai-compatible` exist, the latter needs
`base_url` + `api_key_env` (`loop/agent/src/main.rs:700-720`); **no secret is stored in a spec** — `api_key_env`
names an environment variable validated as a name (`provider.rs:5-6`; `spec.rs:219-234`); UI Preferences say "No
API keys live here" (`loop/ui/src/prefs.rs:5,441`); no keychain/credential crate exists in any `Cargo.toml` yet.
Provider matrix design (OpenRouter, OrcaRouter, Fireworks, Anthropic, OpenAI-compatible, Vercel AI Gateway API key /
OIDC bearer / request-scoped BYOK) belongs to the architecture/agent memo; platform requirements:

- **[P] Credential classes and where they live.**
  1. **Env vars** (existing): `api_key_env` names only; keys never written to specs, settings, `install.json`,
     audit, logs, or relay/phone payloads. UI shows presence/absence of the named variable, never its value.
  2. **OS keychain** (new, recommended for user-entered keys): Windows Credential Manager (`CredWriteW`/DPAPI),
     macOS Keychain (`Security.framework`), Linux Secret Service (libsecret) with an explicit fallback: if no
     keyring is available (headless/SSH), do not silently write plaintext — either keep env-only or require a
     user-chosen secret file path with `0600`/user-ACL outside the install root. A provider profile in settings
     stores only a reference (`keychain:scarpa/<profile-id>` or `env:NAME`), never the secret. No paid SDKs; small
     native bindings or OS APIs only; keep AGPL-compatible (libsecret/DBus, windows-sys, security-framework).
  3. **OIDC / short-lived tokens** (e.g. `VERCEL_OIDC_TOKEN`): read from env or from the provider's documented
     token file path; **never copied into settings or logs**; treated as expiring, refreshed by re-reading the
     source, status shown honestly ("expires 2027-01-01 12:00Z" if the token's exp is known); failure to refresh
     is a typed provider row, not a fallback to a stale key.
  4. **BYOK / token-pass per-request credentials**: kept in memory for the request only (or keychain if the user
     saves it); never persisted to audit or conversation history; redaction sweep applies to error bodies,
     provider messages, audit rows and support bundles.
- **[P] Config data location.** One versioned `scarpa.providers/1` file in the user **config/settings** dir
  (`%APPDATA%\Scarpa\providers.json`, `~/Library/Application Support/Scarpa/providers.json`,
  `$XDG_CONFIG_HOME/scarpa/providers.json`), atomic writes, mode user-only; contents: provider profiles
  (id, kind, base_url, auth style/reference, non-secret headers, model catalog cache), default model per role,
  fallback order, budgets (max tokens/cost per session/day), privacy consent flags (which provider may receive
  image frames / transcript / plan excerpts). No secret values. Existing `scarpa.settings/1` may reference the
  selected profile id; no API keys in `settings.json` (keep that invariant testable: a test greps written JSON and
  audit for value patterns of the configured secret). Model/provider catalog caches live in the cache dir, not in
  the install dir. The installer/uninstaller treat all of this as user data (preserved on uninstall unless
  `--purge-user-data`).
- **[P] First-run provider setup.** On first launch with no provider configured, Scarpa works offline fully
  (drafting, speech models, relay, mock provider for demos/tests). The agent/relay window shows an honest
  "No model provider configured — the agent is unavailable" state and a Preferences page (existing Preferences
  shell) that: lists provider presets from the design matrix; asks only for what the provider needs; offers
  "Use environment variable NAME" (validates name, checks presence, never echoes value), "Store in OS keychain"
  (when available), or OIDC/token-pass instructions; tests the connection with a bounded minimal call on the
  loopback/mock server in tests and with a clear "this sends a request to <host>" confirmation for real cloud
  calls; shows account/token status honestly (configured / missing / expired / last error code) without storing
  the secret. No modal blocking first launch; no account required; no default provider silently selected.
- **[P] Honest network/privacy defaults.** No network at launch, no telemetry, no silent model or provider
  discovery. When the user first enables a cloud provider, show one plain-language disclosure of what leaves the
  machine (e.g. "transcript text, selected plan excerpts and selected camera frames will be sent to <host>"),
  and let them choose whether image frames are allowed at all (default: provider capability + explicit consent;
  first-run defaults to text-only until the user opts in to sending frames). Local providers (mock, loopback
  OpenAI-compatible like llama.cpp/Ollama) are clearly marked "on this machine". Outbound requests go only to the
  configured base_url; redirects/timeouts/bodies stay bounded as today; provider errors become typed Error Inbox
  rows with secrets redacted. Preferences shows per-session and cumulative token counts/cost where the provider
  reports them, and "not reported" otherwise — no invented cost numbers. Audit records provider id, model, token
  counts, and that a cloud call occurred, never the key or raw Authorization header.

## 5. Visual sensors, user-downloaded models, local feedback stores (Addendum 4)

Context (design in `architecture.md:354-441`, tests in `qa-oracle.md:279-303,793-894`): a deterministic local
visual toolbox (crop/zoom, filters, rectify, quality diagnostics, overlays, OCR adapter, line/sketch sensors) and
local sensor-gap/diagnosis feedback. Platform duties: decide what ships, keep models out of the installer, give
stores correct locations/permissions, and keep the no-telemetry/no-secret invariants testable.

- **[P] What ships — recommendation: 8 binaries, add `scarpa-vision`; keep `scarpa-sense`/`scarpa-trace`/
  `scarpa-eval` dev-only by removing runtime subprocess dependence on them.**
  - `loop/vision` (`scarpa-vision`, lib + bin) joins `SHIPPED_BINS`/`CRATES`; the suite/UI links it in-process on
    the bounded worker pool (`architecture.md:390-395`). The CLI exists for standalone `scarpa-agent` parity and
    tests (open question `architecture.md:586-587`; my recommendation: **ship it** — otherwise the installed
    standalone `scarpa-agent` silently lacks the toolbox and headless verification cannot run the vision ops).
    `scarpa-vision` links `scarpa_sense`/`scarpa_trace` libraries rather than shelling out to dev binaries.
  - **Rule:** no shipped binary may spawn a dev-only tool. For `scarpa-agent`'s current subprocess calls to
    `scarpa-sense`/`scarpa-trace` (`loop/agent/src/sensor.rs`; `architecture.md:359-362`), choose (a) link the
    libraries into `scarpa-agent`/`scarpa-vision` (preferred: payload stays 8 binaries, no extra version-lock
    members, no PATH/env resolution risk) or (b) invoke the shipped `scarpa-vision` CLI for the same ops. If the
    agent team insists on subprocess isolation for image decoding, then `scarpa-sense` (and `scarpa-trace` if
    invoked) must be promoted into the suite (9 or 10 binaries) — the `suite.json` machinery makes that a list
    change plus tests, but every promoted binary adds payload size and version-smoke/update-probe cost. Add a CI
    guard (source scan + test) that any `SCARPA_*_EXE` runtime override resolved by a shipped crate names a member
    of the suite or is test-only.
  - Payload delta of the 8th binary (and its image-decode deps; OCR engine linked or dlopen'd?) is **unmeasured**;
    measure release size and setup build time on the Windows host and CI runners before claiming "small".
- **[P] OCR/vision models: never in the installer; user-chosen, local, SHA-256-verified.**
  - Model weights/assets (OCR engine models, any future vision model) are **not** suite members and never enter
    the payload, `suite.json`, the zip/deb/DMG, or `install.json`. `scarpa-install --json` and `scarpa-update
    status` say `models_bundled: 0`; docs/UI say models are user-downloaded.
  - Location: the existing models dir (`%LOCALAPPDATA%\Scarpa\models\vision\…`, macOS `Application Support/Scarpa/
    models/vision/…`, Linux `$XDG_DATA_HOME/scarpa/models/vision/…`; `platform.rs:77-105`), one versioned
    subdirectory per engine/model id; `installed.json` records id, engine+model version, source URL, size,
    **SHA-256**, licence name/spdx + where the licence text is shown, downloaded_at, and the minimum Scarpa
    version that can use it. Download is explicit user action only, HTTPS, bounded size/time, temp file +
    post-download SHA-256 verify + atomic rename, licence displayed and accepted before download; failure leaves
    no partial file; no silent download at launch/turn/first-run (`qa-oracle.md:287-288,300-303`). Missing
    engine/model → typed `sensor_unavailable`/`OcrUnavailable` + sensor-gap record; no fabricated text.
  - Engine code vs model assets: a linked Rust OCR/vision library must be AGPL-3.0-compatible (update
    `THIRD_PARTY.md`/NOTICE, licence texts installed beside binaries or inside the app bundle); a system engine
    (e.g. distro `tesseract`) is an optional external tool discovered at runtime with typed unavailable if absent
    — document it in README/`--help`; do not add a hard `.deb` `Depends` on a heavy engine or auto-install it.
    Downloading a model must not require credentials; never log model URLs with tokens or any API keys.
  - Lifecycle: installer/uninstaller treat the whole models dir as user data (preserve on uninstall; `--purge
    --user-data` lists "N vision models, X MB, licences" separately from settings before deleting). App updates
    never delete models; if a catalog entry's min app version is unmet, UI marks it incompatible with an honest
    row and the sensor reports typed unavailable until the user updates/removes it. `.deb` removal leaves
    `$XDG_DATA_HOME/scarpa/models` untouched.
- **[P] Local-only feedback, diagnosis and derived-artifact stores.**
  - `scarpa.feedback/1` streams (`tool_wish`, `diagnosis`, `outcome`; `architecture.md:418-441`;
    `qa-oracle.md:292-298`) go under the user **data** dir (`%LOCALAPPDATA%\Scarpa\feedback\`,
    `Application Support/Scarpa/feedback/`, `$XDG_DATA_HOME/scarpa/feedback/`), append-only JSONL, size-rotated,
    user-only permissions (Windows current-user ACL, Unix dir `0700`/files `0600`). Not cache: the user may
    export them; not install root; not the plan folder. Writer redacts/bounds text; platform guarantee is
    location, permissions, retention cap and zero network — no telemetry, no upload path in the schema or code.
  - Derived-artifact store (`architecture.md:399-416`): `…/Scarpa/vision/<session-id>/` under the app data dir
    (or cache dir if the principal chooses session-scoped purge at quit), content-addressed, LRU by bytes/age
    with hard cap, sidecar `scarpa.artifact/1`; default session-scoped purge of unpinned artifacts at clean quit
    (cache semantics), session-end cleanup also runs on crash-recovery startup. Never inside the install root;
    never read/modified by installer/updater/uninstaller. Artifact records/audit contain ids, op chain, hashes,
    never raw image/audio bytes or keys; tests assert no outbound sockets and no secret markers in stores.
  - Uninstall keeps these as user data by default; `--purge-user-data` enumerates them (feedback, vision
    artifacts, downloaded models) with sizes and requires explicit confirmation. Diagnostics export is
    user-initiated to a user-chosen path (not auto-upload).
  - Disk budget: vision artifacts + rolling media cache share the user's free space; enforce per-store quotas,
    surface typed disk-full/quota rows, never evict feedback/diagnosis (small, append-only) to make room for
    artifacts. Feed-back store growth per 1k records is measured (qa-oracle asks for it) before setting caps.
  - Env/test overrides for all new dirs (`SCARPA_DATA_DIR`-style or per-store env) so tests never touch a real
    profile; document them as test/dev only.

## 6. Cross-platform specifics and what can be verified where

- **Windows x64 (verifiable on this host)**: install/uninstall/update roundtrips in temp `--dir`; full-suite layout
  validation; process guard with real copied processes for relay/bridge names; single-instance named pipe
  (loopback, no elevation); isolated registry/COM shortcut test (existing mechanism
  `SCARPA_INSTALL_TEST_REGISTRY_ROOT`, `installer-build.md:314-318`). Not verifiable here: real Start Menu /
  Apps & Features UI, Defender Firewall prompt wording (varies by Windows build), SmartScreen (unsigned setup gets
  "unknown publisher"; Authenticode changes reputation only over time), Credential Manager roundtrip on other
  machines.
- **macOS 15+ arm64 (CI runner only here; real Mac needed for user-facing checks)**: bundle/Info.plist/suite.json,
  tar/DMG contents, `codesign` on each Mach-O then bundle (avoid `--deep` as the only signing; sign finished
  `Scarpa-Setup-*-macos-arm64` helper too since appended payload changes the file), notarization/stapling of the
  DMG (and the standalone helper asset if distributed), Gatekeeper first launch, Application Firewall prompt,
  LaunchServices `.scarpa` open → single-instance `open` event, keychain access from a signed app.
- **Linux x64/arm64 (CI runners; real desktop needed)**: setup/tar/deb build + `dpkg-deb -c` content checks,
  `.desktop`/MIME via `desktop-file-validate` if available, `dpkg -i`/upgrade/remove in a container, process guard
  via `/proc`. Not provable on CI: real Wayland/X11 session launch, `update-desktop-database` integration in
  GNOME/KDE, ufw/firewalld behavior, Secret Service availability, portal prompts.
- **Signing reality check**: signing hooks exist for Windows payload binaries + NSIS and macOS app +
  DMG (`packaging/windows/package.ps1:56-66`; `packaging/macos/package.sh:60-66,104-116`), but **no hook signs the
  native `Scarpa-Setup-*` executable** (Windows or macOS) after payload append — the exact file users download.
  Add signing as the last step of `cargo xtask setup`/release when cert secrets exist, and remember `append_setup`
  must run before signing; verify the signature and (macOS) notarize the helper. Unsigned builds must keep saying
  so honestly in the release notes and UI/docs.

## 7. Phasing plan (each slice: contract text → implementation → independent tests → build report)

1. **I0 — suite membership manifest & strict packaging** (no runtime behavior change). Generated `scarpa.suite/1`
   (`suite.json`) emitted at package time; one membership source consumed by xtask, `loop/install`, `loop/update`
   (with an agreement test against `versioning.md`/`examples/gallery.json`); strict
   `stage_payload`/`verify_versions`/`package`/`setup`; packaging scripts + `.deb` symlink loops iterate the list;
   job-level env in release, check in CI; retire NSIS default; fix `.deb` copyright to AGPL-3.0-or-later; add icons
   or remove `Icon=`. Files: `tools/xtask/src/main.rs`, `loop/install` (append-time membership check belongs here
   too), `packaging/*`, `.github/workflows/{ci,release}.yml`, contracts `installer.md`, `install-update.md`,
   `packaging/README.md`. Tests: new xtask unit tests + payload fixtures missing any member fail; packaging script
   checks run in CI matrix; adding a fake 8th member to the list propagates to every surface (proves the "7→8" path).
2. **I1 — installer & updater validation + lifecycle safety.** `extract::validate_extracted_layout` requires the
   full declared suite for all targets; `install.json` → `scarpa.install/2` with per-file sha256 + suite report +
   `bundled_models: []`; JSON `suite` field; update manifest target carries suite membership/digests; update
   `validate_payload_layout` full-suite + forward-growth rule (old updater accepts signed 8-binary release); update
   apply/rollback path-scoped process guard across all payload binaries + siblings; post-swap/pre-pending version
   probe of every shipped binary; uninstall cleans swap siblings and reports; `.deb` `prerm` warning. Docs:
   `installer.md`, `install-update.md`, `versioning.md` (suite version-lock sentence), build reports. Tests:
   extend/new integration files (existing 2-binary fixtures live in oracle paths — changing them is an
   `Oracle-change:` commit separate from product code, with reason "suite contract requires all declared suite
   members + examples"; independent pod adds property tests for partial payloads, 7-binary archive vs 8-binary
   manifest, mixed versions, running helper refusal, swap-sibling guard).
3. **I2 — launch/runtime hooks (depends on desktop/relay-window design).** Single-instance IPC + second-launch
   open/focus + cross-root refusal + `--no-instance` test switch; UI supervisor for relay/bridge with lazy start and
   parent-death; `--suite-status` and launch version check; update quit coordination via primary instance;
   data-dir API for audit/workspaces/media cache/vision artifacts/feedback and Linux install-root split (if
   approved); provider config module (`scarpa.providers/1`, secret references, keychain adapters, redaction tests)
   + first-run Preferences state and privacy disclosure. Docs: `install-update.md` (paths table, data dirs),
   `start-state.md` untouched unless first-run content changes, `speech.md`/`agent-sdk.md` as needed by the
   architecture memo. Tests: fake provider servers offline; keychain mocked behind a trait; single-instance
   loopback tests; supervisor kill-on-crash tests; data-dir isolation tests.
4. **I2b — suite growth for visual sensors (paired with architecture S5 `loop/vision` + feedback slice).**
   Add `loop/vision` to `CRATES` and `SHIPPED_BINS` (8 binaries), regenerate `suite.json`, version smoke and update
   probe include it; implement `scarpa-vision models` download/list/remove against the user models dir with SHA-256,
   licence display, atomic install and `sensor_unavailable` when absent; feedback/diagnosis JSONL and artifact store
   dirs with user-only permissions, size caps/rotation, session purge, no-network/redaction tests; remove
   `scarpa-agent`'s runtime dependence on dev-only `scarpa-sense`/`scarpa-trace` (link libs or route through
   `scarpa-vision`; CI guard for `SCARPA_*_EXE` runtime overrides). Docs: `install-update.md` (shipped list,
   models dir, data dirs), `versioning.md` (8th binary), `installer.md`, `docs/paper-loop/visual-sensors.md` +
   `sensor-feedback.md` (owned by architecture; platform links them), `THIRD_PARTY.md`, build reports.
5. **I3 — signing/notarization hooks (when certs exist).** Sign finished setup executables; per-binary macOS
   signing + helper notarization; release-note honesty. No functional dependency for I0–I2b.

## 8. Risks and open questions for the principal

- **[Q1]** Strict-by-default packaging (no partial installer; `package` fails if any declared suite member is
  missing) — confirm; devs still get partial `build/` for single-crate work. Also align `architecture.md:460`
  ("layout requirement stays ui+loop") with the SUITE proposal.
- **[Q2]** Linux install root vs data collision under `$XDG_DATA_HOME/scarpa`: move payload to a subdir/app root
  (clean separation) or keep and only document? Recommendation: separate now (0.2.0 pre-release).
- **[Q3]** Single instance scope: per-user one Scarpa (recommended) vs per-install-root; what should a second
  install root do (recommended: typed refusal naming the running install, no forwarding).
- **[Q4]** Relay lazy start at first feature use vs at UI launch (recommended: lazy — avoids firewall prompt and
  idle port on first launch).
- **[Q5]** Persistent self-signed TLS cert in user data dir vs current ephemeral per-session cert (phone warning
  every session vs once per rotation).
- **[Q6]** `--purge-user-data` opt-in naming/scope, and whether clean uninstall deletes the rolling media buffer by
  default (recommended: yes, it is cache) while keeping audit/settings/models.
- **[Q7]** Certificates: without Authenticode and Developer ID/notarization, Windows SmartScreen warns and macOS
  Gatekeeper blocks the unsigned app on other Macs; the whole "smooth install" goal depends on these certs existing.
  Who owns obtaining them and when?
- **[Q8]** Agent/bridge audit + workspace location when UI-embedded: moving defaults from `<workspace>/.scarpa-*` to
  app data for embedded mode (standalone CLI unchanged) — confirm nothing depends on the old path for UI runs.
- **[Q9]** Version probe of shipped binaries during update (execute staged binaries from
  `<data>/updates/staged/<ver>`): acceptable policy and on CI-runner timing; security reviewers should treat staged
  binaries as untrusted-but-signature-verified — is executing them for `--version` before swap acceptable, or
  should the check be limited to digest-pinned per-file manifest + post-swap probe? (Recommendation: manifest
  digests for membership at stage, probe every shipped binary after swap before boot-ok commits, rollback on
  mismatch.)
- **[Q10]** Vercel "token pass" meaning (API key vs `VERCEL_OIDC_TOKEN` vs request-scoped BYOK) must be confirmed by
  the architecture/agent owner; platform supports all three credential classes without schema change.
- **[Q11]** Ship `scarpa-vision` as the 8th binary (recommended: standalone `scarpa-agent` parity and headless
  tests) or link it internal-only? And for runtime sensors: link `scarpa_sense`/`scarpa_trace` libraries into suite/
  agent/vision (recommended: keeps 8 binaries) vs promote `scarpa-sense` (+ `scarpa-trace`) into the shipped suite
  (9–10 binaries) to keep subprocess isolation?
- **[Q12]** OCR engine and model assets: which engine/licence (AGPL-compatible) and whether a Rust-linked engine
  ships inside `scarpa-vision` (code is fine if licence-compatible; weights are never bundled) or OCR is an
  optional externally-installed tool first. Platform requires user-chosen, SHA-256-verified model downloads with
  licence display and typed unavailable; confirms qa-oracle Q8.
- **[Q13]** Derived-artifact retention: session-scoped purge at quit (recommended; artifact store is cache-like)
  vs persisted across sessions in the data dir with a quota; timer/size bounds for feedback JSONL rotation.

## 9. What must be measured before claiming done

- Full `cargo xtask ci` on all four targets with suite-strict staging and version smoke (must fail if one declared
  binary is removed — test on a branch by temporarily excluding a crate's output).
- Setup installer wall time on Windows with the strict suite unchanged (existing measured 0.19–0.52 s without shell /
  0.77–1.07 s with shell integration, `installer-build.md:484-497`); update swap + N-probe + boot-ok timing on each
  runner; uninstall with relay/bridge/vision helper running refuses and succeeds after quit.
- Suite growth: release payload size delta of `scarpa-vision` (8th binary) and setup build/compression time; a
  fake-8th-member test proving every packaging/install/update surface follows `suite.json`; 8-binary staged payload
  applied by a 7-list updater via manifest-declared membership.
- Vision models/stores: download verifies SHA-256 and licence acceptance, refuses wrong hash/oversized body with no
  partial file, never fires without explicit user action, `sensor_unavailable` when absent; feedback JSONL and
  artifact store have user-only permissions, stay under caps, contain no secret markers/raw image bytes in
  audit, and tests/source scan show zero outbound network in the sensor crate; uninstall preserves them, purge
  enumerates sizes; disk-full/quota rows are typed.
- Single-instance: second launch latency/focus, stale-endpoint takeover, cross-root refusal; supervisor: UI killed
  (hard) leaves zero relay/bridge processes on Windows/macOS/Linux.
- Credential hygiene: no configured secret value appears in settings, provider config, audit, logs, JSON reports or
  Error Inbox output in tests covering each auth class; keychain unavailable fallback is env-only/typed.
- Linux/macOS runtime items in §6 are not claimed from this Windows host — they require the CI matrix and a real
  Mac/desktop/phone; say so in every build report until observed.
