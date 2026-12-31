# The oracle guard

## The rule

> The oracle is frozen against the agent that writes the code. A worker (or
> captain) that changes product code may not change, delete, loosen or re-pin
> a check, golden, budget, tolerance or expectation in the same change.
> Workers may ADD checks and scenarios. Any change to an existing oracle is
> its own reviewed change, by someone other than the author, and shows itself
> failing first. Loosening a threshold to get past a failure is forbidden,
> always.

— the principal's standing order of 2026-12-30 (from brief `b0028fd7`, section 3, recommendation 1).

`scripts/oracle-guard.py` is the mechanical check for that rule. It reads a
git diff and says whether the diff touched the oracle.

## What counts as the oracle

| Path | Why it is frozen |
| --- | --- |
| `scripts/design-eval.py` | the design-eval harness: its check logic, thresholds, tolerances and budgets |
| `scripts/design-eval.ps1` | the harness driver: build, capture and the `-UpdateGoldens` re-pin options |
| `scripts/eval-report-compare.py` | the report comparator and its list of masked timing fields |
| `docs/design-eval/goldens/**` | the golden PNGs, manifests, layouts and legend crops, plus the goldens README that states the pixel comparison budget |
| `docs/design-eval/**/report.json`, `report.md` (any committed report under `docs/design-eval/` that carries check rows) | the design-eval reports — a record, compared structurally (see below) |
| `examples/design-eval/viewer/scripts/*.scenario.json` | the viewer scenarios: their steps and `expect` blocks |
| `examples/design-eval/viewer/*.json` | the viewer state fixtures S1..S14, E1, E2, B1, B2, L1 and `manifest.json` |
| `tests/**/*.blood`, `tests/**/fixtures/**` | the native test expectations and their fixtures |
| `scripts/oracle-guard.py`, `scripts/mutation-catalogue.py`, `scripts/envelope_sweep.py`, `scripts/canary.py` | frozen testing tooling: a check runner the rule itself depends on |
| `tools/evalkit/**` (everything under it: `src/*.rs`, `tests/**`, `Cargo.toml`, `Cargo.lock`, `README.md`) | the evalkit native pixel kernels and their Python reference that decide several pixel checks |

Everything else is product or docs. Product is any changed path outside the
oracle set that is not documentation: `src/**`, `viewer/**`, the `examples/`
building fixtures, scripts that are not in the oracle set, and so on. Docs is
`docs/**` other than the reports, and the Markdown files at the repository
root (`README.md`, `BUILD.md`, `AGENTS.md`, this file).

## How a changed oracle file is classified

**ADDITION — allowed.** A newly added file, or a text diff for an oracle text
file that exists on both sides where every hunk adds lines only and is one of:

- an append after the last line of the file;
- a new top-level definition at column 0 — `def `, `class `, `fn `, `pub fn `,
  `test "`, `function `, or a comment heading `#` (Python, PowerShell) or `//`
  (Blood, Rust) — whose following added lines are blank, indented, closing
  delimiters or another top-level starter; in a Python file the insertion
  point is at bracket depth 0 and outside a string;
- a new check row in `scripts/design-eval.py`: the first non-blank added line
  stripped starts with `counts_check(checks, '` or `not_implemented(checks, '`,
  the added lines are bracket-balanced, the last one ends with `)` or `),`,
  and the insertion point is at Python statement level (bracket depth 0,
  outside a string);
- a new stage-table row in `scripts/design-eval.py` — `('P10-19', ['viewer',
  'viewer-sweep']),` — bracket-balanced, ending with `),`, inserted after a
  line ending with `[` or `,`;
- in a scenario JSON, one complete new step object `{ … }` (brace-balanced)
  inserted after a line ending with `[`, `},` or `{` — the lines just after
  `"steps": [` or after a previous step.

