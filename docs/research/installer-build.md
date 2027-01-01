# Native self-extracting installer — build report (`scarpa-install`)

Date: 2027-01-01. Host: Windows x64, worktree on C:, cargo target dir on C:
(`scripts/env.ps1`), Rust/cargo 1.101.0. New crate: `loop/install` (package
`scarpa-install`, lib `scarpa_install`, bins `scarpa-install` +
`scarpa-uninstall`). Normative contract:
[docs/paper-loop/installer.md](../paper-loop/installer.md); companion:
[docs/paper-loop/install-update.md](../paper-loop/install-update.md).

North-star: consulted — reports only claim installed/registered when the layout and
shell integration actually succeeded (a failed shell integration rolls back the
payload and reports a typed error); an existing payload with an unreadable version is
refused unless `--force` rather than assuming same/newer; uninstall refuses while
processes from that install run and never touches plans/settings/models/audit/updater
state (bullets 1–2, 5 of "When to consult it").

No existing crate, `tools/xtask`, `packaging/`, `.github/` or other in-flight files
were modified; only `loop/install/` and this document are new.

## Outcome

Implemented and validated locally (Windows x64; see
[Validation](#validation-measured-2027-01-01) and
[Deferred / not verified](#deferred--not-verified)):

- **Single-file self-extracting setup executable**: a bare stub binary
  `scarpa-install[.exe]` with a deterministic compressed payload archive appended
  followed by a fixed 256-byte `SCARPA-SETUP/1` footer (magic, format version, target
  id, product version, compression id, archive format, entry count, compressed size,
  uncompressed size, SHA-256 of compressed payload, SHA-256 of uncompressed archive).
  The installer reads `current_exe`'s tail, validates magic/format/bounds, both
  SHA-256 digests and the archive (paths/limits/duplicates/count) **before writing
  anything**.
- **Append helper library API** for xtask/release packaging (`append_setup` /
  `append_installer`): given stub path, payload directory, target id, version,
  compression and output path it builds the archive, compresses it, writes
  stub + payload + footer to a temp sibling, verifies the file by reading it back
  through the installer's own reader, and atomically renames it into place.
- **Install** to the updater's exact layout (`Layout::FlatBin`: `<root>/bin`;
  `Layout::MacApp`: `<root>/Scarpa.app`) via sibling staging + rename, install
  manifest (`<root>/install.json` on FlatBin), installed small companion uninstaller
  (`<root>/scarpa-uninstall[.exe]`, the bare stub prefix copied without the payload),
  version gate (same/newer/unknown refused unless `--force`; older→newer allowed),
  direct Win32/freedesktop/macOS shell integration, optional `--launch`. Failures
  clean staging and leave any previous install untouched; a failure after the payload
  swap (manifest/uninstaller/shell integration) rolls the payload, manifest,
  uninstaller and shell entries back.
- **Uninstall** (`scarpa-uninstall[.exe]` or `scarpa-install --uninstall`): bounds-
  waited process guard refusing while any process runs from the installed payload
  (UI/relay/agent/any payload binary), removes only this root's shell integration,
  payload, manifest and installed uninstaller; preserves plans/settings/models/audit
  dirs, `updates/`, and updater swap siblings (`bin.previous`, `bin.next`,
  `Scarpa.previous.app`, `Scarpa.next.app`).
- **CLI**: `scarpa-install [--dir DIR] [--yes] [--launch]
  [--no-shell-integration] [--force] [--json] [--quiet] [--bin-link]` and
  `--uninstall` alias; `scarpa-uninstall [--dir DIR] [--yes]
  [--no-shell-integration] [--json] [--quiet] [--wait-ms N]`; `--version`/`-V`,
  `--help`/`-h`. Exit 0 success, 1 typed runtime error
  (`scarpa-install for <subject>: <reason>` / `scarpa-uninstall for ...` on stderr),
  2 usage. `--json` prints exactly one compact JSON result object on stdout; on error
  stdout stays empty and the typed line goes to stderr (same convention as
  `scarpa-update`). Progress goes to stderr unless `--quiet`/`--json`.
- **No network access, no admin elevation, no telemetry, no PowerShell/cmd/bash at
  install or uninstall time**; unsigned until Authenticode/Developer ID certificates
  exist (documented limit, same signing policy as `install-update.md`).

## Crate layout

```
loop/install/
  Cargo.toml / Cargo.lock / build.rs   VERSION + target triple/id baked at build time
  src/
    lib.rs          exports, VERSION/TARGET_TRIPLE/version_line
    error.rs        InstallError variants, kind(), exit_code(), render(prog)
    semver.rs       SemVer 2.0.0 parse/precedence (version gate)
    target.rs       target ids, Layout, platform default roots/dirs
    util.rs         hex/SHA-256, random suffix, bounded read, atomic writes, modes
    footer.rs       256-byte SCARPA-SETUP/1 footer encode/decode/validate/offsets
    archive.rs      SCARPA-AR/1 deterministic archive + updater safe-path rules/limits
    compress.rs     none / deflate (flate2/miniz_oxide) / zstd; DEFAULT_COMPRESSION
    payload.rs      payload collection (macOS bundle assembly), append helper,
                    read_setup_payload (validation before writes), stub-prefix copy,
                    Info.plist template
    extract.rs      extraction into fresh staging, bounded parallel writes, layout check
    install.rs      version gate, staging/swap, rollback, manifest, launch, reports
    uninstall.rs    root inference, process guard, cleanup, reports
    shell.rs        integration dispatch
    win_shell.rs    pure registry/shortcut plan + cfg(windows) Win32 COM/registry
    linux_shell.rs  pure desktop/MIME helpers + cfg(target_os="linux") integration
    macos_shell.rs  plist version parser + cfg(target_os="macos") bin-link integration
    process.rs      /proc, Toolhelp+QueryFullProcessImageNameW, libproc; bounded wait
    cli.rs          argument parsing, prompts, help/version, JSON/human output
    bin/scarpa-install.rs / bin/scarpa-uninstall.rs
  examples/measure.rs   developer measurement helper (not in the stub)
  tests/integration_tests.rs  end-to-end CLI integration tests
```

Dependencies (pinned in `loop/install/Cargo.toml` + committed `Cargo.lock`):
`serde =1.0.230`, `serde_json =1.0.157`, `sha2 =0.10.9`, `getrandom =0.3.4`,
`flate2 =1.1.11` (`default-features=false`, `rust_backend` → miniz_oxide 0.9.1),
`zstd =0.14.3` (`default-features=false` → zstd-safe 8.5.0, zstd-sys 2.2.1+zstd.1.6.0,
fetched online at first build), target-windows `windows-sys =0.61.2` with features
`Win32_Foundation`, `Win32_Security`, `Win32_System_Com`,
`Win32_System_Diagnostics_ToolHelp`, `Win32_System_Registry`,
`Win32_System_Threading`, `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`; dev
`tempfile =3.27.0`. Release profile: `opt-level = 3`, `lto = "thin"`,
`codegen-units = 1`.

## Footer and archive formats

### `SCARPA-SETUP/1` footer (last 256 bytes of the setup executable, little-endian)

| offset | size | field |
| --- | --- | --- |
| 0 | 16 | magic `SCARPA-SETUP/1\0\0` |
| 16 | 4 | footer format version (`1`) |
| 20 | 4 | payload compression id (`0` none, `1` deflate, `2` zstd) |
| 24 | 4 | payload archive format (`1` = `SCARPA-AR/1`) |
| 28 | 4 | target id length (`1..=32`) |
| 32 | 4 | product version length (`1..=32`) |
| 36 | 4 | payload entry (file) count (`1..=2048`) |
| 40 | 8 | compressed payload size (`1..=512 MiB + 4 MiB`) |
| 48 | 8 | uncompressed archive size (`1..=512 MiB + 4 MiB`) |
| 56 | 32 | SHA-256 of the compressed payload bytes |
| 88 | 32 | SHA-256 of the uncompressed archive bytes |
| 120 | 32 | target id UTF-8, zero padded |
| 152 | 32 | product version UTF-8, zero padded |
| 184 | 72 | reserved, must be zero |

The compressed payload sits immediately before the footer; everything before it is
the stub prefix (the bare stub binary bytes). `layout_offsets` checks
`file_len >= 256` and `compressed_size <= file_len - 256`; `read_setup_payload`
additionally rejects unsupported target ids (footer must be a supported target id; the
installer then requires `footer.target == host_target`), invalid SemVer, non-zero
padding/reserved bytes, bad magic/format/archive ids, unsupported compression ids and
out-of-range sizes/entry counts. Both SHA-256 digests are compared before any file is
written; the archive is then parsed fully (magic, entry count == footer count, safe
canonical paths, duplicate detection, mode bits ⊆ `0o777`, per-file ≤ 256 MiB, total
≤ 512 MiB, no trailing bytes) before any staging directory is created.

### `SCARPA-AR/1` deterministic archive (uncompressed)

- 12-byte magic `SCARPA-AR/1\0`, `u32` entry count (LE).
- Repeated, **sorted by path bytes**: `u32` path length, UTF-8 path, `u32` mode
  (permission bits, e.g. `0o755`/`0o644`), `u64` size, file bytes.
- Files only (no symlinks, directories, hardlinks or special entries). Paths are
  canonical relative paths with `/` separators (no backslashes, empty/`.`/`..`
  components). The append helper refuses symlinks/special files/symlink directories in
  the payload directory, non-UTF-8 names, duplicate entries, and payloads with no
  regular files.
- Safe-path rules are the same as `scarpa-update`'s safe archive extraction: refuses
  absolute/drive-prefixed paths, `..`, `:` anywhere, NUL, components ending in
  space/dot, Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1..9`,
  `LPT1..9`), path length > 512 chars, depth > 32 components, > 2048 entries, > 256
  MiB per file, > 512 MiB total extracted. Checked on build and again on parse.
- Deterministic: entry order and bytes depend only on the payload file tree (sorted
  traversal and sorted archive entries), not on filesystem enumeration order.

### Payload layout mapping (`build_payload_files`)

- FlatBin targets (`windows-x64`, `linux-x64`, `linux-arm64`): the payload directory
  is archived as-is (flat shipped binaries + `examples/…`), extracted into
  `<root>/bin`. Shipped binary names at the root get mode `0o755` and other files
  preserve an executable bit if present on Unix (else `0o644`; Windows ignores modes).
  Layout validation requires `scarpa-ui[.exe]` and `scarpa-loop[.exe]` as regular
  files.
- `macos-arm64`: from the same **flat** staged payload directory the helper assembles
  the bundle inside the archive: root regular files → `Scarpa.app/Contents/MacOS/<name>`
  (0755), `examples/…` → `Scarpa.app/Contents/Resources/examples/…`, other
  directories → `Scarpa.app/Contents/Resources/<name>/…`, plus generated
  `Scarpa.app/Contents/Info.plist` (identical template to
  `packaging/macos/Info.plist.in` with `@VERSION@` substituted; unit test checks the
  template matches the packaging file) and `Contents/PkgInfo` (`APPL????`). A payload
  directory that already contains `Scarpa.app/` is archived as that bundle (missing
  Info.plist/PkgInfo are generated). Layout validation requires every archive entry
  under `Scarpa.app/` and regular files `Contents/MacOS/scarpa-ui`,
  `Contents/MacOS/scarpa-loop`, `Contents/Info.plist`.

## Compression choice and measurements

Measured with `cargo run --offline --release --example measure -- <stub>
dist/payload/windows-x64 windows-x64 0.1.0 <out>` on the real staged Windows release
payload (7 shipped binaries + 9 examples + `gallery.json`, 17 files, 45,282,760 bytes
= 43.19 MiB archive; Rust release build with `lto="thin"`):

| compression | compressed bytes | ratio | compress time | decompress best | decompress throughput |
| --- | ---: | ---: | ---: | ---: | ---: |
| none (`0`) | 45,282,760 | 100.0% | 7.9–11.5 ms | 8.4–9.5 ms | 4523–5130 MB/s |
| deflate (`1`, flate2 level 1 / miniz_oxide) | 20,768,096 | 45.9% | 341–494 ms | 207–271 ms | 159.2–208.5 MB/s |
| **zstd (`2`, level 1, DEFAULT)** | **19,200,224** | **42.4%** | **140–227 ms** | **54.8–74.0 ms** | **583.2–788.5 MB/s** |

Ranges cover two measurement runs on this host (the second run ran while the host was
busier); both real backends stay above the 150 MB/s decompression floor, with deflate
close to it under load. **zstd is chosen** (`DEFAULT_COMPRESSION = Compression::Zstd`)
because it is ~3.6× faster to decompress, ~2.2–2.7× faster to compress, and produces a
7.5% smaller payload than miniz deflate. Release test
`compress::tests::decompression_throughput_floor_for_default_compression` (24 MiB
synthetic data, best of 5, skipped in debug builds) measured **1437.4 MB/s** and
asserts ≥150 MB/s. The footer keeps the compression id so deflate/none payloads remain
readable; `append_setup` accepts an explicit `Compression` (or
`Compression::parse("zstd"|"deflate"|"none")`).

`read_setup_payload` on the produced 19,949,024-byte setup: best of 5 = **103.5–139.9
ms** total (read + footer/size + compressed SHA-256 ≈ 25–27 ms; zstd decompress +
allocation + archive SHA-256 ≈ 83–119 ms).

Sizes (final release build): base stub `scarpa-install.exe` **748,544 bytes**,
`scarpa-uninstall.exe` **747,008 bytes** (no payload embedded in the build artifact);
setup executable `Scarpa-Setup-0.1.0-windows-x64.exe` **19,949,024 bytes** (748,544 stub
+ 19,200,224 compressed payload + 256 footer).

## Append helper API for xtask / release packaging

Public library API (also re-exported from the crate root):

```rust
use std::path::Path;
use scarpa_install::{
    append_setup, append_installer, AppendOptions, AppendReport, Compression,
    DEFAULT_COMPRESSION, read_setup_payload,
};

// Convenience form (what xtask should call):
pub fn append_setup(
    stub: &Path,          // bare `scarpa-install[.exe]` built in release, NO footer
    payload_dir: &Path,   // staged flat payload dir (7 binaries + examples/gallery.json)
    target: &str,         // "windows-x64" | "macos-arm64" | "linux-x64" | "linux-arm64"
    version: &str,        // SemVer from VERSION, e.g. "0.1.0" or "0.2.0-beta.1"
    compression: Compression, // DEFAULT_COMPRESSION (= Zstd) or Compression::parse(..)
    output: &Path,        // dist/Scarpa-Setup-<version>-<target>[.exe]
) -> scarpa_install::InstallResult<AppendReport>;

// struct form (same behavior):
append_installer(&AppendOptions::new(stub, payload_dir, target, version, compression, output))
```

What it does and guarantees:

- Validates target id, SemVer version, stub exists and is a regular non-empty file and
  does **not** already have a valid `SCARPA-SETUP/1` footer; refuses `output == stub`.
- Builds the deterministic archive for `target` from `payload_dir` (for
  `macos-arm64` this assembles the `Scarpa.app/` tree with Info.plist/PkgInfo from the
  flat payload as described above), compresses at the fast level, hashes both forms,
  encodes the footer.
- Writes `stub + compressed + footer` to a temp sibling of `output` (creating parent
  dirs), sets mode 0755 on Unix, verifies the temp file by calling
  `read_setup_payload` on it and checking footer equality, entry count and archive
  parse, then atomically replaces `output`; failures remove the temp file and leave
  no partial output.
- `AppendReport` (`scarpa.install.append/1`): `output`, `target`, `version`,
  `compression`, `stub_bytes`, `installer_bytes`, `compressed_bytes`,
  `uncompressed_bytes`, `entry_count`, `payload_sha256`, `archive_sha256`,
  `verified` (always true on success), `elapsed_ms`, `built_at`.

Expected xtask integration (not wired in this workstream — manager wires after):

1. Build the stub: `cargo build --release --manifest-path loop/install/Cargo.toml`
   (produces `scarpa-install[.exe]` and `scarpa-uninstall[.exe]` in the active cargo
   target dir; keep the bare `scarpa-install[.exe]` as the packaging stub — do not
   append to the copy in `build/` if other steps reuse it).
2. Add `scarpa-install = { path = "../../loop/install" }` to `tools/xtask/Cargo.toml`
   (or run a helper binary that calls the library) and call `append_setup` after
   `stage_payload` has produced `dist/payload/<target>/`:
   ```rust
   let out_name = format!(
       "Scarpa-Setup-{version}-{target}{}",
       if target == "windows-x64" { ".exe" } else { "" }
   );
   let out = dist_dir.join(out_name);
   let report = scarpa_install::append_setup(
       &stub_path, &payload_dir, target, version,
       scarpa_install::DEFAULT_COMPRESSION, &out,
   )?;
   // report.verified == true; report.payload_sha256/archive_sha256 are the footer digests.
   ```
   Output naming matches the contract: `Scarpa-Setup-<version>-<target>` and
   `Scarpa-Setup-<version>-<target>.exe` on Windows. The same flat payload directory
   is used for all four targets (including macOS; the helper assembles `Scarpa.app`).
3. Add `install` to the crate list `cargo xtask ci` unit-tests/builds (`loop/install`);
   Windows CI runs the integration tests (`--dir <temp> --no-shell-integration`);
   Linux/macOS CI should also run them (they are portable and build their own tiny
   host-target payload). The release workflow lists the `Scarpa-Setup-*` files in
   GitHub Release assets (and DMG helper where the macOS DMG wiring is done).
4. Optional: verify assets with `read_setup_payload(&out)` (checks footer bounds and
   both SHA-256 values; `append_setup` already verifies once).

## Shell integration

### Windows (`cfg(windows)`, direct Win32 via `windows-sys 0.61.2`, no scripts)

- **Start Menu shortcut**: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Scarpa.lnk`
  created with raw COM vtable calls: `CoInitializeEx` → `CoCreateInstance(CLSID_ShellLink)`
  → `IShellLinkW::SetPath(<root>\bin\scarpa-ui.exe)`, `SetWorkingDirectory(<root>\bin)`,
  `SetDescription("Scarpa")`, `SetIconLocation(<ui>, 0)` → `QueryInterface(IPersistFile)`
  → `IPersistFile::Save(<lnk>, TRUE)`. `IShellLinkW`/`IPersistFile` vtables are defined
  locally because `windows-sys` does not ship COM interface declarations; the COM
  create/read roundtrip is unit-tested on Windows (`com_shell_link_creates_real_lnk_and_reads_target_back`).
- **HKCU `Software\Scarpa`**: `InstallDir` (root), `Version` (product version).
- **HKCU `Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa`**: `DisplayName`
  = `Scarpa`, `DisplayVersion` = version, `Publisher` = `Scarpa`, `InstallLocation` =
  root, `DisplayIcon` = `<root>\bin\scarpa-ui.exe`, `UninstallString` =
  `"<root>\scarpa-uninstall.exe"`, `NoModify` = DWORD 1, `NoRepair` = DWORD 1.
- **`.scarpa` association**: `Software\Classes\Scarpa.Plan` default = `Scarpa Plan`,
  `DefaultIcon` = `<root>\bin\scarpa-ui.exe,0`, `shell\open\command` =
  `"<root>\bin\scarpa-ui.exe" "%1"`; `Software\Classes\.scarpa` default = `Scarpa.Plan`.
  No admin (HKCU only). `--no-shell-integration` skips shortcut + all registry writes.
- **Uninstall cleanup**: removes shortcut only if its COM target is this root's UI (or
  when the shortcut read fails and `HKCU\Software\Scarpa\InstallDir` matches root);
  removes `Software\Scarpa` only if `InstallDir` matches root; removes the Uninstall
  key only if `InstallLocation` matches root (fallback: parsed `UninstallString`
  executable matches this root's uninstaller); removes `Scarpa.Plan` and `.scarpa`
  only if the open command points at this root's UI (and `.scarpa` still says
  `Scarpa.Plan`). Another install's entries are never clobbered.
- **Test/dev isolation override**: `SCARPA_INSTALL_TEST_REGISTRY_ROOT` (accepted only
  as `Software\ScarpaInstallTest` or `Software\ScarpaInstallTest\<safe-segment>`)
  prefixes every HKCU key read/written so integration tests can exercise the real
  registry + COM shortcut without touching the user's real `Software\Scarpa`. Used by
  `windows_shell_integration_end_to_end_in_isolated_registry_and_appdata`.

### Linux (`cfg(target_os="linux")`)

- Payload extracted into `<root>/bin` (default root `$XDG_DATA_HOME/scarpa` or
  `~/.local/share/scarpa`; `XDG_DATA_HOME` respected).
- Writes `$XDG_DATA_HOME/applications/scarpa.desktop` (`Exec=<root>/bin/scarpa-ui %F`,
  `MimeType=application/x-scarpa;`, `Icon=scarpa`, `StartupWMClass=scarpa-ui`,
  Categories/GenericName/Comment per existing packaging), quoting the Exec path when
  needed (`desktop_exec_quote`).
- Writes `$XDG_DATA_HOME/mime/packages/scarpa.xml` (`application/x-scarpa`, glob
  `*.scarpa`, magic `SCMB` at offset 0 — identical to `packaging/linux/scarpa.xml`).
- Writes `<root>/install.json` (`scarpa.install/1`: `version`, `target`, `files`
  relative to root with `bin/` prefix, `file_count`, `created_at`) on all FlatBin
  roots (Linux contract + Windows version manifest; macOS uses Info.plist).
- Optional `~/.local/bin/scarpa-ui` symlink when `~/.local/bin` already exists as a
  directory or `--bin-link` is passed (creating `~/.local/bin` only with the flag);
  refuses to overwrite a non-matching file/symlink.
- Runs `update-desktop-database` / `update-mime-database` best-effort only when the
  tool is already found on `PATH` and the target dir exists; failures ignored, never
  required.
- Uninstall removes the desktop file only if its `Exec=` points at this root, removes
  the MIME XML only if it equals the generated definition, removes the bin symlink
  only if it still points at this root's `scarpa-ui`, and refreshes the databases
  best-effort when tools exist. `--no-shell-integration` skips all of this.
- Pure helpers (desktop text, Exec quoting/parsing, MIME XML, link decisions, paths)
  are unit-tested on every host.

### macOS (`cfg(target_os="macos")`)

- Default root `~/Applications`; payload is installed as `<root>/Scarpa.app` via
  sibling staging directory + rename; old app is moved to a hidden
  `.scarpa-install-previous-*` sibling and restored on failure, removed on commit;
  updater siblings `Scarpa.previous.app` / `Scarpa.next.app` are untouched.
- `--bin-link` creates `/usr/local/bin/scarpa-ui` → `<root>/Scarpa.app/Contents/MacOS/scarpa-ui`
  (creating `/usr/local/bin` if needed); refuses to overwrite a different file/symlink;
  errors name permission denial and suggest omitting `--bin-link`. Any integration
  failure rolls back the app swap. Uninstall removes the link only if it points at
  this root's UI and removes `<root>/Scarpa.app`; root directory is never removed.
- `Scarpa.app/Contents/Info.plist` carries the version (`CFBundleShortVersionString`);
  installed-version detection parses that key (pure parser tested on every host).
- Process guard on macOS uses libproc `proc_listallpids`/`proc_pidpath` (no `ps`).

### Process guard

- `running_installed_processes(payload_dir)` lists processes whose executable path is
  inside the installed payload dir: Windows Toolhelp snapshot +
  `QueryFullProcessImageNameW`; Linux `/proc/<pid>/exe`; macOS libproc
  `proc_pidpath`. Excludes the current process. Windows path matching is
  slash-normalized/case-insensitive with trailing separators tolerated; sibling
  directories (`bin2`) do not match.
- Uninstall waits bounded (`--wait-ms`, default 3000 ms, max 60 000 ms) polling every
  100 ms; if processes remain it refuses with a typed `Process` error
  (`processes from this install are still running: <names+pid, bounded to 8 and 512
  chars>; close them and retry`) and leaves the install untouched. `--force` is not
  accepted by the uninstall CLI (unknown option, usage exit 2); there is no bypass.
- Tested on Windows with a copied `PING.EXE` running as
  `<root>\bin\scarpa-relay.exe` (spawned for 30 s, killed after the refusal) and on
  Unix CI paths with a copied `/bin/sleep` as `<root>/bin/scarpa-relay` (portable
  test code).

## Install / rollback transaction

1. Read + validate setup (`read_setup_payload`: footer, bounds, compressed SHA-256,
   decompress bounded, archive SHA-256), then `parse_archive` (count/paths/limits).
2. Check host target matches footer target; resolve root; version gate:
   - payload dir absent → fresh install;
   - version known (FlatBin `install.json`; Windows HKCU fallback if manifest absent;
     macOS `Info.plist`) and incoming ≤ installed → typed `AlreadyInstalled` unless
     `--force` (message points to `--force` and `scarpa-update`);
   - existing payload with unknown/unreadable version → refused unless `--force`;
   - incoming > installed → replaces without `--force`.
3. Create root (tracked if newly created for cleanup), extract archive entries into
   hidden sibling `.scarpa-install-stage-<pid>-<rand>` (parallel file writes up to 4
   threads when total ≥ 4 MiB; parents created first; `create_new` files), validate
   target layout (`scarpa-ui`/`scarpa-loop` + macOS Info.plist; macOS entries confined
   to `Scarpa.app/`).
4. Move existing payload dir (`bin` / `Scarpa.app`) to hidden sibling
   `.scarpa-install-previous-*`, rename staged payload into place (same-volume atomic
   rename), then copy the setup's bare stub prefix (`0..stub_len`) to
   `<root>/scarpa-uninstall[.exe]` (old uninstaller moved aside), write
   `<root>/install.json` atomically (FlatBin).
5. Apply shell integration; on failure restore prior integration (old version) or
   remove newly created entries pointing at root, restore old payload/manifest/
   uninstaller, remove staging, return the typed `Shell` error.
6. Commit: delete old payload backup, old uninstaller backup, temp files; optional
   `--launch` spawns `scarpa-ui[.exe]`/`Scarpa.app/Contents/MacOS/scarpa-ui` detached
   (null stdio; DETACHED_PROCESS|CREATE_NEW_PROCESS_GROUP on Windows, setsid on Unix).
   A launch spawn failure is a typed `Launch` error naming that the install itself
   succeeded.

`--dir` semantics: FlatBin = install root (payload under `<root>/bin`); macOS = parent
directory of `Scarpa.app` (default `~/Applications`). Uninstall root resolution:
explicit `--dir` → parent of a running `scarpa-uninstall[.exe]` (unless it is a
cargo-built standalone binary under `.../target|*-target/debug|release`) → platform
default root. An installed uninstaller therefore works from its own location
(`UninstallString` needs no arguments).

## JSON result shapes

`scarpa-install --json` (stdout, one line):

```json
{"schema":"scarpa.install.result/1","ok":true,"action":"install","status":"installed",
 "root":"…","payload_dir":"…","version":"0.1.0","target":"windows-x64",
 "files":17,"bytes":45282016,"elapsed_ms":272,"shell_integration":false,
 "shell_integration_skipped":true,"integration_actions":[],"launched":false,
 "created_at":"2027-01-01T14:43:46Z",
 "timings":{"read_verify_ms":29,"decompress_ms":104,"extract_ms":126,"swap_ms":12,
            "shell_ms":0,"total_ms":272}}
```

`files` is the payload file count, `bytes` the sum of payload file bytes, `elapsed_ms`
is the whole install operation including reading/verifying/decompressing the setup
(`total_ms` in `timings` equals it; `read_verify_ms`/`decompress_ms` come from the
setup reader, `extract_ms`/`swap_ms`/`shell_ms` are phase marks). `shell_integration`
is true only when integration was requested and actually wrote/linked something
(macOS without `--bin-link` has no integration entries to write, so it is false there;
the app bundle's `Info.plist` carries the document type); `shell_integration_skipped`
records `--no-shell-integration`. `integration_actions` lists what was written.

`scarpa-uninstall --json`: `schema: "scarpa.install.uninstall.result/1"`, `ok`,
`action: "uninstall"`, `status: "uninstalled"`, `root`, `payload_dir`, `version`
(or null), `target`, `payload_removed`, `manifest_removed`, `uninstaller_removed`,
`shell_integration_skipped`, `integration_actions`, `elapsed_ms`.

## Validation (measured 2027-01-01)

Toolchain: Rust/cargo 1.101.0, `scripts/env.ps1` (cargo target dir on C:). All
commands run from `loop/install`:

- `cargo test --offline` → **69 passed, 0 failed** (59 unit tests in the library +
  10 integration tests in `tests/integration_tests.rs`), 0 warnings. Includes:
  footer encode/decode/bounds/tamper tests; safe path/traversal/limit/duplicate/archive
  roundtrip tests; compression roundtrip/limit tests; append helper roundtrip with
  none/deflate/zstd + tamper checksum/archive-SHA/truncation/bare-stub refusals;
  macOS bundle assembly + Info.plist template equality with packaging; extract layout
  validation + parallel extraction equality; timing helper tests; Windows pure
  registry/shortcut plan + path/command matching helpers; Linux desktop/MIME/Exec
  quoting + link decision helpers; macOS plist parser; JSON manifest roundtrip;
  process path/message/wait helpers; real Windows COM shortcut create/read roundtrip;
  and end-to-end CLI tests: `--version`/`--help`/usage exit 2/typed exit 1, install
  `--dir <temp> --no-shell-integration --yes --json` layout + JSON + manifest +
  installed stub-prefix uninstaller + no leftovers, same/newer refusal + upgrade +
  `--force` downgrade, corrupted/foreign-target/truncated setup refused without
  touching the existing install, progress/quiet modes, `--launch`, uninstall removing
  payload/manifest/uninstaller and preserving user data + `bin.previous`/`bin.next`,
  installed uninstaller root inference/idempotence, process-guard refusal with a
  running payload process then success after it exits, `--uninstall` alias, and real
  Windows shell integration in an isolated APPDATA + `SCARPA_INSTALL_TEST_REGISTRY_ROOT`
  prefix (COM shortcut created, all HKCU values verified via `reg query`, uninstall
  removes shortcut + keys + payload, `.scarra` not registered).
- `cargo test --offline --release` → **69 passed, 0 failed** (59 unit + 10
  integration; library 0.34 s, integration 3.18 s), including the release-only
  decompression floor test: zstd 24 MiB in 16.70 ms = **1437.4 MB/s** (floor 150).
- `cargo build --release --offline` → exit 0, finished in 26.4 s cold / 12.4–15.5 s
  incremental; `scarpa-install.exe` 748,544 B, `scarpa-uninstall.exe` 747,008 B;
  `--version` prints `scarpa-install 0.1.0 (x86_64-pc-windows-msvc)`.
- Real-payload release measurement (`examples/measure.rs`, payload
  `dist/payload/windows-x64`, output `Scarpa-Setup-0.1.0-windows-x64.exe`
  19,949,024 B; append report `verified: true`, 17 entries, payload sha256
  `5b2fa4be…`, archive sha256 `21745315…`): numbers in
  [Compression choice and measurements](#compression-choice-and-measurements).
  Final release setup smoke install with `--no-shell-integration --yes --json` to a
  fresh temp dir: wall 442.5 ms, internal elapsed 214 ms (`read_verify_ms` 26,
  `decompress_ms` 119, `extract_ms` 39, `swap_ms` 29).
- Install wall time on this host (release setup, fresh temp `--dir` per run,
  external stopwatch around the process, `--json`):
  - `--no-shell-integration --yes --json`, 5 runs: wall **519.5 ms** (first run),
    then **190.2 / 219.7 / 259.9 / 378.1 ms**; internal `elapsed_ms` 272 / 159 / 140 /
    197 / 247 ms; 17 files, 45,282,016 payload bytes; `extract_ms` 126 ms first then
    22–37 ms; `read_verify_ms` 21–31 ms; `decompress_ms` 88–158 ms; `swap_ms`
    8–21 ms. All well under the 2 s cold / 1 s warm target.
  - With full shell integration (COM shortcut + 14 HKCU writes, isolated
    `APPDATA` temp dir and `SCARPA_INSTALL_TEST_REGISTRY_ROOT` prefix; fresh root
    each run), 3 runs: wall **1067.7 / 780.5 / 769.9 ms**; internal `elapsed_ms`
    871 / 720 / 735 ms; `shell_ms` 704 / 531 / 532 ms (first COM ShellLink creation
    is the dominant cost); shortcut file present after each run. Under the 2 s
    target including shortcut/association creation. Uninstall with integration
    removal: internal 351 / 201 / 162 ms.
  - Cache honesty: the OS file cache held the 19.9 MB setup (it had just been built,
    verified by the append helper and measured), so these are warm-file-cache numbers,
    not drop-cache cold numbers. They are reported as measured; no claim is made about
    an uncached SSD read beyond the measured 150 MB/s+ decompression headroom.

## Contract discrepancies / choices reported

1. **`.scarra` vs `.scarpa`**: `docs/paper-loop/installer.md` lines 67–69 say
   `.scarra` association (`HKCU\Software\Classes\.scarra`), but the actual plan format
   everywhere else is `.scarpa` (`install-update.md` "`.scarpa` plans", macOS
   `Info.plist` `CFBundleTypeExtensions = scarpa`, `packaging/linux/scarpa.xml` glob
   `*.scarpa`, existing NSIS installer `Software\Classes\.scarpa`). This installer
   registers the real extension `.scarpa` (and its tests assert `.scarra` is not
   registered). If `.scarra` was intentional, the product format/doc/plist/packaging
   would all need changing first.
2. **MIME type `application/x-scarpa-plan` vs `application/x-scarpa`**:
   `installer.md` line 73 names `application/x-scarpa-plan`, while the existing
   `packaging/linux/scarpa.xml`, `scarpa.desktop` and `.deb` checks all use
   `application/x-scarpa`. This installer writes `application/x-scarpa` so the Rust
   installer and the packaged `.deb` register the same type. If `x-scarpa-plan` is the
   desired new canonical type, change `MIME_TYPE`/`linux_mime_xml()`/
   `linux_desktop_entry()` and the packaging files together.
3. **`--bin-link`** is not in the top synopsis in `installer.md` but is required by
   the Linux/macOS bullets; it is implemented as a flag on `scarpa-install` (ignored
   with `--no-shell-integration`).
4. **`--json` failures**: like `scarpa-update`, runtime errors with `--json` keep
   stdout empty and print the typed stderr line; only successful install/uninstall
   print the JSON result object.
5. **Uninstaller self-removal on Windows**: Windows cannot delete a running
   executable, so after `scarpa-uninstall.exe` (installed copy) runs, the small
   uninstaller binary remains beside the removed payload (`uninstaller_removed:
   false`); running it again is an honest no-op success (`payload_removed: false`).
   The root directory is removed on FlatBin only when it is empty (updater siblings
   keep it), and never removed on macOS (`~/Applications`/`/Applications`). No
   schedule-delete-on-reboot is implemented (deferred).
6. **Interactive confirmation**: without `--yes`, an interactive terminal prompts
   `Install Scarpa to <root>? [Y/n]` / `Uninstall Scarpa from <root>? [Y/n]`;
   non-TTY/CI/`--json`/`--quiet` proceed non-interactively (so double-click/Apps &
   Features launched uninstall has no stdin prompt).
7. **Windows test/dev env override**: `SCARPA_INSTALL_TEST_REGISTRY_ROOT` (restricted
   to `Software\ScarpaInstallTest[\<safe>]`) exists only to test real registry + COM
   integration without touching a user's real `Software\Scarpa`; unset in normal use.

## Deferred / not verified

- **Linux and macOS runtime were not executed on this Windows host**: the
  `cfg(target_os="linux")` and `cfg(target_os="macos")` code paths and the portable
  integration tests were written to run on the CI matrix, and their pure helpers
  (desktop/MIME/Exec quoting, plist parser, link decisions, layout mapping) are unit
  tested here, but no Linux/macOS host ran the binary, the `/proc` and libproc
  process enumerators, the freedesktop database refresh, real `.desktop`/MIME
  registration, or `/usr/local/bin` symlink creation.
- **Real Windows profile shell integration** was exercised with a real COM shortcut
  in a temp `APPDATA` and real HKCU writes under the isolated
  `Software\ScarpaInstallTest\…` prefix, not against the actual Start Menu /
  Apps & Features UI or a real `%LOCALAPPDATA%\Programs\Scarpa` default-root install.
- **Unsigned**: no Authenticode or Developer ID signing/notarization; appending a
  payload changes the file after any future signing step, so signing must be applied
  to the finished `Scarpa-Setup-*` file (and macOS notarization of the appended
  Mach-O) when certificates/policy exist — deferred per contract.
- **GUI wizard / MSI / MSIX / macOS `.pkg` / notarized DMG**, delta/optimized
  downloads, per-machine installs, source builds, auto-adding to PATH, branded icon
  resource for shortcuts (uses the UI exe icon location), schedule-delete of the
  Windows uninstaller, and full release-payload timing on Linux/macOS are deferred.
- **xtask / packaging / CI wiring** (`cargo xtask setup`, release assets, DMG helper)
  is intentionally not edited in this workstream; the exact append API and expected
  integration are documented above.
- **Compression choice on CI runners**: measured numbers are from this Windows SSD
  host only; the release-only assert enforces the 150 MB/s floor for the default zstd
  backend wherever `cargo test --release` runs.
