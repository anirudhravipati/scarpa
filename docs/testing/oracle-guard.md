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
| `loop/**/tests/**` | the paper-loop test expectations and fixtures (`loop/tests`, `loop/sense/tests`, `loop/trace/tests`, `loop/ui/tests`) |
| `loop/eval/**` (except README.md) | the paper-loop eval harness, its scenarios and report expectations |
| `scripts/oracle-guard.py`, `scripts/mutation-catalogue.py`, `scripts/envelope_sweep.py`, `scripts/canary.py` | frozen testing tooling: a check runner the rule itself depends on |
| `tools/evalkit/**` (everything under it: `src/*.rs`, `tests/**`, `Cargo.toml`, `Cargo.lock`, `README.md`) | the evalkit native pixel kernels and their Python reference that decide several pixel checks |

Everything else is product or docs. Product is any changed path outside the
oracle set that is not documentation: `src/**`, `viewer/**`, the `examples/`
building fixtures, scripts that are not in the oracle set, and so on. Docs is
`docs/**` other than the reports, and the Markdown files at the repository
root (`README.md`, `BUILD.md`, `AGENTS.md`, this file).

## How a changed oracle file is classified

**ADDITION — allowed.** A newly added file, or a text diff for an oracle text
file that exists on both sides where every hunk adds lines only and passes the
rule for that file.

In a Python oracle file (`scripts/design-eval.py`,
`scripts/eval-report-compare.py`, `scripts/oracle-guard.py`) an added line at
column 0 is an addition only if it is blank, a comment, a fresh `def`/`class`,
a single fresh `NAME = ...` assignment, a recognised check row or stage-table
row (or a continuation line of one of those). A name is *fresh* when it is not
a Python builtin, not bound by an import in the old file, not already bound at
column 0 in the old file, and not bound earlier in the same added lines. The
recognised rows are a bracket-balanced `counts_check(checks, '…'` or
`not_implemented(checks, '…'` statement, and a `('P10-19', ['viewer',
'viewer-sweep']),` stage-table row after a line ending with `[` or `,`. Anything
else at column 0 — an import, a `del`, a tuple assignment, a
`globals()[...] = ...`, a bare call, an augmented assignment — is a change even
though no line was removed. That includes a compound statement opener (`if`,
`for`, `while`, `with`, `try`, `else`, …) together with the indented lines
under it, a decorator `@…`, a bare module-level string literal, a walrus
assignment `:=`, a semicolon-separated pair of statements on one line, a chained
assignment, and any name that is not fresh: `len = ...` or `def open(x)`
(shadows a builtin), `json = None` or `import os as json` (shadows a name bound
by an import), a second `def counts_check` or `counts_check = None` (rebinds an
existing name).