That is what "pure addition" means exactly: not one line is removed or
modified, and every new line is a new top-level thing or appended at the end.
Workers may make these freely, in the same change as product code or on their
own. A file that is rewritten — even with the same content and different line
endings — is not an addition: every line shows as removed and re-added.

An inserted line inside an existing block is a change, not an addition — it
alters what the existing code does even though no line was removed. The guard
flags, for example: `    passed = True` inserted inside `def counts_check(…)`,
a line added inside an existing `test "…" { … }` body, `$UpdateGoldens =
$true` inserted into `scripts/design-eval.ps1`, a duplicate `"expect"` key
line inserted inside an existing scenario step object, and any line inserted
into `scripts/oracle-guard.py`, `scripts/eval-report-compare.py` or
`tools/evalkit/**` other than an append at the end or a new top-level
definition.

In a Python oracle file (`scripts/design-eval.py`,
`scripts/eval-report-compare.py`, `scripts/oracle-guard.py`) a new top-level
definition or assignment that rebinds a name already bound at module level —
a second `def counts_check`, an appended `counts_check = None`, `class` or
`NAME +=` — is a change too, because the later definition replaces the earlier
one at import even though no line was removed. A new top-level name that the
old file does not bind (`def new_helper`, `NEW_LIMIT = 5`) is still an
addition. In a Python oracle file an added top-level binding that shadows a
Python builtin or a name bound by an import (`len = ...`, `open = ...`,
`json = None`) is a change, because the rest of the file would call the new
value.

**CHANGE — needs a declaration, and must be its own change.** A deleted file,
a text diff with any removed or modified line, an inserted line inside an
existing block, a Python top-level rebinding of an existing module name, a
Python top-level binding that shadows a builtin or an imported name, a
golden whose bytes changed (a re-pin — `-UpdateGoldens` shows up here), or a
report whose expectation fields changed (see below). A changed oracle file is
*mixed* when the same diff also changes a product file. A mixed change is
flagged whatever the declaration says: it must be split, with the oracle change
in its own PR.

## Declaration forms

A declaration is either of these two things. Nothing else counts.

1. A commit in `base..head` whose message has a line starting with
   `Oracle-change:` (leading spaces are ignored), naming the check id or
   requirement and the reason:

   ```
   Move the P10-03 p95 budget for the larger fixture

   Oracle-change: P10-03 p95 budget 16.7 ms -> 25 ms; the gate now measures
   office-archetype-families and the old budget fails the control on purpose
   ```

2. A section headed `## Oracle change` in the PR body given to `--pr-body`,
   with at least one line of text under it before the next heading:

   ```
   ## Oracle change

   P10-03: the p95 budget moves from 16.7 ms to 25 ms because the gate now
   measures the larger fixture; the previous budget fails first.
   ```

A declaration excuses an oracle-only change (one with no product file in the
diff). It never excuses a mixed change, and it never makes a loosening
acceptable — the reviewer still reads the diff. The guard only reports whether
a declaration was given.

## The report files are records, not oracles

`docs/design-eval/phase10/report.json` and `report.md` (and the phase 9, 9b
and harness-speed reports) are rewritten by every gate run: new commit header,
new timings, new capture milliseconds, new evidence counts. Flagging the whole
file would false-positive on every PR. So the guard compares a report
structurally, base against head, and treats only these as a CHANGE:

- a check id removed;
- a changed `requirement`, `expected` or `tolerance` value on an existing check id;
- a `result` change on an existing check id;
- a change in `observed` or `evidence` on an existing check id that is not a
  timing figure (timing figures are masked the same way
  `scripts/eval-report-compare.py` masks them);
- a check count in the summary, or in the report.md overall line, that does
  not agree with the check rows (a count that moves with an added or removed
  row is fine);
- a changed row in the report.md Checks table for an existing id;
- a changed overall verdict in the report.md overall line.

A check id added is an addition. The header, timing fields, capture
milliseconds and the other record fields are ignored. A report whose record
fields changed and whose expectation fields did not is reported as an addition,
because it moved no expectation.

