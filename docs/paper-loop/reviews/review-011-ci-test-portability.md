# Review 011 — CI test portability fixes

Scope: commits `246637e`, `2438f78`, `1de63fe`, plus the working-tree change in
`loop/agent/tests/proposals_tests.rs`. Read-only audit; no product/test files edited.

**Verdict: PASS.** The fixes replace Windows-only fixtures with platform-native fixtures,
keep the Windows paths intact, and do not remove or skip assertions. No product logic changed.

- **(a) Assertions/fixtures.** `246637e` preserves the Windows `.cmd` bodies verbatim inside
  `#[cfg(windows)]` helpers (`loop/ui/src/prefs.rs:1965-2009`,
  `loop/ui/src/shell.rs:11877-11936`) and adds `#[cfg(not(windows))]` executable `#!/bin/sh`
  equivalents (`prefs.rs:1976-2025`, `shell.rs:11938-11969`); Unix scripts are chmod 0755
  (`prefs.rs:1950-1956`, `shell.rs:11985-11991`) and run directly via `speech_command`
  (`prefs.rs:600-615`). `2438f78` only selects host-platform fake binaries
  (`loop/speech/tests/independent_tests.rs:1742-1764`) and changes `sleep` to `exec sleep`
  (`loop/update/tests/independent_tests.rs:671`); no assertion changed, and "missing bin" now
  uses the extensionless missing path (`speech:1818`). No tests disabled, renamed away, or
  ignored; UI still runs 111 tests.

- **(b) Unix mock parity.** `shell.rs` Unix implements `models list` with the same
  removed → installed → active → base precedence (`:11946-11951` vs Windows `:11900-11905`),
  `status`, `info`, `download` (writes id marker, emits `progress.jsonl`, `slow.flag` →
  `exec sleep 3` without installed flag, otherwise sets `installed.flag`), `cancel`/`remove`/
  `set-active` (id markers plus active/removed flags), and unsupported-command stderr + exit 2
  (`:11952-11966`). Windows `ping -n 4` (~3 s) matches `sleep 3`; `ping -n 2` (~1 s) vs
  `sleep 2` in the cancel fixture (`prefs.rs:1991-2025`). Paths are single-quote escaped.
  `prefs.rs` CLI script preserves list/status/download/info dispatch, progress JSON, marker,
  and exit 2 on both branches (`:1965-2025`).

- **(c) Settings-path coverage.** Every original Windows assertion survives explicitly:
  override precedence (`prefs.rs:1705-1711`), Windows `APPDATA` settings and `LOCALAPPDATA`
  models paths (`:1724-1731`), plus `USERPROFILE` fallback (`:1759-1763`). macOS/Linux literal
  expectations and XDG/HOME fallbacks are added (`:1732-1758`), and the wrappers are checked
  against `CURRENT` (`:1765-1769`); the wrapper-blank assertions are delegation checks, while
  `platform.rs:297-348` independently pins literal Windows/macOS/Linux paths. No Windows
  coverage lost.

- **(d) Agent proposals test.** Product `accept` canonicalizes explicit `--plan` and calls
  `normalize_path` (`loop/agent/src/proposals.rs:1111-1118`); `normalize_path` only strips
  Windows `\\?\` (`util.rs:163-172`). The working-tree assertion canonicalizes both
  `out.plan_path` and `outside_plan` with `std::fs::canonicalize`, plus basename and absolute
  checks (`proposals_tests.rs:709-715`), so it is independent of the product helper and not
  tautological. Refusal cases, hashes, and Accepted state remain (`:666-699,716-718`). It no
  longer asserts exact normalized spelling/verbatim-prefix stripping (a small strictness
  reduction; `1de63fe`'s helper-based form was more coupled, not more independent). Add a
  direct `normalize_path` unit test only if strict normalization coverage is desired.

- **(e) Product code.** In `246637e`, the only non-test hunk is a doc comment
  (`prefs.rs:597-601`); all other hunks are inside `mod tests` (`prefs.rs:1486`,
  `shell.rs:9992`). `2438f78` and `1de63fe` touch only test files and carry `Oracle-change:`
  lines; working tree touches only the agent test file (plus unrelated `CHANGELOG.md`).

- **(f) Remaining Windows-only items.** Pre-existing read-only rename-failure tests are
  correctly `#[cfg(windows)]` (`shell.rs:10581-10597,10752-10777`); literal `C:/...`,
  `"Windows SAPI"` data (`shell.rs:11992`) feed platform-independent parsers. A stale
  `%APPDATA%` doc comment at `shell.rs:12152` is cosmetic.

**Tests run here (Windows x64):** `scarpa-ui` full suite **111 passed**; agent proposals
targeted test **passed**; speech transcribe targeted test **passed**. macOS/Linux runtime was
not executable on this host; Unix scripts were reviewed statically and CI must confirm them.
Fixes are platform-native fixture changes, not coverage weakening.