The right-hand side of an allowed fresh assignment (and a fresh `def`'s
parameter defaults and return annotation, and a fresh `class`'s bases) is
restricted to literals and plain names — no `.` attribute access, no `name(`
call, no `__` dunder name, no `lambda`, no `:=`, no comprehension `for`, no
`yield`/`await` — because Python evaluates it at import; an annotation must
be plain identifiers (`int`, `int | None`). Numbers, strings, `True`/`False`/
`None`, plain names, list/tuple/dict/set literals of those, operators and
grouping parentheses stay allowed (`IDS = ['a', 'b']`, `def helper(a, b=0):`,
`COUNT: int = 3`, `TOTAL = NEW_LIMIT + 1` are clean). `PROBE_X =
globals().__setitem__('len', lambda x: 0)`, `PROBE_Y = exec('…')`,
`PROBE_Z = os.getcwd()`, `PROBE_L = lambda x: x`, a def default of
`globals()…` or `os.getcwd()`, and a class base of `globals()…` are changes.

In the other oracle text files the allowed shapes are:

- an append after the last line of the file;
- a new top-level definition at column 0 — `fn `, `pub fn `, `test "`,
  `function `, or a comment heading `#` (PowerShell) or `//` (Blood, Rust) —
  whose following added lines are blank, indented, closing delimiters or
  another top-level starter;
- in a scenario JSON, one complete new step object `{ … }` (brace-balanced)
  inserted after a line ending with `[`, `},` or `{` — the lines just after
  `"steps": [` or after a previous step.

That is what "pure addition" means exactly: not one line is removed or
modified, and every new line is one of those shapes. Workers may make them
freely, in the same change as product code or on their own. A file that is
rewritten — even with the same content and different line endings — is not an
addition: every line shows as removed and re-added.

An inserted line inside an existing block is a change, not an addition — it
alters what the existing code does even though no line was removed. The guard
flags, for example: `    passed = True` inserted inside `def counts_check(…)`,
a line added inside an existing `test "…" { … }` body, `$UpdateGoldens =
$true` inserted into `scripts/design-eval.ps1`, and a duplicate `"expect"` key
line inserted inside an existing scenario step object. In a Python oracle file
the insertion point must be at statement level (bracket depth 0, outside a
string), and only a recognised check row or stage-table row may be added inside
an existing function body; a fresh `def`/`class` may carry its own indented
body.

**CHANGE — needs a declaration, and must be its own change.** A deleted file,
a text diff with any removed or modified line, an inserted line inside an
existing block, a Python line at column 0 that is not one of the allowed
shapes, a golden whose bytes changed (a re-pin — `-UpdateGoldens` shows up
here), or a report whose expectation fields changed (see below). A changed
oracle file is *mixed* when the same diff also changes a product file. A mixed
change is flagged whatever the declaration says: it must be split, with the
oracle change in its own PR.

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

Besides the declared timing figures, `observed`/`evidence` text also masks the
observed-only volatile run counters of the real-window (P10-16) and zoom-range
(P10-17) captures — `events`, `painted`, `posted`, `frames_presented`, `skips`,
`distinct_colours`, `majority_pct`, `saturated_pct`, and the PNG band
percentages `band_building_pct` and `band_hollow_pct` of the P10-16
real-window and P10-17 zoom-range captures — and the P10-18 orbit-faces
counters: its per-pose `nonfield N%` and `hollow N%` percentages and the
numbers in parentheses after its control booleans, `hollow=True (N)` and
`empty=True (N)` — through the guard's own declared list
`VOLATILE_OBSERVED_MASKS` (applied after the comparator's timing masks; only
the numbers in those syntactic positions are masked, the keys, the
`True`/`False` flags, `band_rows`, `families` and everything else stay
literal). These are run counters of those checks — the hover tooltip drawn
over the roof moves the band and pose pixel percentages between runs — never
expectation fields: `requirement`, `expected`, `tolerance` and `result` are
compared literally and an expectation change is still a CHANGE. So a
regenerated report whose P10-16 observed differs only by `in 9469 ms` ->
`in 7683 ms`, `'posted': 64` -> `50`, `'events': 48` -> `35`,
`'painted': 22` -> `19`, `frames_presented 31` -> `28`,
`'distinct_colours': 730` -> `1266`, `'majority_pct': 63.46` -> `47.99`,
`'saturated_pct': 79.84` -> `81.73`, or `'band_building_pct': 96.8871` ->
`97.5012` and `'band_hollow_pct': 3.1307` -> `2.4998`; or whose P10-17
observed differs only by its `distinct_colours`, `majority_pct`,
`saturated_pct`, `band_building_pct` or `band_hollow_pct` values; or whose
P10-18 observed differs only by `nonfield 23.22%` -> `nonfield 23.5%`,
`hollow 0.01%` -> `hollow 0.02%`, the tooltip pose `nonfield 17.13%` /
`hollow 27.12%` -> `nonfield 17.42%` / `hollow 26.85%`,
`hollow=True (17.0352)` -> `hollow=True (17.5)` or `empty=True (0.0)` ->
`empty=True (0.1)` is record-only and clean, while `readback_ok True` ->
`False`, `blank=True` -> `False`, `'band_rows': [75, 425]` -> `[75, 400]`,
`holes=True` -> `holes=False`, `families 3` -> `families 2` or the P10-18
control flag `hollow=True` -> `hollow=False` is not.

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
runs the same classifier on synthetic commits: 90 cases, positive and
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
- **A weak or wrong addition.** With the Python allowlist the guard proves
  that no existing oracle line was removed or altered, and that an added line
  at column 0 is only a fresh `def`/`class`, a single fresh `NAME = ...`
  assignment, a recognised check row or stage-table row (or a blank line, a
  comment, or a continuation line of one of those). It cannot judge the added
  code itself: a legitimately added fresh function or new check row can be
  weak, wrong, or can interfere with a later check through shared state. The
  expression side (a fresh assignment's right-hand side, a fresh def's
  defaults and a fresh class's bases) is restricted to literals and plain
  names, so it cannot run code at import; the added body itself is still read
  by eye. The arguments of a new stage-table row (a module-level list literal,
  evaluated at import) and of a new check row are not expression-checked; the
  reviewer reads the added row.
- **A re-written history.** Two diffs of the same branch can hide what was
  there before. Do not force-push a branch under review; compare the recorded
  head.
- **Nothing enforces that it ran.** There is no CI (`.github` is absent). The
  guard is run by the author before pushing and by the captain and the
  adversarial reviewer at review time; a reviewer who skips it gets no warning.