## Running it

The captain and the adversarial reviewer run this on every PR, and the author
runs it before pushing. There is no CI in this repository (`.github` is
absent), so this is the only place the check happens.

```powershell
git fetch origin
$sha = '<pr head sha>'
git rev-parse origin/main
git rev-parse $sha
git switch --detach $sha          # or: git checkout $sha
python scripts/oracle-guard.py --base origin/main --head $sha --pr-body pr-body.md
```

Save the PR body to a file (`pr-body.md`) so the `## Oracle change` section can
be read. The defaults are `--base origin/main`, `--head HEAD` and `--repo` the
current directory; `--json` prints a machine-readable verdict
(`scarpa.oracle-guard/1`) instead of the plain lines.

Exit codes: `0` CLEAN, `1` FLAGGED, `2` usage or git error. The last line is
always one summary line, for example:

```
oracle-guard: CLEAN (2 oracle files: 1 additions, 1 changes)
oracle-guard: FLAGGED (1 oracle files: 0 additions, 1 changes) - scripts/design-eval.py: oracle change with no declaration
```

One caveat on the base: the guard diffs `--base..--head` exactly as given
(two-dot). If `origin/main` has moved since the branch was cut, other people's
commits appear in that diff and are counted against the PR. Rebase the branch
first, or pass the merge base:

```powershell
$mb = git merge-base origin/main $sha
python scripts/oracle-guard.py --base $mb --head $sha --pr-body pr-body.md
```

`python scripts/oracle-guard.py --self-test` builds throwaway git
repositories under the system temp directory (never inside this checkout) and
runs the same classifier on synthetic commits: 46 cases, positive and
negative, and it exits 0 only when every case agrees. The captured output of
the last run is in [oracle-guard-selftest.txt](oracle-guard-selftest.txt).

## What this guard cannot see

- **Weakening that lives in product code.** The guard reads the diff, not the
  behaviour. A product change that makes a check pass without touching the
  oracle — an easier geometry, a smaller fixture, a shorter camera move — is
  invisible to it.
- **A check that reads an internal field instead of visible output.** The
  guard cannot judge whether a check is any good; it only sees that the check
  text did or did not move.
- **Edits made outside git.** Uncommitted working-tree edits, generated files
  that were never committed, and anything changed after the commit under review
  are not in the diff. Run it on the exact head that will merge.
- **Edits to the guard itself.** `scripts/oracle-guard.py` and the other frozen
  testing tools (`scripts/mutation-catalogue.py`, `scripts/envelope_sweep.py`,
  `scripts/canary.py`) are oracle files too, so an undeclared modification of
  the guard is flagged like any other oracle change. But a declared change to
  the guard can still weaken it: the reviewer reads that diff by eye, and the
  guard never proves its own strength. A new frozen tool path that does not
  exist yet is an addition when first added.
- **Inline Rust test expectations under `viewer/src/` and `src/`.** Files such
  as `viewer/src/camera.rs` (2 tests) and `viewer/src/instancing.rs` (4 tests)
  carry `#[test]` expectations inside product source. Those files are product
  paths, so an edited `#[test]` assertion in the same diff as product code is
  not flagged: the guard cannot tell a test assertion from product code in a
  Rust source file. The reviewer reads those diffs.
- **A weak or sabotaging addition.** The guard only proves that no existing
  oracle line was removed or altered. A legitimately appended check row, stage
  row, step or new test can still be weak, or can sabotage a later check (for
  example an appended line that mutates shared state before another check
  runs). The reviewer reads the diff.
- **A re-written history.** Two diffs of the same branch can hide what was
  there before. Do not force-push a branch under review; compare the recorded
  head.
- **Nothing enforces that it ran.** There is no CI (`.github` is absent). The
  guard is run by the author before pushing and by the captain and the
  adversarial reviewer at review time; a reviewer who skips it gets no warning.
