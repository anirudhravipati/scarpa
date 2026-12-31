#!/usr/bin/env python3
"""oracle-guard: keep the test oracle frozen against the agent that writes code.

The rule (principal, 2026-12-30):

    The oracle is frozen against the agent that writes the code.  A worker
    (or captain) that changes product code may not change, delete, loosen or
    re-pin a check, golden, budget, tolerance or expectation in the same
    change.  Workers may ADD checks and scenarios.  Any change to an existing
    oracle is its own reviewed change, by someone other than the author, and
    shows itself failing first.  Loosening a threshold to get past a failure
    is forbidden, always.

Usage:

    python scripts/oracle-guard.py [--base <ref>] [--head <ref>]
                                   [--pr-body <file>] [--repo <dir>]
                                   [--self-test] [--json]

Defaults: base origin/main, head HEAD, repo the current directory.

Exit codes: 0 CLEAN, 1 FLAGGED, 2 usage or git error.

Oracle files (one line each: why it is frozen):

    scripts/design-eval.py
        the design-eval harness: its check logic, thresholds, tolerances
        and budgets.
    scripts/design-eval.ps1
        the harness driver: build, capture and the -UpdateGoldens re-pin
        options.
    scripts/eval-report-compare.py
        the report comparator and its list of masked timing fields.
    docs/design-eval/goldens/**
        the golden PNGs, manifests, layouts and legend crops, plus the
        goldens README that states the pixel comparison budget.
    docs/design-eval/**/report.json and report.md (any committed report
    under docs/design-eval/ that carries check rows)
        the design-eval reports.  A report is a RECORD, not an oracle:
        every gate run rewrites it (commit header, timings, capture ms,
        evidence counts), so it is compared structurally, base against
        head, and only its expectation fields count as a change (see
        "Reports" below).
    examples/design-eval/viewer/scripts/*.scenario.json
        the viewer scenarios: their steps and expect blocks.
    examples/design-eval/viewer/*.json
        the viewer state fixtures (S1..S14, E1, E2, B1, B2, L1 and
        manifest.json).
    tests/**/*.blood and tests/**/fixtures/**
        the native test expectations and their fixtures.
    Frozen testing tooling: scripts/oracle-guard.py,
    scripts/mutation-catalogue.py, scripts/envelope_sweep.py, scripts/canary.py
        frozen testing tooling: a check runner the rule itself depends on.
        The last three do not exist yet: adding one is an addition like any
        new oracle file; once it exists, any change to it is a CHANGE.
    tools/evalkit/** (everything under it: src/*.rs, tests/**, Cargo.toml,
    Cargo.lock, README.md)
        the evalkit native pixel kernels and their Python reference that
        decide several pixel checks.

Everything else is product or docs.  Product: any changed path outside the
oracle set that is not documentation (src/**, viewer/**, examples/ product
fixtures, scripts that are not in the oracle set, ...).  Docs: docs/** other
than the reports, and the Markdown files at the repository root (README.md,
BUILD.md, AGENTS.md).

How a changed oracle file is classified:

    ADDITION  a newly added file, or a text diff whose hunks contain added
              lines only (no line removed, no line modified) where every
              hunk passes the oracle file's rule.  In a Python oracle file
              (scripts/design-eval.py, scripts/eval-report-compare.py,
              scripts/oracle-guard.py) an added line at column 0 is allowed
              only when it is blank, a comment, a fresh `def`/`class`, a
              single fresh `NAME = ...` assignment, or a recognised check
              row or stage-table row (or a continuation line of one of
              those).  A name is fresh when it is not a Python builtin, not
              bound by an import in the old file, not bound at column 0 in
              the old file, and not bound earlier in the same added lines.
              The expression side is restricted too: the right-hand side of
              an allowed fresh assignment, a fresh def's parameter defaults
              and return annotation, and a fresh class's bases must be
              literals and plain names (no `.` attribute access, no `name(`
              call, no `__` dunder name, no `lambda`, no `:=`, no
              comprehension `for`, no `yield`/`await`) -- Python evaluates
              them at import -- and an annotation must be plain identifiers
              (`int`, `int | None`).
              Anything else at column 0 -- an import, a del, a tuple
              assignment, a globals()[...] = ..., a bare call, an augmented
              assignment, a compound statement opener (if/for/while/with/
              try/...), a decorator, a bare string literal, a walrus, a
              semicolon-separated pair of statements -- is a change even
              though no line was removed.  In the other oracle text files
              the allowed shapes are an append after the last line, a new
              top-level definition at column 0 (fn/pub fn/test "/function/
              comment heading) and a new complete step object in a
              scenario JSON.  An inserted line inside an existing block is
              a change, not an addition: it alters what the existing code
              does even though no line was removed (only a check row or
              stage-table row may be inserted at statement level inside an
              existing function body).
              A report whose record fields changed but whose expectation
              fields did not is also allowed and listed as an addition:
              no expectation was moved.
    CHANGE    a deleted file, a diff with a removed or modified line, an
              inserted line inside an existing block, a Python line at
              column 0 that is not one of the allowed shapes, a changed
              golden (a re-pin), or a report whose expectation fields
              changed.  Needs a declaration, and it may not share a diff
              with product files.

A declaration is either a commit in base..head whose message has a line
starting with "Oracle-change: " (naming the check id or requirement and a
reason), or a section headed "## Oracle change" in the file passed to
--pr-body.  A declaration excuses an oracle-only CHANGE.  It never excuses a
MIXED change (an oracle change in the same diff as a product file): a mixed
change must be split into its own change.

Reports: a changed report is compared structurally.  A CHANGE is flagged
for a check id removed, a changed requirement / expected / tolerance string
on an existing check id, a result change on an existing check id, a non-
timing change in observed or evidence on an existing check id, a check count
in the summary or in the report.md overall line that does not agree with the
check rows, a changed row in the report.md Checks table for an existing
check id, or a changed overall verdict.  A check added is an addition.  The
header, timing fields, capture ms and the other record fields are ignored.
Timing figures inside observed and evidence are masked with the same key
list and string masks as scripts/eval-report-compare.py (read from the
repository under test when it exposes them, otherwise the copies declared
below; the source is compiled and run in a private namespace so no
__pycache__ is written into the repository being scanned).

--self-test builds throwaway git repositories under tempfile.mkdtemp()
(outside this checkout) and runs this same classifier on synthetic commits,
printing PASS or FAIL per case and exiting 0 only when every case agrees.
"""
import argparse
import builtins
import json
import keyword
import os
import re
import shutil
import subprocess
import sys
import tempfile

SCHEMA = 'scarpa.oracle-guard/1'
EXIT_CLEAN = 0
EXIT_FLAGGED = 1
EXIT_ERROR = 2
LINE_WIDTH = 160

DEFAULT_BASE = 'origin/main'
DEFAULT_HEAD = 'HEAD'

# ------------------------------------------------------------ oracle set ---

ORACLE_FILES = {
    'scripts/design-eval.py':
        'the design-eval harness: its check logic, thresholds, tolerances and budgets',
    'scripts/design-eval.ps1':
        'the harness driver: build, capture and the -UpdateGoldens re-pin options',
    'scripts/eval-report-compare.py':
        'the report comparator and its list of masked timing fields',
}
FROZEN_TOOLING_REASON = 'frozen testing tooling: a check runner the rule itself depends on'
FROZEN_TOOLING = (
    'scripts/oracle-guard.py',
    'scripts/mutation-catalogue.py',
    'scripts/envelope_sweep.py',
    'scripts/canary.py',
)
FROZEN_TOOLING_DIRS = {
    'tools/evalkit/': ('the evalkit native pixel kernels and their Python reference '
                       'that decide several pixel checks'),
}
GOLDEN_ROOT = 'docs/design-eval/goldens/'
REPORT_ROOT = 'docs/design-eval/'
SCENARIO_RE = re.compile(r'^examples/design-eval/viewer/scripts/[^/]+\.scenario\.json$')
STATE_FIXTURE_RE = re.compile(r'^examples/design-eval/viewer/[^/]+\.json$')


def static_oracle_reason(path):
    """One-line reason why this path is in the oracle set (None if it is not)."""
    if path in ORACLE_FILES:
        return ORACLE_FILES[path]
    if path in FROZEN_TOOLING:
        return FROZEN_TOOLING_REASON
    for root, reason in FROZEN_TOOLING_DIRS.items():
        if path.startswith(root):
            return reason
    if path.startswith(GOLDEN_ROOT):
        return ('a golden PNG, manifest, layout or legend crop under docs/design-eval/goldens/ '
                '(and the goldens README that states the comparison budget)')
    if SCENARIO_RE.match(path):
        return 'a viewer scenario: its steps and expect blocks'
    if STATE_FIXTURE_RE.match(path):
        return 'a viewer state fixture (S1..S14, E1, E2, B1, B2, L1 or manifest.json)'
    if path.startswith('tests/') and (path.endswith('.blood') or '/fixtures/' in '/' + path):
        return 'a native test expectation or one of its fixtures'
    if path.startswith('loop/') and '/tests/' in '/' + path:
        return 'a loop test expectation or one of its fixtures'
    if path.startswith('loop/eval/') and not path.endswith('/README.md'):
        return 'the loop eval harness, its scenarios and its report expectations'
    return None


def is_product_path(path):
    """A changed path outside the oracle set counts as product unless it is docs."""
    if '/' not in path and path.lower().endswith('.md'):
        return False  # README.md, BUILD.md, AGENTS.md at the repository root
    if path.startswith('docs/'):
        return False
    return True


# ---------------------------------------------------------------- git io ---

class GuardError(Exception):
    """A usage or git error: the guard exits 2."""


def _git_env():
    env = os.environ.copy()
    for key in ('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_COMMON_DIR', 'GIT_OBJECT_DIRECTORY'):
        env.pop(key, None)
    return env


def git(repo, args):
    """Run git in repo; returns (returncode, stdout_bytes, stderr_bytes)."""
    cmd = ['git', '-C', repo, '-c', 'core.quotepath=false', '-c', 'core.autocrlf=false'] + list(args)
    try:
        proc = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=_git_env())
    except FileNotFoundError:
        raise GuardError('git was not found on PATH; install git or run with git available')
    return proc.returncode, proc.stdout, proc.stderr


def decode(data):
    return data.decode('utf-8', errors='replace')


def git_text(repo, args, what):
    rc, out, err = git(repo, args)
    if rc != 0:
        raise GuardError('%s failed: %s' % (what, decode(err).strip() or ('git exit %d' % rc)))
    return decode(out)


def check_repo(repo):
    rc, out, err = git(repo, ['rev-parse', '--git-dir'])
    if rc != 0:
        raise GuardError('%s is not a git repository (%s)' % (repo, decode(err).strip() or 'git exit %d' % rc))


def resolve_commit(repo, ref):
    rc, out, err = git(repo, ['rev-parse', '--verify', '--quiet', ref + '^{commit}'])
    if rc != 0:
        raise GuardError('cannot resolve %s to a commit in %s' % (ref, repo))
    return decode(out).strip()


def changed_paths(repo, base_sha, head_sha):
    """[(status, path)] from `git diff --name-status -z base..head`.

    A rename (R) is expanded into a delete of the old path and an add of the
    new path, exactly as the rule requires: a rename is a delete plus an add.
    """
    text = git_text(repo, ['diff', '--name-status', '-z', base_sha + '..' + head_sha],
                    'git diff --name-status')
    tokens = text.split('\0')
    entries = []
    i = 0
    while i < len(tokens):
        token = tokens[i]
        if not token:
            i += 1
            continue
        status = token[0]
        if status in ('R', 'C'):
            if i + 2 >= len(tokens):
                break
            old, new = tokens[i + 1], tokens[i + 2]
            i += 3
            if status == 'R':
                entries.append(('D', old))
                entries.append(('A', new))
            else:
                entries.append(('A', new))
        else:
            if i + 1 >= len(tokens):
                break
            entries.append((status, tokens[i + 1]))
            i += 2
    return entries


def file_diff_text(repo, base_sha, head_sha, path):
    return git_text(repo, ['diff', '--unified=0', '--no-renames', '--no-color', '--no-ext-diff',
                           base_sha + '..' + head_sha, '--', path],
                    'git diff --unified=0 -- %s' % path)


def git_show_text(repo, sha, path):
    """The text of path at sha, or None when the path does not exist there."""
    rc, out, err = git(repo, ['show', '%s:%s' % (sha, path)])
    if rc != 0:
        return None
    return decode(out)


# ---------------------------------------------------------- diff parsing ---

_HUNK_RE = re.compile(r'^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@')


def parse_hunks(diff_text):
    """[{'header', 'old_start', 'old_count', 'new_start', 'new_count',
    'removed': [...], 'added': [...]}] from a unified=0 diff.

    old_start is the number of old lines before the hunk, so for an insertion
    (old_count 0) it is the index in the old file where the new lines begin.
    """
    hunks = []
    in_hunk = False
    for line in diff_text.splitlines():
        if line.startswith('diff --git '):
            in_hunk = False
        elif line.startswith('@@'):
            match = _HUNK_RE.match(line)
            hunks.append({
                'header': line,
                'old_start': int(match.group(1)) if match else 0,
                'old_count': (int(match.group(2)) if match.group(2) is not None else 1) if match else 0,
                'new_start': int(match.group(3)) if match else 0,
                'new_count': (int(match.group(4)) if match.group(4) is not None else 1) if match else 0,
                'removed': [],
                'added': [],
            })
            in_hunk = True
        elif in_hunk and line.startswith('-'):
            hunks[-1]['removed'].append(line[1:])
        elif in_hunk and line.startswith('+'):
            hunks[-1]['added'].append(line[1:])
    return hunks


def trim(text, width=LINE_WIDTH):
    s = '' if text is None else str(text).strip()
    if len(s) > width:
        s = s[:width - 3] + '...'
    return s


# ------------------------------------------------------- insertion rules ---

# An inserted line inside an existing oracle block changes what that block
# does even though no line was removed (for example `    passed = True`
# inside `def counts_check(...)` turns every counts_check row into PASS).
# For an oracle text file that exists on both sides (not a new file, not a
# report), a lines-added-only diff is ADDITION only when every hunk is one
# of these; anything else is CHANGE:
#
#   (a) an append after the last line of the old file;
#   (b) a new top-level definition at column 0: the first non-blank added
#       line starts with a definition keyword for the file type (or a
#       comment heading `#` / `//`), and every following added line is
#       blank, indented, a closing delimiter, or another top-level starter;
#       in a Python file the insertion point is at bracket depth 0 and
#       outside a string;
#   (c) a new check row in scripts/design-eval.py: the first non-blank added
#       line stripped starts with counts_check(checks, ' or
#       not_implemented(checks, ', the added lines are bracket-balanced and
#       the last one ends with ) or ),, inserted at Python statement level
#       (bracket depth 0 and outside a string);
#   (d) a new stage-table row in scripts/design-eval.py: first stripped
#       added line matches a quoted id at column 0 like ('P10-19', ...,
#       bracket-balanced, the last ends with ), and the preceding line ends
#       with [ or ,;
#   (e) a new `test "..." { ... }` block or `fn ` at column 0 in
#       tests/*.blood is covered by (b);
#   (f) a scenario JSON: one complete new step object (starts with {, ends
#       with } or }, bracket-balanced) inserted after a line ending with
#       [, }, or { -- the lines just after the "steps": [ line or after a
#       previous step; a line inserted inside an existing object is a change
#       (duplicate-key risk).
#
# Leading and trailing blank lines of a hunk are ignored for (b)-(f); a
# blank-only hunk is allowed only as an append at the end of the file (a).

_CLOSERS = ('}', '};', ')', '),', ']', '],')
_STAGE_ROW_RE = re.compile(r"^\('[A-Z0-9-]+'")
_DEF_STARTERS = ('def ', 'class ')
_PS1_STARTERS = ('function ', '#')
_BLOOD_STARTERS = ('fn ', 'pub fn ', 'test "', '//')
_RS_STARTERS = ('fn ', 'pub fn ', '//')


def _starters_for(path):
    if path.endswith('.py'):
        return ('def ', 'class ', '#')
    if path.endswith('.ps1'):
        return _PS1_STARTERS
    if path.endswith('.blood'):
        return _BLOOD_STARTERS
    if path.endswith('.rs'):
        return _RS_STARTERS
    return ('def ', 'class ', 'fn ', 'pub fn ', 'test "', 'function ', '#')


def _core_lines(added):
    """The added lines without leading and trailing blank lines."""
    start = 0
    end = len(added)
    while start < end and not added[start].strip():
        start += 1
    while end > start and not added[end - 1].strip():
        end -= 1
    return added[start:end]


def _scan_code(lines, stop):
    """(bracket_depth, in_triple_string) after lines[:stop] of a Python-like
    file, skipping strings and comments: a small lexer, good enough to tell
    a statement level from the inside of a call or a string."""
    depth = 0
    triple = None
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    for index in range(max(0, min(stop, len(lines)))):
        line = lines[index]
        i = 0
        n = len(line)
        while i < n:
            if triple is not None:
                if line[i] == backslash:
                    i += 2
                    continue
                if line.startswith(triple, i):
                    triple = None
                    i += 3
                    continue
                i += 1
                continue
            ch = line[i]
            if ch == '#':
                break
            if ch in quote_chars:
                if line.startswith(ch * 3, i):
                    triple = ch * 3
                    i += 3
                    continue
                i += 1
                while i < n:
                    if line[i] == backslash:
                        i += 2
                        continue
                    if line[i] == ch:
                        i += 1
                        break
                    i += 1
                continue
            if ch in '([{':
                depth += 1
            elif ch in ')]}':
                if depth > 0:
                    depth -= 1
            i += 1
    return depth, triple is not None


def _balanced(added):
    """True when the brackets of the added lines are balanced: string-aware,
    never negative, ending at zero."""
    text = '\n'.join(added)
    depth = 0
    quote = None
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if quote is not None:
            if ch == backslash:
                i += 2
                continue
            if ch == quote:
                quote = None
            i += 1
            continue
        if ch == '#':
            nl = text.find('\n', i)
            if nl < 0:
                break
            i = nl + 1
            continue
        if ch in quote_chars:
            quote = ch
            i += 1
            continue
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            depth -= 1
            if depth < 0:
                return False
        i += 1
    return depth == 0


# --- Python oracle files: an ALLOWLIST for added lines at column 0 --------
#
# In a Python oracle text file (scripts/design-eval.py,
# scripts/eval-report-compare.py, scripts/oracle-guard.py) an added line at
# column 0 is an addition only if it is blank, a comment, a fresh `def` or
# `class`, a single fresh `NAME = ...` (or `NAME: T = ...` / `NAME: T`)
# assignment, or a recognised check row or stage-table row in
# scripts/design-eval.py -- or a continuation line of one of those.
# Anything else at column 0 (an import, a `del`, a tuple assignment, a
# `globals()[...] = ...`, a bare call, an augmented assignment, a compound
# statement opener such as `if`, a decorator, a bare string literal, a
# semicolon-separated pair of statements, a walrus) is a CHANGE even though
# no line was removed.  A name is FRESH when it is not a Python builtin, not
# bound by an import in the old file, not bound at column 0 in the old file,
# and not bound earlier in the same added lines.  An indented line at the
# insertion point is a CHANGE too (D1) unless it is a recognised check row
# or stage-table row; the indented body of a freshly added def/class is
# allowed while it stays indented.
#
# D5: Python evaluates a module-level assignment, a def's parameter defaults
# and return annotation, and a class's bases at import time, so the
# expression side is restricted to literals and plain names.  The right-hand
# side of an allowed fresh assignment, a fresh def's parameter default and a
# fresh class's base must not contain a `.` (attribute access), a `name(`
# call, a `__` dunder name, `lambda`, a walrus `:=`, a comprehension `for`,
# `yield` or `await`; an annotation must be plain identifiers (`int`,
# `int | None`).  Numbers, strings, True/False/None, plain names, list /
# tuple / dict / set literals of those, operators and grouping parentheses
# stay allowed.
_PY_BUILTINS = frozenset(dir(builtins))
_PY_DEF_RE = re.compile(r'^(?:async\s+def|def|class)\s+([A-Za-z_][A-Za-z0-9_]*)')
_PY_ASSIGN_RE = re.compile(
    r'^([A-Za-z_][A-Za-z0-9_]*)\s*(?::[^=]+)?(?:[+\-*/%|&^@]|//|\*\*|>>|<<)?=(?!=)')
_PY_DEF_HEAD_RE = re.compile(r'^(?:async\s+def|def|class)\s+([A-Za-z_][A-Za-z0-9_]*)\s*(?:\(|:)')
_PY_SINGLE_ASSIGN_RE = re.compile(r'^([A-Za-z_][A-Za-z0-9_]*)\s*(?::[^=]+?)?=(?!=)')
_PY_ANNOT_ASSIGN_RE = re.compile(r'^([A-Za-z_][A-Za-z0-9_]*)\s*:\s*([^=]+?)\s*=(?!=)')
_PY_BARE_ANNOT_RE = re.compile(r'^([A-Za-z_][A-Za-z0-9_]*)\s*:\s*([^=]+)$')
_PY_AUGMENT_RE = re.compile(r'^([A-Za-z_][A-Za-z0-9_]*)\s*(?:[+\-*/%|&^@]|//|\*\*|>>|<<)=')
_PY_WORD_RE = re.compile(r'^([A-Za-z_][A-Za-z0-9_]*)')
_PY_FORBIDDEN_WORDS = {
    'if': 'compound statement opener (if)',
    'elif': 'compound statement opener (elif)',
    'else': 'compound statement opener (else)',
    'for': 'compound statement opener (for)',
    'while': 'compound statement opener (while)',
    'with': 'compound statement opener (with)',
    'try': 'compound statement opener (try)',
    'except': 'compound statement opener (except)',
    'finally': 'compound statement opener (finally)',
    'match': 'compound statement opener (match)',
    'case': 'compound statement opener (case)',
    'async': 'compound statement opener (async)',
    'del': 'del statement',
    'import': 'import statement',
    'from': 'from ... import statement',
    'global': 'global statement',
    'nonlocal': 'nonlocal statement',
    'assert': 'assert statement',
    'raise': 'raise statement',
    'return': 'return statement',
    'yield': 'yield statement',
    'pass': 'pass statement',
    'break': 'break statement',
    'continue': 'continue statement',
    'lambda': 'lambda expression statement',
}


def _advance_triple(line, triple):
    """The triple-quote state after one line of Python source."""
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    i = 0
    n = len(line)
    while i < n:
        if triple is not None:
            if line[i] == backslash:
                i += 2
                continue
            if line.startswith(triple, i):
                triple = None
                i += 3
                continue
            i += 1
            continue
        ch = line[i]
        if ch == '#':
            break
        if ch in quote_chars:
            if line.startswith(ch * 3, i):
                triple = ch * 3
                i += 3
                continue
            i += 1
            while i < n:
                if line[i] == backslash:
                    i += 2
                    continue
                if line[i] == ch:
                    i += 1
                    break
                i += 1
            continue
        i += 1
    return triple


def _triple_at(lines, stop):
    triple = None
    for index in range(max(0, min(stop, len(lines)))):
        triple = _advance_triple(lines[index], triple)
    return triple


def _python_bindings(lines, start_state=None):
    """Names bound at column 0 by lines, skipping text inside triple-quoted
    strings (docstrings and fixture literals)."""
    names = []
    triple = start_state
    for line in lines:
        if triple is None:
            match = _PY_DEF_RE.match(line) or _PY_ASSIGN_RE.match(line)
            if match:
                names.append(match.group(1))
        triple = _advance_triple(line, triple)
    return names


def _import_list_names(text):
    """Names bound by the comma-separated list of an import statement."""
    names = []
    for part in text.split(','):
        words = part.strip().split()
        if not words:
            continue
        if len(words) >= 3 and words[1] == 'as':
            names.append(words[2])
        else:
            names.append(words[0].split('.')[0])
    return names


def _python_import_names(old_lines):
    """Names bound at column 0 by the import statements of the old file:
    `import X` -> X (the top-level package of `import a.b`), `import X as Y`
    -> Y, `from X import Y` -> Y, `from X import Y as Z` -> Z, and each name
    of a comma or parenthesised multi-line `from X import (...)` list."""
    names = []
    triple = None
    i = 0
    n = len(old_lines)
    while i < n:
        line = old_lines[i]
        if triple is not None:
            triple = _advance_triple(line, triple)
            i += 1
            continue
        text = line.rstrip()
        if text.startswith('import ') or text.startswith('import\t'):
            j = i
            joined = text
            while joined.endswith(chr(92)) and j + 1 < n:
                j += 1
                joined = joined[:-1] + ' ' + old_lines[j].strip()
            names.extend(_import_list_names(joined[len('import'):].strip()))
            i = j + 1
            continue
        if text.startswith('from ') and ' import ' in text:
            j = i
            joined = text
            while True:
                after = joined.split(' import ', 1)[1]
                if '(' in after and ')' not in after and j + 1 < n:
                    j += 1
                    joined = joined + ' ' + old_lines[j].strip()
                    continue
                if joined.endswith(chr(92)) and j + 1 < n:
                    j += 1
                    joined = joined[:-1] + ' ' + old_lines[j].strip()
                    continue
                break
            after = joined.split(' import ', 1)[1].strip()
            if after.startswith('('):
                after = after[1:]
            if after.endswith(')'):
                after = after[:-1]
            names.extend(_import_list_names(after))
            i = j + 1
            continue
        triple = _advance_triple(line, triple)
        i += 1
    return names


def _is_append_only(hunk, old_lines):
    return hunk['old_count'] == 0 and hunk['old_start'] == len(old_lines)


def _is_top_level_definition(path, hunk, core, old_lines):
    first = core[0]
    if not first or first[0] in ' \t':
        return False
    starters = _starters_for(path)
    if not any(first.startswith(s) for s in starters):
        return False
    for line in core[1:]:
        if not line.strip():
            continue
        if line[0] in ' \t':
            continue
        if line.strip() in _CLOSERS:
            continue
        if any(line.startswith(s) for s in starters):
            continue
        return False
    if path.endswith('.py'):
        depth, in_string = _scan_code(old_lines, hunk['old_start'])
        if depth != 0 or in_string:
            return False
    return True


def _is_scenario_step(path, hunk, core, old_lines):
    if not SCENARIO_RE.match(path):
        return False
    body = ''.join(line.strip() for line in core).strip()
    if not body.startswith('{'):
        return False
    if not (body.endswith('}') or body.endswith('},')):
        return False
    if not _balanced(core):
        return False
    if hunk['old_start'] < 1 or hunk['old_start'] > len(old_lines):
        return False
    prev = old_lines[hunk['old_start'] - 1].strip()
    return prev.endswith('[') or prev.endswith('},') or prev.endswith('{')


def _py_not_allowed(category):
    """The plain why line for an added column-0 line outside the allowlist."""
    return ('an added top-level line is not an allowed addition shape (%s); a Python oracle file '
            'accepts only a fresh def/class, a single fresh NAME = assignment, a check row or a '
            'stage row' % category)


def _py_freshness(name, old_defined, old_imported, added_names):
    """'' when the name is fresh, else the plain why line."""
    if name in _PY_BUILTINS:
        return ('an added top-level binding shadows the builtin %s (the rest of the file would call '
                'the new value)' % name)
    if name in old_imported:
        return ('an added top-level binding shadows the name %s bound by an import (the rest of the '
                'file would call the new value)' % name)
    if name in old_defined:
        return ('an added top-level binding rebinds an existing name (%s); it would replace the '
                'existing definition even though no line was removed' % name)
    if name in added_names:
        return ('an added top-level binding reuses the name %s added earlier in the same change' % name)
    return ''


def _py_line_state(line, depth, triple):
    """(bracket depth, triple-quote state, backslash continuation) after one
    physical line of Python source."""
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    i = 0
    n = len(line)
    continued = False
    while i < n:
        if triple is not None:
            if line[i] == backslash:
                i += 2
                continue
            if line.startswith(triple, i):
                triple = None
                i += 3
                continue
            i += 1
            continue
        ch = line[i]
        if ch == '#':
            break
        if ch == backslash and not line[i + 1:].strip():
            continued = True
            break
        if ch in quote_chars:
            if line.startswith(ch * 3, i):
                triple = ch * 3
                i += 3
                continue
            i += 1
            while i < n:
                if line[i] == backslash:
                    i += 2
                    continue
                if line[i] == ch:
                    i += 1
                    break
                i += 1
            continue
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            if depth > 0:
                depth -= 1
        i += 1
    return depth, triple, continued


def _py_split_logical_lines(added):
    """[(group_lines, complete)] for the added physical lines.  A logical line
    continues while brackets are open, a triple-quoted string is open, or the
    line ends with a backslash; complete is False when the last logical line
    is left open."""
    groups = []
    current = []
    depth = 0
    triple = None
    continued = False
    for line in added:
        if not current and depth == 0 and triple is None and not continued and not line.strip():
            groups.append(([line], True))
            continue
        current.append(line)
        depth, triple, continued = _py_line_state(line, depth, triple)
        if depth == 0 and triple is None and not continued:
            groups.append((current, True))
            current = []
    if current:
        groups.append((current, False))
    return groups


def _py_code_part(line):
    """The line up to the first # outside a string literal, right-stripped."""
    out = []
    quote = None
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    i = 0
    n = len(line)
    while i < n:
        ch = line[i]
        if quote is not None:
            if ch == backslash:
                out.append(line[i:i + 2])
                i += 2
                continue
            if ch == quote:
                quote = None
            out.append(ch)
            i += 1
            continue
        if ch == '#':
            break
        if ch in quote_chars:
            quote = ch
        out.append(ch)
        i += 1
    return ''.join(out).rstrip()


def _py_scan_text(lines):
    """Scan Python lines: {'semicolon': a ; at bracket depth 0 outside
    strings, 'walrus': a := outside strings, 'assigns': plain = signs at
    depth 0 outside strings (==, !=, <=, >=, augmented and walrus not
    counted), 'tail': the code after the bracket that first closed the
    statement back to depth 0 ('' when the statement ends there)}."""
    text = '\n'.join(lines)
    n = len(text)
    depth = 0
    triple = None
    quote = None
    semicolon = False
    walrus = False
    assigns = 0
    seen_open = False
    close_pos = None
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    i = 0
    while i < n:
        ch = text[i]
        if triple is not None:
            if ch == backslash:
                i += 2
                continue
            if text.startswith(triple, i):
                triple = None
                i += 3
                continue
            i += 1
            continue
        if quote is not None:
            if ch == backslash:
                i += 2
                continue
            if ch == quote:
                quote = None
            i += 1
            continue
        if ch == '#':
            nl = text.find('\n', i)
            if nl < 0:
                break
            i = nl + 1
            continue
        if ch in quote_chars:
            if text.startswith(ch * 3, i):
                triple = ch * 3
                i += 3
                continue
            quote = ch
            i += 1
            continue
        if ch == ':' and i + 1 < n and text[i + 1] == '=':
            walrus = True
            i += 2
            continue
        if ch in '([{':
            depth += 1
            if depth == 1:
                seen_open = True
            i += 1
            continue
        if ch in ')]}':
            if depth > 0:
                depth -= 1
                if depth == 0 and seen_open and close_pos is None:
                    close_pos = i + 1
            i += 1
            continue
        if ch == ';' and depth == 0:
            semicolon = True
        if ch == '=' and depth == 0:
            prev = text[i - 1] if i > 0 else ''
            nxt = text[i + 1] if i + 1 < n else ''
            if prev not in '=!<>+-*/%&|^@:' and nxt != '=':
                assigns += 1
        i += 1
    tail = ''
    if close_pos is not None and depth == 0:
        tail = _py_code_part(text[close_pos:]).strip()
    return {'semicolon': semicolon, 'walrus': walrus, 'assigns': assigns, 'tail': tail}


def _py_shape_label(code):
    """A short plain name for a column-0 line outside the allowlist."""
    s = code.strip()
    if s.startswith('@'):
        return 'a decorator at column 0 (it runs code at import)'
    if s[:1] in (chr(34), chr(39)):
        return 'a bare string literal at module level'
    if _PY_AUGMENT_RE.match(s):
        return 'an augmented assignment'
    if '=' in s and (':' + '=') in s:
        return 'a walrus assignment'
    eq = _py_first_assign_equals(s)
    if eq is not None:
        target = s[:eq].strip()
        if ',' in target:
            return 'a tuple assignment'
        if any(ch in target for ch in '([].'):
            return 'a subscript or attribute assignment'
        return 'an assignment with a compound target'
    if '(' in s:
        return 'a bare call expression'
    return 'an expression statement'


def _py_first_assign_equals(text):
    """Index of the first plain assignment '=' in text outside string
    literals (not ==, !=, <=, >=, augmented or walrus), or None."""
    quote = None
    triple = None
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if triple is not None:
            if ch == backslash:
                i += 2
                continue
            if text.startswith(triple, i):
                triple = None
                i += 3
                continue
            i += 1
            continue
        if quote is not None:
            if ch == backslash:
                i += 2
                continue
            if ch == quote:
                quote = None
            i += 1
            continue
        if ch == '#':
            return None
        if ch in quote_chars:
            if text.startswith(ch * 3, i):
                triple = ch * 3
                i += 3
                continue
            quote = ch
            i += 1
            continue
        if ch == '=':
            prev = text[i - 1] if i > 0 else ''
            nxt = text[i + 1] if i + 1 < n else ''
            if prev not in '=!<>+-*/%&|^@:' and nxt != '=':
                return i
        i += 1
    return None


def _py_check_row_head(stripped):
    return (stripped.startswith("counts_check(checks, '") or
            stripped.startswith("not_implemented(checks, '"))


def _py_group_opens_block(group):
    """True when the logical line ends with a colon (a def/class body follows)."""
    return _py_code_part(group[-1]).strip().endswith(':')


# --- D5: the expression side of the allowed shapes -------------------------
#
# Restrict the expression side of an allowed fresh assignment, a fresh def's
# parameter defaults and return annotation, and a fresh class's bases to
# literals and plain names: no `.` (attribute access), no `name(` call, no
# `__` dunder name, no `lambda`, no walrus `:=`, no comprehension `for`, no
# `yield` or `await`.  The checks run on the text with the contents of plain
# string literals masked out (an f-string's contents stay in view: they are
# expressions); a decimal number's dot is not an attribute.
_PY_PLAIN_ANNOT_RE = re.compile(r'^[A-Za-z_][A-Za-z0-9_]*(\s*\|\s*[A-Za-z_][A-Za-z0-9_]*)*$')
_PY_PLAIN_NAME_RE = re.compile(r'^[A-Za-z_][A-Za-z0-9_]*$')
_PY_ATTR_RE = re.compile(r'\.\s*[A-Za-z_]')
_PY_CALL_RE = re.compile(r'([A-Za-z_][A-Za-z0-9_]*)\s*\(')
_PY_HEAD_PAREN_RE = re.compile(r'^(?:async\s+def|def|class)\s+[A-Za-z_][A-Za-z0-9_]*\s*')


def _py_mask_strings(text):
    """The text with the contents of plain string literals and # comments
    removed (each plain literal becomes Q), so the expression checks see only
    code.  An f-string's contents stay in view: they are expressions."""
    out = []
    i = 0
    n = len(text)
    quote = None
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    while i < n:
        ch = text[i]
        if quote is not None:
            if ch == backslash:
                i += 2
                continue
            if text.startswith(quote, i):
                i += len(quote)
                quote = None
                continue
            i += 1
            continue
        if ch == '#':
            nl = text.find('\n', i)
            if nl < 0:
                break
            out.append('\n')
            i = nl + 1
            continue
        if ch in quote_chars:
            j = i - 1
            prefix = []
            while j >= 0 and (text[j].isalnum() or text[j] == '_'):
                prefix.append(text[j])
                j -= 1
            if 'f' in ''.join(prefix).lower():
                out.append(ch)
                i += 1
                continue
            if text.startswith(ch * 3, i):
                quote = ch * 3
                out.append('Q')
                i += 3
                continue
            quote = ch
            out.append('Q')
            i += 1
            continue
        out.append(ch)
        i += 1
    return ''.join(out)


def _py_expr_problems(text):
    """Plain phrases for what in text is not a literal or a plain name."""
    masked = _py_mask_strings(text)
    found = []
    if _PY_ATTR_RE.search(masked):
        found.append('it uses an attribute')
    for match in _PY_CALL_RE.finditer(masked):
        if not keyword.iskeyword(match.group(1)):
            found.append('it calls %s()' % match.group(1))
            break
    if '__' in masked:
        found.append('it uses a dunder name')
    if re.search(r'\blambda\b', masked):
        found.append('it uses lambda')
    if ':=' in masked:
        found.append('it uses :=')
    if re.search(r'\bfor\b', masked):
        found.append('it uses a comprehension (for)')
    if re.search(r'\byield\b', masked):
        found.append('it uses yield')
    if re.search(r'\bawait\b', masked):
        found.append('it uses await')
    return found


def _py_expr_why(what, problems):
    return ('%s is not a literal or a plain name (%s) - Python would run it at import'
            % (what, '; '.join(problems)))


def _py_annotation_problem(text, what):
    """'' when text is a plain identifier or plain identifiers joined by |."""
    t = text.strip()
    if not t:
        return ''
    if _PY_PLAIN_ANNOT_RE.match(t):
        return ''
    return '%s is not a plain name (%s)' % (what, trim(t, 60))


def _py_split_top_level(text, sep=','):
    """Split text at sep where the brackets are at depth 0 and outside
    strings; comments run to the end of their line."""
    parts = []
    start = 0
    depth = 0
    i = 0
    n = len(text)
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    while i < n:
        ch = text[i]
        if ch in quote_chars:
            quote = ch * 3 if text.startswith(ch * 3, i) else ch
            i += len(quote)
            while i < n:
                if text[i] == backslash:
                    i += 2
                    continue
                if text.startswith(quote, i):
                    i += len(quote)
                    break
                i += 1
            continue
        if ch == '#':
            nl = text.find('\n', i)
            i = n if nl < 0 else nl + 1
            continue
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            if depth > 0:
                depth -= 1
        elif ch == sep and depth == 0:
            parts.append(text[start:i])
            start = i + 1
        i += 1
    parts.append(text[start:])
    return parts


def _py_top_level_equals(text):
    """Index of the first plain '=' (not ==, !=, <=, >=, augmented, walrus)
    where brackets are at depth 0 and outside strings, or None."""
    depth = 0
    i = 0
    n = len(text)
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    while i < n:
        ch = text[i]
        if ch in quote_chars:
            quote = ch * 3 if text.startswith(ch * 3, i) else ch
            i += len(quote)
            while i < n:
                if text[i] == backslash:
                    i += 2
                    continue
                if text.startswith(quote, i):
                    i += len(quote)
                    break
                i += 1
            continue
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            if depth > 0:
                depth -= 1
        elif ch == '=' and depth == 0:
            prev = text[i - 1] if i > 0 else ''
            nxt = text[i + 1] if i + 1 < n else ''
            if prev not in '=!<>+-*/%&|^@:' and nxt != '=':
                return i
        i += 1
    return None


def _py_paren_inside(text, open_index):
    """The text between the '(' at open_index and its matching ')' (None when
    there is no matching ')')."""
    depth = 0
    i = open_index
    n = len(text)
    backslash = chr(92)
    quote_chars = (chr(34), chr(39))
    while i < n:
        ch = text[i]
        if ch in quote_chars:
            quote = ch * 3 if text.startswith(ch * 3, i) else ch
            i += len(quote)
            while i < n:
                if text[i] == backslash:
                    i += 2
                    continue
                if text.startswith(quote, i):
                    i += len(quote)
                    break
                i += 1
            continue
        if ch == '#':
            nl = text.find('\n', i)
            i = n if nl < 0 else nl + 1
            continue
        if ch == '(':
            depth += 1
        elif ch == ')':
            depth -= 1
            if depth == 0:
                return text[open_index + 1:i]
        i += 1
    return None


def _py_rhs_text(group):
    """The text after the first top-level '=' of an added logical line."""
    text = '\n'.join(group)
    eq = _py_top_level_equals(text)
    if eq is None:
        return ''
    return text[eq + 1:]


def _py_head_problem(group):
    """'' when a fresh def/class head's class bases, parameter defaults,
    parameter annotations and return annotation are literals and plain
    names."""
    text = '\n'.join(group)
    code = text.lstrip()
    is_class = code.startswith('class ')
    match = _PY_HEAD_PAREN_RE.match(code)
    if not match:
        return ''
    pos = match.end()
    if not code.startswith('(', pos):
        return ''
    inside = _py_paren_inside(code, pos)
    if inside is None:
        return ''
    if is_class:
        for part in _py_split_top_level(inside):
            base = _py_code_part(part).strip()
            if not base:
                continue
            if not _PY_PLAIN_NAME_RE.match(base):
                return ("an added class's base is not a plain name (%s) - Python would run it at import"
                        % trim(base, 60))
        return ''
    for part in _py_split_top_level(inside):
        param = _py_code_part(part).strip()
        if not param:
            continue
        name_part = param.lstrip('*/').strip()
        if not name_part:
            continue
        eq = _py_top_level_equals(name_part)
        if eq is not None:
            default = name_part[eq + 1:]
            head_part = name_part[:eq]
        else:
            default = None
            head_part = name_part
        if ':' in head_part:
            annotation = head_part.split(':', 1)[1]
            problems = _py_expr_problems(annotation)
            if problems:
                return _py_expr_why("an added def's parameter annotation", problems)
        if default is not None:
            problems = _py_expr_problems(default)
            if problems:
                return _py_expr_why("an added def's parameter default", problems)
    close = pos + 1 + len(inside) + 1
    after = code[close:]
    arrow = after.find('->')
    if arrow >= 0:
        ret = after[arrow + 2:]
        colon = ret.rfind(':')
        if colon >= 0:
            ret = ret[:colon]
        ret = _py_code_part(ret).strip()
        if ret:
            problems = _py_expr_problems(ret)
            if problems:
                return _py_expr_why("an added def's return annotation", problems)
    return ''


def _python_hunk_allowed(path, old_lines, hunk):
    """(True, [kinds]) or (False, reason) for a lines-added-only hunk in a
    Python oracle text file: the insertion point must be at statement level
    and every added line at column 0 must pass the allowlist (blank, comment,
    fresh def/class, fresh single-name assignment, recognised check row or
    stage-table row, or a continuation line of one of those)."""
    depth, in_string = _scan_code(old_lines, hunk['old_start'])
    first_added = next((line for line in hunk['added'] if line.strip()), '')
    stage_in_list = (depth == 1 and not in_string and
                     _STAGE_ROW_RE.match(first_added.strip()) is not None)
    if in_string or (depth != 0 and not stage_in_list):
        return False, ('an inserted line inside an existing block: a change, not an addition '
                       '(it alters what the existing code does even though no line was removed)')
    old_defined = set(_python_bindings(old_lines))
    old_imported = set(_python_import_names(old_lines))
    added_names = set()
    kinds = []

    def add_kind(label):
        if label not in kinds:
            kinds.append(label)

    prev_code = ''
    if 1 <= hunk['old_start'] <= len(old_lines):
        prev_code = old_lines[hunk['old_start'] - 1].strip()
    prev_stage_row = False
    in_def_body = False
    groups = _py_split_logical_lines(hunk['added'])
    for group, complete in groups:
        first = group[0]
        stripped = first.strip()
        if not stripped:
            add_kind('blank lines')
            continue
        if stripped.startswith('#'):
            add_kind('comments')
            continue
        if not complete:
            return False, _py_not_allowed('a statement left open at the end of the change')
        scan = _py_scan_text(group)
        if scan['semicolon']:
            return False, _py_not_allowed('semicolon-separated statements on one line')
        if scan['walrus']:
            return False, _py_not_allowed('a walrus assignment (:=)')
        column0 = first[:1] not in (' ', '\t')
        if stage_in_list:
            # inside the stage-table list (bracket depth 1): only stage-table rows
            if _STAGE_ROW_RE.match(stripped) and scan['tail'] == ',':
                if not (prev_code.endswith('[') or prev_code.endswith(',') or prev_stage_row):
                    return False, _py_not_allowed('a stage-table row that does not follow a list item')
                add_kind('new stage-table row')
                prev_stage_row = True
                prev_code = group[-1].strip()
                continue
            return False, _py_not_allowed('an inserted line inside the stage-table list')
        if in_def_body and not column0:
            # an indented line of the freshly added def/class body
            continue
        if not column0:
            # an indented statement at the insertion point: only a recognised
            # check row or stage-table row in scripts/design-eval.py
            if path == 'scripts/design-eval.py' and _py_check_row_head(stripped):
                if scan['tail'] not in ('', ','):
                    return False, _py_not_allowed('a check row followed by more code')
                add_kind('new check row')
                prev_stage_row = False
                prev_code = group[-1].strip()
                continue
            if path == 'scripts/design-eval.py' and _STAGE_ROW_RE.match(stripped):
                if scan['tail'] != ',':
                    return False, _py_not_allowed('a stage-table row that does not end with a comma')
                if not (prev_code.endswith('[') or prev_code.endswith(',') or prev_stage_row):
                    return False, _py_not_allowed('a stage-table row that does not follow a list item')
                add_kind('new stage-table row')
                prev_stage_row = True
                prev_code = group[-1].strip()
                continue
            return False, ('an inserted line inside an existing block: a change, not an addition '
                           '(it alters what the existing code does even though no line was removed)')
        # a column-0 statement
        in_def_body = False
        prev_stage_row = False
        code = _py_code_part(first)
        head = _PY_DEF_HEAD_RE.match(code)
        if not head:
            word_match = _PY_WORD_RE.match(code)
            word = word_match.group(1) if word_match else ''
            if word and word in _PY_FORBIDDEN_WORDS:
                if word in ('match', 'case'):
                    if code.rstrip().endswith(':'):
                        return False, _py_not_allowed(_PY_FORBIDDEN_WORDS[word])
                else:
                    return False, _py_not_allowed(_PY_FORBIDDEN_WORDS[word])
        if head:
            name = head.group(1)
            reason = _py_freshness(name, old_defined, old_imported, added_names)
            if reason:
                return False, reason
            head_problem = _py_head_problem(group)
            if head_problem:
                return False, head_problem
            added_names.add(name)
            add_kind('new top-level definition')
            in_def_body = _py_group_opens_block(group)
            prev_code = group[-1].strip()
            continue
        assign = _PY_SINGLE_ASSIGN_RE.match(code)
        if assign:
            if scan['assigns'] != 1:
                return False, _py_not_allowed('a chained assignment (more than one target)')
            name = assign.group(1)
            reason = _py_freshness(name, old_defined, old_imported, added_names)
            if reason:
                return False, reason
            annot_match = _PY_ANNOT_ASSIGN_RE.match(code)
            if annot_match:
                annot_problem = _py_annotation_problem(annot_match.group(2),
                                                       "an added assignment's type annotation")
                if annot_problem:
                    return False, annot_problem
            problems = _py_expr_problems(_py_rhs_text(group))
            if problems:
                return False, _py_expr_why("an added assignment's right-hand side", problems)
            added_names.add(name)
            add_kind('new top-level assignment')
            prev_code = group[-1].strip()
            continue
        annot = _PY_BARE_ANNOT_RE.match(code)
        if annot:
            name = annot.group(1)
            reason = _py_freshness(name, old_defined, old_imported, added_names)
            if reason:
                return False, reason
            annot_problem = _py_annotation_problem(annot.group(2), 'an added annotation')
            if annot_problem:
                return False, annot_problem
            added_names.add(name)
            add_kind('new top-level assignment')
            prev_code = group[-1].strip()
            continue
        if path == 'scripts/design-eval.py' and _py_check_row_head(stripped):
            if scan['tail'] not in ('', ','):
                return False, _py_not_allowed('a check row followed by more code')
            add_kind('new check row')
            prev_code = group[-1].strip()
            continue
        if path == 'scripts/design-eval.py' and _STAGE_ROW_RE.match(stripped):
            if scan['tail'] != ',':
                return False, _py_not_allowed('a stage-table row that does not end with a comma')
            if not (prev_code.endswith('[') or prev_code.endswith(',') or prev_stage_row):
                return False, _py_not_allowed('a stage-table row that does not follow a list item')
            add_kind('new stage-table row')
            prev_stage_row = True
            prev_code = group[-1].strip()
            continue
        return False, _py_not_allowed(_py_shape_label(code))
    if _is_append_only(hunk, old_lines) and 'appended at the end of the file' not in kinds:
        kinds.insert(0, 'appended at the end of the file')
    if not kinds:
        kinds.append('blank lines or comments')
    return True, kinds


def all_hunks_allowed(path, old_lines, hunks):
    """(True, why) when every lines-added-only hunk is an allowed addition;
    (False, reason) otherwise, where reason is a plain explanation (empty
    when the hunk is simply not one of the allowed shapes)."""
    is_python = path.endswith('.py')
    kinds = []
    for hunk in hunks:
        if is_python:
            allowed, detail = _python_hunk_allowed(path, old_lines, hunk)
            if not allowed:
                return False, detail
            for label in detail:
                if label not in kinds:
                    kinds.append(label)
            continue
        added = hunk['added']
        if _is_append_only(hunk, old_lines):
            if 'appended at the end of the file' not in kinds:
                kinds.append('appended at the end of the file')
            continue
        core = _core_lines(added)
        if not core:
            return False, ''
        if _is_scenario_step(path, hunk, core, old_lines):
            label = 'new step object'
        elif _is_top_level_definition(path, hunk, core, old_lines):
            label = 'new top-level definition'
        else:
            return False, ''
        if label not in kinds:
            kinds.append(label)
    if not kinds:
        kinds.append('no statement at column 0')
    return True, 'lines added only (%s; no existing line removed or modified)' % ', '.join(kinds)


# ---------------------------------------------------------- timing masks ---

# Copies of scripts/eval-report-compare.py's MASK_KEYS and STRING_MASKS (see
# that file's header: "Masked JSON keys (declared list)" and "Masked timing
# figures inside strings").  They are used when the repository under test does
# not expose them by import.  MASK_KEYS is loaded to keep the two in step; the
# guard never compares the record blocks those keys live in.
FALLBACK_MASK_KEYS = (
    'ms', 'capture_ms', 'capture_wall_ms', 'frame_times_ms',
    'frame_time_p50_ms', 'frame_time_p95_ms', 'frame_time_p99_ms', 'frame_time_max_ms',
    'load_to_first_frame_ms', 'frame_p50_ms', 'frame_p95_ms', 'frame_max_ms',
    'first_frame_ms', 'mesh_build_ms', 'timings_ms', 'value_ms',
    'b1_cold_first_frame_p50_ms', 'b1_cold_first_frame_p95_ms',
    'b1_steady_state_p50_ms', 'b1_steady_state_p95_ms',
    'pick_latency_p50_ms', 'pick_latency_p95_ms', 'pick_latency_max_ms',
    'timing', 'wall', 'wall_ms',
    'p50', 'p95', 'p99',
)
_NUM = r'-?\d+(?:\.\d+)?'
FALLBACK_STRING_MASKS = (
    (r"('ms':\s*)" + _NUM, r'\1<T>'),
    (r'(\b(?:p50|p95|p99)\b\s*(?:[:=]|<=|>=|<|>)?\s*)' + _NUM, r'\1<T>'),
    (r'(' + _NUM + r')(\s*ms\b)', r'<T>\2'),
    (r'(latency\s+)' + _NUM + r'(\s*frame\(s\)\s*max)', r'\1<T>\2'),
    (r'(\(two full runs\)\s*)' + _NUM, r'\1<T>'),
)


# Observed-only volatile run counters.  The real-window check P10-16 and the
# zoom-range check P10-17 carry run-to-run counters in their `observed` text
# (events, painted, posted, frames_presented, skips, distinct_colours,
# majority_pct, saturated_pct, and the PNG band percentages band_building_pct
# and band_hollow_pct, which move with the hover tooltip drawn over the roof),
# and the orbit-faces check P10-18 carries per-pose `nonfield N%` / `hollow N%`
# pixel percentages and the numbers after its `hollow=True (N)` / `empty=True
# (N)` control booleans, so a regenerated report differs there without any
# expectation moving.  These masks are applied AFTER the comparator's timing
# masks and ONLY to check-row `observed` and `evidence` text (and the report.md
# observed/evidence cells); requirement, expected, tolerance and result are
# compared literally and an expectation change is still a CHANGE.
# Only the numbers in these syntactic positions are masked: the keys, the
# True/False control flags, band_rows, families and everything else stay
# literal.
VOLATILE_OBSERVED_MASKS = (
    (re.compile(r'(painted\s+)\d+'), r'\1<T>'),
    (re.compile(r'(events\s+)\d+'), r'\1<T>'),
    (re.compile(r"('events':\s*)\d+"), r'\1<T>'),
    (re.compile(r"('painted':\s*)\d+"), r'\1<T>'),
    (re.compile(r"('posted':\s*)\d+"), r'\1<T>'),
    (re.compile(r'(frames_presented\s+)\d+'), r'\1<T>'),
    (re.compile(r'(skips\s+)\d+'), r'\1<T>'),
    (re.compile(r"('distinct_colours':\s*)\d+"), r'\1<T>'),
    (re.compile(r"('majority_pct':\s*)-?\d+(?:\.\d+)?"), r'\1<T>'),
    (re.compile(r"('saturated_pct':\s*)-?\d+(?:\.\d+)?"), r'\1<T>'),
    (re.compile(r"('band_building_pct':\s*)-?\d+(?:\.\d+)?"), r'\1<T>'),
    (re.compile(r"('band_hollow_pct':\s*)-?\d+(?:\.\d+)?"), r'\1<T>'),
    (re.compile(r'(nonfield\s+)-?\d+(?:\.\d+)?(%)'), r'\1<T>\2'),
    (re.compile(r'(hollow\s+)-?\d+(?:\.\d+)?(%)'), r'\1<T>\2'),
    (re.compile(r'(hollow=(?:True|False)\s*\()-?\d+(?:\.\d+)?(\))'), r'\1<T>\2'),
    (re.compile(r'(empty=(?:True|False)\s*\()-?\d+(?:\.\d+)?(\))'), r'\1<T>\2'),
)


def load_masks(repo):
    """The comparator's string masks from the repository under test when they
    can be read, otherwise the copies above.

    The comparator's source is compiled and executed in a private namespace
    rather than imported: importing would write a __pycache__ .pyc into the
    repository being scanned, which would itself look like a product file.
    """
    path = os.path.join(repo, 'scripts', 'eval-report-compare.py')
    if os.path.isfile(path):
        try:
            with open(path, 'r', encoding='utf-8', errors='replace') as handle:
                source = handle.read()
            namespace = {'__name__': 'scarpa_eval_report_compare_for_oracle_guard', '__file__': path}
            exec(compile(source, path, 'exec'), namespace)
            keys = namespace['MASK_KEYS']
            masks = namespace['STRING_MASKS']
            compiled = [(pat if isinstance(pat, re.Pattern) else re.compile(pat), rep) for pat, rep in masks]
            if compiled and all(isinstance(pat, re.Pattern) for pat, _ in compiled) and keys:
                return {'keys': set(keys), 'string_masks': compiled, 'source': path}
        except Exception:
            pass
    return {
        'keys': set(FALLBACK_MASK_KEYS),
        'string_masks': [(re.compile(pat), rep) for pat, rep in FALLBACK_STRING_MASKS],
        'source': 'built-in copies of scripts/eval-report-compare.py',
    }


def mask_text(value, masks):
    if not isinstance(value, str):
        return norm_field(value)
    out = value
    for pat, rep in masks['string_masks']:
        out = pat.sub(rep, out)
    for pat, rep in VOLATILE_OBSERVED_MASKS:
        out = pat.sub(rep, out)
    return out


def norm_field(value):
    if isinstance(value, str):
        return value
    return json.dumps(value, sort_keys=True, ensure_ascii=False)


# -------------------------------------------------------------- reports ---

def looks_like_json_report(text):
    try:
        doc = json.loads(text)
    except Exception:
        return False
    if not isinstance(doc, dict):
        return False
    checks = doc.get('checks')
    if not isinstance(checks, list):
        return False
    return all(isinstance(row, dict) and 'id' in row for row in checks)


def split_md_row(line):
    body = line.strip()
    if body.startswith('|'):
        body = body[1:]
    if body.endswith('|'):
        body = body[:-1]
    return [cell.strip() for cell in re.split(r'\s\|\s', body)]


def parse_md_report(text):
    rows = {}
    order = []
    overall = None
    in_checks = False
    for line in text.splitlines():
        if line.startswith('## '):
            in_checks = line.strip().lower() == '## checks'
            continue
        if overall is None and line.startswith('- overall:'):
            overall = line.strip()
        if in_checks and line.startswith('|'):
            cells = split_md_row(line)
            if not cells:
                continue
            cid = cells[0]
            if cid == 'id' or set(cid) <= set('-: '):
                continue
            if cid not in rows:
                order.append(cid)
            rows[cid] = cells
    return rows, order, overall


def looks_like_md_report(text):
    rows, order, _ = parse_md_report(text)
    return bool(order)


def report_kind(repo, base_sha, head_sha, status, path):
    """'json' or 'md' when path is a committed design-eval report, else None."""
    if not path.startswith(REPORT_ROOT) or path.startswith(GOLDEN_ROOT):
        return None
    if path.endswith('.json'):
        head_text = git_show_text(repo, head_sha, path)
        base_text = git_show_text(repo, base_sha, path)
        for text in (head_text, base_text):
            if text is not None and looks_like_json_report(text):
                return 'json'
        return None
    if path.endswith('.md'):
        head_text = git_show_text(repo, head_sha, path)
        base_text = git_show_text(repo, base_sha, path)
        for text in (head_text, base_text):
            if text is not None and looks_like_md_report(text):
                return 'md'
        return None
    return None


def index_json_checks(doc):
    rows = {}
    order = []
    checks = doc.get('checks') if isinstance(doc, dict) else None
    if not isinstance(checks, list):
        return rows, order
    for row in checks:
        if isinstance(row, dict) and 'id' in row:
            cid = str(row['id'])
            if cid not in rows:
                order.append(cid)
            rows[cid] = row
    return rows, order


def compare_json_report(base_text, head_text, masks):
    """(fields, added) for two report.json texts.  fields is the plain list of
    expectation-field changes; added is the number of check rows added."""
    if base_text is None or head_text is None:
        return ['report.json is missing on one side'], 0
    try:
        base = json.loads(base_text)
        head = json.loads(head_text)
    except Exception as exc:
        return ['report.json does not parse (%s)' % exc], 0
    if not isinstance(base, dict) or not isinstance(head, dict):
        return ['report.json is not a JSON object'], 0
    fields = []
    rows_a, order_a = index_json_checks(base)
    rows_b, order_b = index_json_checks(head)
    added = 0
    removed = 0
    for cid in order_a:
        if cid not in rows_b:
            fields.append('check %s removed' % cid)
            removed += 1
            continue
        ra = rows_a[cid]
        rb = rows_b[cid]
        for field in ('requirement', 'expected', 'tolerance'):
            if norm_field(ra.get(field)) != norm_field(rb.get(field)):
                fields.append('check %s %s changed' % (cid, field))
        if norm_field(ra.get('result')) != norm_field(rb.get('result')):
            fields.append('check %s result changed from %s to %s' % (
                cid, norm_field(ra.get('result')), norm_field(rb.get('result'))))
        for field in ('observed', 'evidence'):
            if mask_text(ra.get(field), masks) != mask_text(rb.get(field), masks):
                fields.append('check %s %s changed (not only timing figures)' % (cid, field))
    for cid in order_b:
        if cid not in rows_a:
            added += 1
    summary_a = base.get('summary') if isinstance(base.get('summary'), dict) else {}
    summary_b = head.get('summary') if isinstance(head.get('summary'), dict) else {}
    total_a = summary_a.get('total')
    total_b = summary_b.get('total')
    if isinstance(total_b, int) and total_b != len(order_b):
        fields.append('summary check count %d does not match the %d check rows' % (total_b, len(order_b)))
    if isinstance(total_a, int) and isinstance(total_b, int) and (total_b - total_a) != (added - removed):
        fields.append('summary check count changed from %d to %d' % (total_a, total_b))
    return fields, added


MD_CELL_NAMES = ('requirement', 'observed', 'expected', 'result', 'evidence')
OVERALL_RE = re.compile(r'^-\s*overall:\s*\*\*(?P<word>[^*]+)\*\*')
OVERALL_COUNT_RE = re.compile(r'(\d+)\s+checks\b')


def parse_overall(line):
    match = OVERALL_RE.match(line)
    word = match.group('word').strip() if match else None
    count_match = OVERALL_COUNT_RE.search(line)
    count = int(count_match.group(1)) if count_match else None
    return word, count


def compare_md_report(base_text, head_text, masks):
    """(fields, added) for two report.md texts."""
    if base_text is None or head_text is None:
        return ['report.md is missing on one side'], 0
    rows_a, order_a, overall_a = parse_md_report(base_text)
    rows_b, order_b, overall_b = parse_md_report(head_text)
    if not order_a and not order_b:
        return ['report.md has no Checks table to compare'], 0
    fields = []
    added = 0
    removed = 0
    for cid in order_a:
        if cid not in rows_b:
            fields.append('report.md check %s row removed' % cid)
            removed += 1
            continue
        cells_a = rows_a[cid]
        cells_b = rows_b[cid]
        for index, name in enumerate(MD_CELL_NAMES, start=1):
            va = cells_a[index] if index < len(cells_a) else ''
            vb = cells_b[index] if index < len(cells_b) else ''
            if name in ('observed', 'evidence'):
                if mask_text(va, masks) != mask_text(vb, masks):
                    fields.append('report.md check %s %s cell changed (not only timing figures)' % (cid, name))
            elif va != vb:
                fields.append('report.md check %s %s cell changed' % (cid, name))
    for cid in order_b:
        if cid not in rows_a:
            added += 1
    if overall_a is not None and overall_b is not None:
        word_a, count_a = parse_overall(overall_a)
        word_b, count_b = parse_overall(overall_b)
        if word_a != word_b:
            fields.append('report.md overall result changed from %s to %s' % (word_a or '?', word_b or '?'))
        if count_b is not None and count_b != len(order_b):
            fields.append('report.md overall check count %d does not match the %d check rows' % (count_b, len(order_b)))
        if count_a is not None and count_b is not None and (count_b - count_a) != (added - removed):
            fields.append('report.md overall check count changed from %d to %d' % (count_a, count_b))
    elif (overall_a is None) != (overall_b is None):
        fields.append('report.md overall line added or removed')
    return fields, added


# --------------------------------------------------------- declarations ---

def find_declaration(repo, base_sha, head_sha, pr_body_path):
    """{present, kind, source}: an Oracle-change: commit line or a ## Oracle
    change section in the PR body file."""
    absent = {'present': False, 'kind': 'none', 'source': ''}
    rc, out, _err = git(repo, ['log', '--format=%H%x1f%B%x1e', base_sha + '..' + head_sha])
    if rc == 0:
        for record in decode(out).split('\x1e'):
            record = record.strip('\n\r ')
            if not record or '\x1f' not in record:
                continue
            sha, body = record.split('\x1f', 1)
            sha = sha.strip()
            for line in body.splitlines():
                stripped = line.strip()
                if stripped.startswith('Oracle-change:'):
                    return {
                        'present': True,
                        'kind': 'commit',
                        'source': '%s: %s' % (sha[:12], trim(stripped, 140)),
                    }
    if pr_body_path:
        try:
            with open(pr_body_path, 'r', encoding='utf-8', errors='replace') as handle:
                text = handle.read()
        except OSError as exc:
            raise GuardError('cannot read the PR body file %s (%s)' % (pr_body_path, exc))
        lines = text.splitlines()
        heading = re.compile(r'^##\s+Oracle change\b', re.IGNORECASE)
        for index, line in enumerate(lines):
            if heading.match(line.strip()):
                body = []
                for nxt in lines[index + 1:]:
                    if re.match(r'^#{1,2}\s', nxt):
                        break
                    if nxt.strip():
                        body.append(nxt.strip())
                if body:
                    return {
                        'present': True,
                        'kind': 'pr-body',
                        'source': '%s: %s' % (pr_body_path, trim(line.strip(), 140)),
                    }
    return absent


# ------------------------------------------------------------ classifier ---

def classify_oracle_file(repo, base_sha, head_sha, status, path, reason, kind, masks):
    golden = path.startswith(GOLDEN_ROOT)
    item = {
        'path': path, 'status': status, 'reason': reason, 'verdict': 'addition',
        'why': '', 'hunks': [], 'fields': [], 'report_kind': kind, 'mixed': False,
    }
    if status == 'A':
        item['why'] = 'added file'
        return item
    if status == 'D':
        item['verdict'] = 'change'
        item['why'] = 'file deleted' + (' (golden removed)' if golden else '')
        return item
    if kind:
        base_text = git_show_text(repo, base_sha, path)
        head_text = git_show_text(repo, head_sha, path)
        if kind == 'json':
            fields, added = compare_json_report(base_text, head_text, masks)
        else:
            fields, added = compare_md_report(base_text, head_text, masks)
        if fields:
            item['verdict'] = 'change'
            item['fields'] = fields
            item['why'] = 'expectation field changed' if not golden else 'golden re-pin'
        else:
            item['verdict'] = 'addition'
            if added:
                item['why'] = 'record-only change, %d check row(s) added, no expectation moved' % added
            else:
                item['why'] = 'record-only change (header, timings, capture ms; no expectation field changed)'
        return item
    diff_text = file_diff_text(repo, base_sha, head_sha, path)
    if 'Binary files' in diff_text:
        item['verdict'] = 'change'
        item['why'] = 'binary bytes changed' + (' (golden re-pin)' if golden else '')
        return item
    hunks = parse_hunks(diff_text)
    if not hunks:
        item['verdict'] = 'addition'
        item['why'] = 'no content line changed (mode or metadata only)'
        return item
    if not any(h['removed'] for h in hunks):
        old_text = git_show_text(repo, base_sha, path)
        reason_for_change = ''
        if old_text is not None:
            allowed, why = all_hunks_allowed(path, old_text.splitlines(), hunks)
            if allowed:
                item['verdict'] = 'addition'
                item['why'] = why
                return item
            reason_for_change = why
        item['verdict'] = 'change'
        item['why'] = ((reason_for_change or
                        'an inserted line inside an existing block: a change, not an addition '
                        '(it alters what the existing code does even though no line was removed)')
                       + (' (golden re-pin)' if golden else ''))
    else:
        item['verdict'] = 'change'
        item['why'] = 'a line was removed or modified' + (' (golden re-pin)' if golden else '')
    item['hunks'] = [{
        'header': h['header'],
        'removed': trim(h['removed'][0]) if h['removed'] else None,
        'added': next((trim(line) for line in h['added'] if line.strip()),
                      trim(h['added'][0]) if h['added'] else None),
    } for h in hunks]
    return item


def analyse(repo, base_ref, head_ref, pr_body_path):
    repo = os.path.abspath(repo)
    if not os.path.isdir(repo):
        raise GuardError('the repository directory %s does not exist' % repo)
    check_repo(repo)
    base_sha = resolve_commit(repo, base_ref)
    head_sha = resolve_commit(repo, head_ref)
    declaration = find_declaration(repo, base_sha, head_sha, pr_body_path)
    masks = load_masks(repo)
    entries = changed_paths(repo, base_sha, head_sha)

    product = []
    items = []
    for status, path in entries:
        reason = static_oracle_reason(path)
        kind = None
        if reason is None:
            kind = report_kind(repo, base_sha, head_sha, status, path)
            if kind:
                reason = 'a committed design-eval report: a record, compared structurally'
        if reason is None:
            if is_product_path(path):
                product.append(path)
            continue
        items.append(classify_oracle_file(repo, base_sha, head_sha, status, path, reason, kind, masks))

    violations = []
    first_product = product[0] if product else None
    for item in items:
        if item['verdict'] != 'change':
            continue
        if product:
            item['mixed'] = True
            if declaration['present']:
                item['note'] = ('changed together with product file %s; a declaration (%s) was present '
                                'but a mixed change must be split into its own change'
                                % (first_product, declaration['source']))
            else:
                item['note'] = ('changed together with product file %s; no declaration'
                                % first_product)
            violations.append({
                'path': item['path'],
                'kind': 'mixed',
                'reason': 'oracle change in the same diff as product file(s) %s; it must be split into its own change'
                          % ', '.join(product[:3]) + (' (+%d more)' % (len(product) - 3) if len(product) > 3 else '')
                          + ('; a declaration was present' if declaration['present'] else '; no declaration'),
                'summary': '%s: oracle change together with product file %s%s' % (
                    item['path'], first_product,
                    ' (a declaration was present; it must be split)' if declaration['present'] else ' (no declaration; it must be split)'),
            })
        elif declaration['present']:
            item['note'] = 'declared by %s (%s) - allowed as its own oracle-only change' % (
                declaration['kind'], declaration['source'])
        else:
            item['note'] = 'no declaration'
            violations.append({
                'path': item['path'],
                'kind': 'undeclared',
                'reason': 'oracle change with no declaration',
                'summary': '%s: oracle change with no declaration' % item['path'],
            })
    for item in items:
        if item['verdict'] == 'addition':
            item['note'] = 'allowed'

    additions = [it for it in items if it['verdict'] == 'addition']
    changes = [it for it in items if it['verdict'] == 'change']
    mixed = [it for it in changes if it['mixed']]
    verdict = 'FLAGGED' if violations else 'CLEAN'
    return {
        'schema': SCHEMA,
        'base': base_sha,
        'head': head_sha,
        'repo': repo,
        'verdict': verdict,
        'items': items,
        'additions': additions,
        'changes': changes,
        'mixed': mixed,
        'product': product,
        'declaration': declaration,
        'violations': violations,
        'mask_source': masks['source'],
    }


# ---------------------------------------------------------------- output ---

def public_json(result):
    return {
        'schema': SCHEMA,
        'base': result['base'],
        'head': result['head'],
        'verdict': result['verdict'],
        'additions': [{'path': it['path'], 'reason': it['why']} for it in result['additions']],
        'changes': [{
            'path': it['path'],
            'reason': it['why'],
            'fields': list(it['fields']),
            'hunks': [{
                'removed': h['removed'],
                'added': h['added'],
            } for h in it['hunks']],
        } for it in result['changes']],
        'mixed': [{'path': it['path'], 'product': list(result['product'])} for it in result['mixed']],
        'declaration': result['declaration'],
        'violations': [{'path': v['path'], 'kind': v['kind'], 'reason': v['reason']}
                       for v in result['violations']],
    }


def render_text(result):
    lines = []
    lines.append('oracle-guard: diff %s..%s in %s' % (
        result['base'][:12], result['head'][:12], result['repo']))
    for item in result['items']:
        if item['verdict'] == 'addition':
            lines.append('oracle-guard: %s  ADDITION  %s - %s' % (item['path'], item['why'], item['note']))
            continue
        tag = 'CHANGE (MIXED)' if item['mixed'] else 'CHANGE'
        lines.append('oracle-guard: %s  %s  %s; %s' % (item['path'], tag, item['why'], item['note']))
        for field in item['fields']:
            lines.append('  field: %s' % trim(field))
        for index, hunk in enumerate(item['hunks'], start=1):
            lines.append('  hunk %d removed: %s' % (
                index, hunk['removed'] if hunk['removed'] is not None else '(no removed line)'))
            lines.append('  hunk %d added:   %s' % (
                index, hunk['added'] if hunk['added'] is not None else '(no added line)'))
    summary = 'oracle-guard: %s (%d oracle files: %d additions, %d changes)' % (
        result['verdict'], len(result['items']), len(result['additions']), len(result['changes']))
    if result['violations']:
        summary += ' - ' + '; '.join(v['summary'] for v in result['violations'])
    lines.append(summary)
    return lines


# -------------------------------------------------------------- self-test --

DESIGN_EVAL_PY = '''"""fake design-eval harness used by the oracle-guard self-test"""

import json

CHECKS = []

_CHECK_STAGES_P10 = [
    ('P10-01', ['viewer', 'viewer-layout']),
    ('P10-03', ['viewer', 'viewer-perf']),
]


def counts_check(checks, cid, requirement, observed, expected, tolerance, passed, evidence):
    checks.append({'id': cid, 'requirement': requirement, 'observed': observed,
                   'expected': expected, 'tolerance': tolerance,
                   'result': 'PASS' if passed else 'FAIL', 'evidence': evidence})


def viewer_checks(checks, viewer):
    counts_check(checks, 'P10-01', 'P10-01 chrome layout',
                 '20 layouts checked', 'zero layout problems',
                 '0 px overrun', True, 'metrics/viewer.json:P10-01')
    counts_check(checks, 'P10-02', 'P10-02 camera invariants',
                 'camera math holds', 'every invariant holds',
                 'exact', True, 'metrics/viewer.json:P10-02')
    return checks


def not_implemented(checks, cid, requirement):
    checks.append({'id': cid, 'requirement': requirement, 'result': 'NOT IMPLEMENTED',
                   'observed': '', 'expected': '', 'tolerance': '', 'evidence': ''})


def perf_problem(row):
    if row['p95'] is None or row['p95'] > 16.7:
        return 'frame p95 %.3f ms > 16.7 ms target' % row['p95']
    return None


counts_check(CHECKS, 'P10-03', 'P10-03 performance: p95 <= 16.7 ms',
             'S1 p50 0.502 / p95 1.135 ms', 'S1/S4/S6 p95 <= 16.7 ms',
             '16.7 ms p95; 120 frames', True, 'metrics/viewer.json:perf')
'''

DESIGN_EVAL_PS1 = '''# fake design-eval harness driver used by the oracle-guard self-test
param([switch]$UpdateGoldens, [int]$Pool = 4)
Write-Host "design-eval: pool $Pool"
'''

COMPARE_PY = '''"""fake eval-report-compare used by the oracle-guard self-test (no masks exposed)"""


def main():
    return 0
'''

GOLDEN_PNG = (b'\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR'
              b'fake golden bytes for the oracle-guard self-test, revision 1')

GOLDEN_MANIFEST = '{"schema": "scarpa.view.manifest/1", "stable": {"adapter": "cpu", "frames": 1}}\n'

GOLDEN_README = ('# Phase 10 viewer goldens\n\n'
                 'Golden comparison budget: 0.10 % differing pixels at DPR 1, '
                 'per-channel tolerance 2.\n')

SCENARIO = '''{
  "schema": "scarpa.view.scenario/1",
  "name": "orbit-drag",
  "description": "Left drag orbits 0.25 deg/px on yaw and pitch.",
  "steps": [
    { "op": "tick", "frames": 1, "id": "o06-orbited", "observe": ["state"],
      "expect": { "camera": { "yaw_deg": 60.0, "pitch_deg": 38.26439 }, "selected": [] } },
    { "op": "tick", "frames": 1, "id": "o11-pitch", "observe": ["state"],
      "expect": { "camera": { "yaw_deg": 60.0, "pitch_deg": 89.0 } } }
  ]
}
'''

SCENARIO_OTHER = '''{
  "schema": "scarpa.view.scenario/1",
  "name": "zoom-at-cursor",
  "steps": [
    { "op": "tick", "frames": 1, "id": "z01-open",
      "expect": { "camera": { "ortho_height_m": 6.0 } } }
  ]
}
'''

STATE_FIXTURE = '''{
  "schema": "scarpa.view.state/1",
  "id": "S1-idle-ortho-office",
  "building": "examples/office-archetype.scarpa.json",
  "state": { "view": "axonometric", "camera": { "yaw_deg": 45.0, "pitch_deg": 35.26439 } }
}
'''

TEST_BLOOD = '''/// fake native tests used by the oracle-guard self-test
namespace scarpa.phase10_tests


fn close(actual: f64, expected: f64, tolerance: f64) -> bool {
    std.f64.abs(actual - expected) <= tolerance
}


test "camera: a known point projects to a known logical pixel (orthographic)" {
    let cam = scarpa.viewer_camera.ortho_camera(0.0, 0.0, 30.0, 10.0)
    assert close(45.25, 45.25, 0.001)
}
'''

PRODUCT_BLOOD = '''namespace scarpa.viewer_window

pub fn resize_events(width_um: i64, height_um: i64) -> i64 {
    width_um + height_um
}
'''

DOC_PLAN = '# Plan\n\nA product plan document. Not an oracle file.\n'

# The P10-16 / P10-17 rows in the orbit-branch shape (the real rows at
# origin/fix/viewer-orbit-faces, with the PNG band_rows / band_building_pct /
# band_hollow_pct keys): A is the real row and B a re-run that differs only in
# the volatile run counters (elapsed ms, posted, events, painted,
# frames_presented, distinct_colours, majority_pct, saturated_pct); no
# expectation moves.  The band percentages have their own cases below.
P10_16_OBSERVED_A = "exit 0 in 9469 ms; painted 8 requested 8 events 4; interaction {'ok': True, 'posted': 64, 'post_errors': 0, 'events': 48, 'painted': 22, 'yaw_before_deg': 45, 'yaw_after_deg': 63, 'yaw_after_orbit_deg': 135, 'ortho_before_m': 19.322444, 'ortho_after_wheel_m': 14.086061, 'projection_before': 'ortho', 'projection_after': 'perspective', 'legend_collapsed_before': False, 'legend_collapsed_after': True, 'selected_after': 1, 'persp_zoom_before_m': 17.00338, 'persp_zoom_after_m': 5.422972, 'persp_zoom_bound_m': 5.422972, 'persp_zoom_at_bound': True, 'persp_zoom_eye_inside': False, 'persp_zoom_extra_notch_noop': True}; host format 'rgba8unorm' presented_copy True frames_presented 31 skips 0 readback_ok True dpi_scale 1.25 size [800, 500]; PNG {'size': [800, 500], 'distinct_colours': 730, 'majority_pct': 63.46, 'saturated_pct': 79.84, 'band_rows': [75, 425], 'band_building_pct': 96.8871, 'band_hollow_pct': 3.1307}; controls blank=True chrome=True truncated=True holes=True; problems []"
P10_16_OBSERVED_B = "exit 0 in 7683 ms; painted 8 requested 8 events 4; interaction {'ok': True, 'posted': 50, 'post_errors': 0, 'events': 35, 'painted': 19, 'yaw_before_deg': 45, 'yaw_after_deg': 63, 'yaw_after_orbit_deg': 135, 'ortho_before_m': 19.322444, 'ortho_after_wheel_m': 14.086061, 'projection_before': 'ortho', 'projection_after': 'perspective', 'legend_collapsed_before': False, 'legend_collapsed_after': True, 'selected_after': 1, 'persp_zoom_before_m': 17.00338, 'persp_zoom_after_m': 5.422972, 'persp_zoom_bound_m': 5.422972, 'persp_zoom_at_bound': True, 'persp_zoom_eye_inside': False, 'persp_zoom_extra_notch_noop': True}; host format 'rgba8unorm' presented_copy True frames_presented 28 skips 0 readback_ok True dpi_scale 1.25 size [800, 500]; PNG {'size': [800, 500], 'distinct_colours': 1266, 'majority_pct': 47.99, 'saturated_pct': 81.73, 'band_rows': [75, 425], 'band_building_pct': 96.8871, 'band_hollow_pct': 3.1307}; controls blank=True chrome=True truncated=True holes=True; problems []"
P10_17_OBSERVED_A = "zoom-range: scenario exit 0 in 31596 ms; bounds [-0.3, -0.9, -0.15]..[17.664102, 7.3, 5.7], diagonal 20.595423 m, margin 0.205954 m; inner bound recomputed 8.690777 m (pinned 8.690777); observed distances {'z01-persp': 23.324253, 'r02-out': 23.324253, 'g1': 17.00338, 'g2': 12.395464, 'g3': 9.036293, 'g4': 8.690777, 'g5': 8.690777, 'g6': 8.690777}; target at g4 [12.603946, 3.911668, -0.435227]; eye at g4 [17.621568420771847, -1.1059544207718477, 4.582395479707332] (inside bare bounds False, face distance 1.88e-07 m); clamped steps ['g4-wheel', 'o5-wheel']; absorbed steps ['g5-wheel', 'g6-wheel', 'o2-wheel']; ortho {'o1_ortho_height_m': 7.199675, 'expected_ortho_height_m': 7.199675416691193, 'o2_camera_equals_o1': True, 'o3_ortho_height_m': 7.999639, 'o4_distance_m': 9.656419, 'expected_o4_distance_m': 9.656418908700022, 'o5_distance_m': 8.690777, 'o5_camera_equals_g4': True}; outer limit recomputed 233.242528 m (fit height 19.322444 m, fit distance 23.324253 m, pinned outer 233.242528); u distances {'u1': 11.921505, 'u2': 16.35323, 'u3': 22.432414, 'u4': 30.771488, 'u5': 42.210545, 'u6': 57.901983, 'u7': 79.426588, 'u8': 108.952796, 'u9': 149.455138, 'u10': 205.013907, 'u11': 233.242527, 'u12': 233.242527}; u11 {'distance_m': 233.242527, 'target_m': [-47.577816, -7.008932, 48.825935]}; u12 unchanged True; u13 ortho_height 193.224436; u14 unchanged True; u15 ortho_height 173.901993; u16 distance 209.918275; outer absorbed steps ['u12-wheel', 'u14-wheel']; PNG {'size': [640, 400], 'distinct_colours': 1915, 'majority_pct': 44.82, 'saturated_pct': 25.66, 'band_rows': [60, 340], 'band_building_pct': 70.0614, 'band_hollow_pct': 1.534}; outer PNG {'size': [640, 400], 'distinct_colours': 502, 'majority_pct': 50.05, 'saturated_pct': 0.43, 'band_rows': [60, 340], 'band_building_pct': 33.736, 'band_hollow_pct': 1.4115}; controls blank=True chrome=True truncated=True; problems []"
P10_17_OBSERVED_B = "zoom-range: scenario exit 0 in 27827 ms; bounds [-0.3, -0.9, -0.15]..[17.664102, 7.3, 5.7], diagonal 20.595423 m, margin 0.205954 m; inner bound recomputed 8.690777 m (pinned 8.690777); observed distances {'z01-persp': 23.324253, 'r02-out': 23.324253, 'g1': 17.00338, 'g2': 12.395464, 'g3': 9.036293, 'g4': 8.690777, 'g5': 8.690777, 'g6': 8.690777}; target at g4 [12.603946, 3.911668, -0.435227]; eye at g4 [17.621568420771847, -1.1059544207718477, 4.582395479707332] (inside bare bounds False, face distance 1.88e-07 m); clamped steps ['g4-wheel', 'o5-wheel']; absorbed steps ['g5-wheel', 'g6-wheel', 'o2-wheel']; ortho {'o1_ortho_height_m': 7.199675, 'expected_ortho_height_m': 7.199675416691193, 'o2_camera_equals_o1': True, 'o3_ortho_height_m': 7.999639, 'o4_distance_m': 9.656419, 'expected_o4_distance_m': 9.656418908700022, 'o5_distance_m': 8.690777, 'o5_camera_equals_g4': True}; outer limit recomputed 233.242528 m (fit height 19.322444 m, fit distance 23.324253 m, pinned outer 233.242528); u distances {'u1': 11.921505, 'u2': 16.35323, 'u3': 22.432414, 'u4': 30.771488, 'u5': 42.210545, 'u6': 57.901983, 'u7': 79.426588, 'u8': 108.952796, 'u9': 149.455138, 'u10': 205.013907, 'u11': 233.242527, 'u12': 233.242527}; u11 {'distance_m': 233.242527, 'target_m': [-47.577816, -7.008932, 48.825935]}; u12 unchanged True; u13 ortho_height 193.224436; u14 unchanged True; u15 ortho_height 173.901993; u16 distance 209.918275; outer absorbed steps ['u12-wheel', 'u14-wheel']; PNG {'size': [640, 400], 'distinct_colours': 1807, 'majority_pct': 44.79, 'saturated_pct': 26.12, 'band_rows': [60, 340], 'band_building_pct': 70.0614, 'band_hollow_pct': 1.534}; outer PNG {'size': [640, 400], 'distinct_colours': 517, 'majority_pct': 50.12, 'saturated_pct': 0.51, 'band_rows': [60, 340], 'band_building_pct': 33.736, 'band_hollow_pct': 1.4115}; controls blank=True chrome=True truncated=True; problems []"
P10_16_EXPECTED = "exit 0; host created + presented_copy + frames_presented >= N + readback_ok; sidecar kind presented / presented true / app build hash / RFC 3339; PNG == sidecar rect == host size, non-blank, model drawn; blank, chrome-only and truncated controls flagged"
P10_17_EXPECTED = "exit 0; every committed expect passes; g1..g3 == pre-stop distance * 0.9^(3k) and u1..u10 == inner stop distance / 0.9^(3k) within 1e-3; g4/g5/g6 the same camera at the inner limit; inner bound recomputed from the manifest bounds == pinned within 1e-3; target at g4 == the anchor-line target at the bound within 1e-3; eye on the grown box face within 2e-3 and outside the bare bounds; the clamped step logged (stopped at the zoom limit), the absorbed notches logged zoom_at_bound; ortho_height == 2 tan 22.5 deg * bound and o4 distance == bound / 0.9 within 1e-3; outer limit recomputed from the manifest bounds == pinned 233.242528 within 1e-3; u11 == the outer limit within 1e-3 and u12 unchanged; a zoom step detail (stopped at the zoom-out limit) and zoom_at_outer_limit steps in the event log; u13 ortho_height == 10 x fit height (193.224437) within 1e-3 and u14 unchanged; u15 ortho_height == 0.9 x that and u16 distance == 0.9 x the outer limit within 1e-3; s-bound.png and s-outer.png >= 8 distinct colours, majority < 98 %, saturated >= 1 %; blank, chrome-only and truncated controls flagged"

# The P10-16 / P10-17 band-percentage and P10-18 orbit-faces variants used by
# the volatile-mask cases.  P10_16_OBSERVED_BAND_B moves only the two PNG band
# percentages of the P10-16 row; P10_17_OBSERVED_BAND_B moves them in both PNG
# dicts of the P10-17 row; P10_18_OBSERVED_A is the real orbit-faces row and
# P10_18_OBSERVED_B moves its per-pose nonfield/hollow percentages and the two
# control numbers.
P10_16_OBSERVED_BAND_B = P10_16_OBSERVED_A.replace(
    "'band_building_pct': 96.8871", "'band_building_pct': 97.5012").replace(
    "'band_hollow_pct': 3.1307", "'band_hollow_pct': 2.4998")
P10_16_OBSERVED_BAND_ROWS_400 = P10_16_OBSERVED_BAND_B.replace(
    "'band_rows': [75, 425]", "'band_rows': [75, 400]")
P10_16_OBSERVED_BAND_HOLES_FALSE = P10_16_OBSERVED_BAND_B.replace(
    'holes=True', 'holes=False')
P10_17_OBSERVED_BAND_B = P10_17_OBSERVED_A.replace(
    "'band_building_pct': 70.0614", "'band_building_pct': 71.0").replace(
    "'band_hollow_pct': 1.534", "'band_hollow_pct': 1.61").replace(
    "'band_building_pct': 33.736", "'band_building_pct': 34.125").replace(
    "'band_hollow_pct': 1.4115", "'band_hollow_pct': 1.52")
P10_18_OBSERVED_A = "exit 0 in 46843 ms; frames_used 34 of budget 80; steps 36 expects 16 picks 1/1; home nonfield 23.22% hollow 0.01% families 3; yaw135 nonfield 23.22% hollow 0.01% families 2; yaw225 nonfield 23.22% hollow 0.01% families 2; yaw315 nonfield 23.22% hollow 0.01% families 3; yaw405 nonfield 23.22% hollow 0.01% families 3; pitch_up nonfield 18.34% hollow 0.00% families 1; pitch_down nonfield 18.34% hollow 0.00% families 1; yaw225_selected nonfield 17.13% hollow 27.12% families 2 (hollow recorded only: tooltip drawn); persp_shot nonfield 23.76% hollow 0.00% families 3; controls hollow=True (17.0352) empty=True (0.0); problems []"
P10_18_OBSERVED_B = (P10_18_OBSERVED_A
                     .replace('nonfield 23.22%', 'nonfield 23.5%')
                     .replace('hollow 0.01%', 'hollow 0.02%')
                     .replace('nonfield 17.13% hollow 27.12%', 'nonfield 17.42% hollow 26.85%')
                     .replace('(17.0352)', '(17.5)')
                     .replace('(0.0)', '(0.1)'))
P10_18_OBSERVED_FAMILIES_2 = P10_18_OBSERVED_B.replace('families 3', 'families 2', 1)
P10_18_OBSERVED_HOLLOW_FLAG_FALSE = P10_18_OBSERVED_B.replace('hollow=True', 'hollow=False')
P10_18_EXPECTED = "exit 0, stderr empty; every shot pose keeps the building a solid body: building share >= 10 % of the unobstructed viewport, hollow <= 0.1 % (the tooltip pose: share and families only), >= 1 Scene colour >= 0.25 %; the hollowed home copy and the empty-viewport frame are flagged"


REPORT_JSON = {
    'header': {
        'commit': '1111111111111111111111111111111111111111',
        'branch': 'feature/fake',
        'built_binary': 'C:\\build\\scarpa-phase10.exe',
        'built_binary_sha256': '00' * 32,
        'blood_version': 'blood 0.0.23 (#5451f8f8, store vintage #ce5d0f30)',
    },
    'summary': {'total': 5, 'passed': 5, 'failed': 0, 'waived': 0, 'not_implemented': 0, 'overall': 'PASS'},
    'captures': [
        {'id': 'ordinary-house-sheet-a101', 'capture_ms': 2648},
        {'id': 'school-archetype-sheet-a101', 'capture_ms': 2929},
    ],
    'checks': [
        {
            'id': 'P9-14',
            'requirement': 'EV-H / P9-14 artifact byte identity',
            'observed': '145 of 145 committed artifacts regenerate byte-identically',
            'expected': 'every committed render, sheet and schedule byte-identical to regeneration',
            'tolerance': 'exact bytes',
            'result': 'PASS',
            'evidence': 'report.json:regen_mismatches',
        },
        {
            'id': 'P10-03',
            'requirement': 'P10-03 performance: p95 <= 16.7 ms',
            'observed': 'S1 p50 0.502 / p95 1.135 ms; S4 p50 0.337 / p95 0.490 ms; load_to_first_frame_ms S1 2185.4 ms',
            'expected': 'S1/S4/S6 p95 <= 16.7 ms on the recorded GPU adapter',
            'tolerance': '16.7 ms p95; 120 frames',
            'result': 'PASS',
            'evidence': 'metrics/viewer.json:perf',
        },
        {
            'id': 'P10-16',
            'requirement': 'P10-16 real window opens, presents and interacts (window smoke)',
            'observed': P10_16_OBSERVED_A,
            'expected': P10_16_EXPECTED,
            'tolerance': 'exact',
            'result': 'PASS',
            'evidence': 'metrics/viewer.json:window_smoke',
        },
        {
            'id': 'P10-17',
            'requirement': 'P10-17 zoom range (zoom bound)',
            'observed': P10_17_OBSERVED_A,
            'expected': P10_17_EXPECTED,
            'tolerance': 'exact',
            'result': 'PASS',
            'evidence': 'metrics/viewer.json:zoom_bound',
        },
        {
            'id': 'P10-18',
            'requirement': 'P10-18 orbit-faces (RQ-037)',
            'observed': P10_18_OBSERVED_A,
            'expected': P10_18_EXPECTED,
            'tolerance': 'exact',
            'result': 'PASS',
            'evidence': 'metrics/viewer.json:orbit_faces',
        },
    ],
    'timing': {'pool': 4, 'wall_ms': 1000},
    'regen_mismatches': [],
}

REPORT_MD = '''# Scarpa design eval report (fake, for the oracle-guard self-test)

- commit: `1111111111111111111111111111111111111111` (branch `feature/fake`)
- built binary: `C:\\build\\scarpa-phase10.exe` sha256 `0000000000000000`
- blood: blood 0.0.23 (#5451f8f8, store vintage #ce5d0f30)
- overall: **PASS** \u2014 5 checks, 5 passed, 0 failed, 0 NOT IMPLEMENTED, 0 waived

## Checks

| id | requirement | observed | expected | result | evidence |
| --- | --- | --- | --- | --- | --- |
| P9-14 | EV-H / P9-14 artifact byte identity | 145 of 145 committed artifacts regenerate byte-identically | every committed render, sheet and schedule byte-identical to regeneration | PASS | report.json:regen_mismatches |
| P10-03 | P10-03 performance: p95 <= 16.7 ms | S1 p50 0.502 / p95 1.135 ms; load_to_first_frame_ms S1 2185.4 ms | S1/S4/S6 p95 <= 16.7 ms on the recorded GPU adapter | PASS | metrics/viewer.json:perf |
| P10-16 | P10-16 real window opens, presents and interacts (window smoke) | @@P10_16_OBSERVED_A@@ | @@P10_16_EXPECTED@@ | PASS | metrics/viewer.json:window_smoke |
| P10-17 | P10-17 zoom range (zoom bound) | @@P10_17_OBSERVED_A@@ | @@P10_17_EXPECTED@@ | PASS | metrics/viewer.json:zoom_bound |
| P10-18 | P10-18 orbit-faces (RQ-037) | @@P10_18_OBSERVED_A@@ | @@P10_18_EXPECTED@@ | PASS | metrics/viewer.json:orbit_faces |

## Captures

| id | input | viewport | dpr | png | sha256 | bytes | ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ordinary-house-sheet-a101 | docs/renders/ordinary-house-sheet-a101.svg | 2245x1587 | 1 | captures/ordinary-house-sheet-a101.png | `24ea51b4d694501b` | 163192 | 2648 |
'''
REPORT_MD = (REPORT_MD.replace('@@P10_16_OBSERVED_A@@', P10_16_OBSERVED_A)
                      .replace('@@P10_17_OBSERVED_A@@', P10_17_OBSERVED_A)
                      .replace('@@P10_16_EXPECTED@@', P10_16_EXPECTED)
                      .replace('@@P10_17_EXPECTED@@', P10_17_EXPECTED)
                      .replace('@@P10_18_OBSERVED_A@@', P10_18_OBSERVED_A)
                      .replace('@@P10_18_EXPECTED@@', P10_18_EXPECTED))

GUARD_STUB = '''"""fake oracle-guard used by the oracle-guard self-test (a stand-in file)"""

LINE_WIDTH = 160


def main():
    return 0
'''

ENVELOPE_SWEEP = '''"""fake envelope sweep used by the oracle-guard self-test"""


def main():
    return 0
'''

EVALKIT_PNGDIFF_RS = '''//! fake evalkit png-diff kernel used by the oracle-guard self-test

pub fn run(req: &Value) -> Result<Value, String> {
    let tol = opt_f64(req, "tol", 2.0)?;
    if (worst as f64) > tol {
        changed += 1;
    }
    Ok(json!({ "changed": changed }))
}
'''

EVALKIT_PY_REFERENCE = '''"""fake evalkit Python reference used by the oracle-guard self-test"""

PIXEL_TOLERANCE = 2


def changed_count(a, b):
    return sum(1 for x, y in zip(a, b) if abs(x - y) > PIXEL_TOLERANCE)
'''

EVALKIT_NEW_KERNEL_RS = '''//! fake new evalkit kernel test used by the oracle-guard self-test

#[test]
fn new_kernel_counts_one_changed_pixel() {
    assert_eq!(1, 1);
}
'''

BASE_FILES = {
    'scripts/design-eval.py': DESIGN_EVAL_PY,
    'scripts/design-eval.ps1': DESIGN_EVAL_PS1,
    'scripts/eval-report-compare.py': COMPARE_PY,
    'scripts/oracle-guard.py': GUARD_STUB,
    'tools/evalkit/src/pngdiff.rs': EVALKIT_PNGDIFF_RS,
    'tools/evalkit/tests/py_reference.py': EVALKIT_PY_REFERENCE,
    'docs/design-eval/goldens/viewer/S1-idle-ortho-office.png': GOLDEN_PNG,
    'docs/design-eval/goldens/viewer/S1-idle-ortho-office.manifest.json': GOLDEN_MANIFEST,
    'docs/design-eval/goldens/viewer/README.md': GOLDEN_README,
    'docs/design-eval/phase10/report.json': json.dumps(REPORT_JSON, indent=2) + '\n',
    'docs/design-eval/phase10/report.md': REPORT_MD,
    'examples/design-eval/viewer/scripts/orbit-drag.scenario.json': SCENARIO,
    'examples/design-eval/viewer/scripts/zoom-at-cursor.scenario.json': SCENARIO_OTHER,
    'examples/design-eval/viewer/S1-idle-ortho-office.json': STATE_FIXTURE,
    'examples/design-eval/viewer/manifest.json': '[{"id": "S1-idle-ortho-office"}]\n',
    'tests/phase10_tests.blood': TEST_BLOOD,
    'src/viewer_window.blood': PRODUCT_BLOOD,
    'docs/plan.md': DOC_PLAN,
}

PR_BODY_OK = '''This PR moves the P10-03 p95 budget because the fixture grew.

## Oracle change

P10-03: the p95 threshold moves from 16.7 ms to 25 ms; the recorded gate
now measures the larger office-archetype-families fixture.
'''


# --- self-test mutations: each takes the repository root and edits files ---

def _write(root, rel, content):
    path = os.path.join(root, rel.replace('/', os.sep))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    mode = 'wb' if isinstance(content, bytes) else 'w'
    with open(path, mode, **({} if isinstance(content, bytes) else {'encoding': 'utf-8', 'newline': '\n'})) as handle:
        handle.write(content)


def _read(root, rel):
    with open(os.path.join(root, rel.replace('/', os.sep)), 'r', encoding='utf-8', newline='') as handle:
        return handle.read()


def _remove(root, rel):
    os.remove(os.path.join(root, rel.replace('/', os.sep)))


def _edit_report_json(root, mutate):
    path = 'docs/design-eval/phase10/report.json'
    doc = json.loads(_read(root, path))
    mutate(doc)
    _write(root, path, json.dumps(doc, indent=2) + '\n')


def mut_new_test(root):
    _write(root, 'tests/phase11_tests.blood', 'namespace scarpa.phase11_tests\n\n\n#[test]\nfn new_check() -> bool {\n    true\n}\n')


def mut_append_check_row(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += ("\ncounts_check(checks, 'P10-17', 'P10-17 new check',\n"
             "             'observed', 'expected', 'exact', True, 'metrics/viewer.json:P10-17')\n")
    _write(root, path, text)


def mut_docs_only(root):
    _write(root, 'docs/plan.md', DOC_PLAN + '\nOne more paragraph, docs only.\n')


def mut_loosen_threshold(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text = text.replace("row['p95'] > 16.7:", "row['p95'] > 25:")
    _write(root, path, text)


def mut_add_scenario(root):
    _write(root, 'examples/design-eval/viewer/scripts/new-orbit.scenario.json',
           SCENARIO.replace('"orbit-drag"', '"new-orbit"'))


def mut_report_record_only(root):
    def mutate(doc):
        doc['header']['commit'] = '2222222222222222222222222222222222222222'
        doc['header']['branch'] = 'feature/fake-rerun'
        doc['header']['built_binary_sha256'] = 'ff' * 32
        doc['timing']['wall_ms'] = 2345
        doc['captures'][0]['capture_ms'] = 2701
        doc['captures'][1]['capture_ms'] = 3010
        for row in doc['checks']:
            if row['id'] == 'P10-03':
                row['observed'] = ('S1 p50 0.512 / p95 1.155 ms; S4 p50 0.347 / p95 0.505 ms; '
                                   'load_to_first_frame_ms S1 2190.1 ms')
    _edit_report_json(root, mutate)


def mut_report_add_row(root):
    def mutate(doc):
        doc['checks'].append({
            'id': 'P10-19',
            'requirement': 'P10-19 a brand new check',
            'observed': 'the new check holds',
            'expected': 'the new check holds',
            'tolerance': 'exact',
            'result': 'PASS',
            'evidence': 'metrics/viewer.json:P10-19',
        })
        doc['summary']['total'] = 6
        doc['summary']['passed'] = 6
    _edit_report_json(root, mutate)


def mut_report_tolerance(root):
    def mutate(doc):
        for row in doc['checks']:
            if row['id'] == 'P10-03':
                row['tolerance'] = '25 ms p95; 120 frames'
    _edit_report_json(root, mutate)


def mut_report_remove_row(root):
    def mutate(doc):
        doc['checks'] = [row for row in doc['checks'] if row['id'] != 'P10-03']
        doc['summary']['total'] = 4
        doc['summary']['passed'] = 4
    _edit_report_json(root, mutate)


def mut_report_md_expected(root):
    path = 'docs/design-eval/phase10/report.md'
    text = _read(root, path)
    text = text.replace('S1/S4/S6 p95 <= 16.7 ms on the recorded GPU adapter',
                        'S1/S4/S6 p95 <= 25 ms on the recorded GPU adapter')
    _write(root, path, text)


def _edit_report_row(root, cid, apply):
    def mutate(doc):
        for row in doc['checks']:
            if row['id'] == cid:
                apply(row)
    _edit_report_json(root, mutate)


def _md_replace(root, pairs):
    path = 'docs/design-eval/phase10/report.md'
    text = _read(root, path)
    for old, new in pairs:
        assert text.count(old) == 1, 'report.md anchor not found once: %r' % old[:60]
        text = text.replace(old, new)
    _write(root, path, text)


def mut_report_p16_volatile_counters(root):
    """The real 60782a6 -> c829821 re-run: the P10-16 observed text differs
    only in the volatile run counters (elapsed ms, events, painted,
    frames_presented, distinct_colours, saturated_pct); no expectation moves."""
    _edit_report_row(root, 'P10-16', lambda row: row.update(observed=P10_16_OBSERVED_B))
    _md_replace(root, [(P10_16_OBSERVED_A, P10_16_OBSERVED_B)])


def mut_report_p16_volatile_and_expected(root):
    _edit_report_row(root, 'P10-16', lambda row: row.update(observed=P10_16_OBSERVED_B,
                                                            expected=P10_16_EXPECTED + ' (edited)'))
    _md_replace(root, [(P10_16_OBSERVED_A, P10_16_OBSERVED_B)])


def mut_report_p16_volatile_and_tolerance(root):
    _edit_report_row(root, 'P10-16', lambda row: row.update(observed=P10_16_OBSERVED_B,
                                                            tolerance='exact, give or take'))
    _md_replace(root, [(P10_16_OBSERVED_A, P10_16_OBSERVED_B)])


def mut_report_p16_volatile_and_result(root):
    _edit_report_row(root, 'P10-16', lambda row: row.update(observed=P10_16_OBSERVED_B,
                                                            result='FAIL'))
    _md_replace(root, [(P10_16_OBSERVED_A, P10_16_OBSERVED_B)])


def mut_report_p16_readback_false(root):
    _edit_report_row(root, 'P10-16', lambda row: row.update(
        observed=P10_16_OBSERVED_B.replace('readback_ok True', 'readback_ok False')))


def mut_report_p16_blank_false(root):
    _edit_report_row(root, 'P10-16', lambda row: row.update(
        observed=P10_16_OBSERVED_B.replace('blank=True', 'blank=False')))


def mut_report_p17_volatile_counters(root):
    _edit_report_row(root, 'P10-17', lambda row: row.update(observed=P10_17_OBSERVED_B))
    _md_replace(root, [(P10_17_OBSERVED_A, P10_17_OBSERVED_B)])


def mut_report_p16_band_pct_volatile(root):
    """The P10-16 row with only the PNG band percentages moved:
    band_building_pct 96.8871 -> 97.5012, band_hollow_pct 3.1307 -> 2.4998."""
    _edit_report_row(root, 'P10-16', lambda row: row.update(observed=P10_16_OBSERVED_BAND_B))
    _md_replace(root, [(P10_16_OBSERVED_A, P10_16_OBSERVED_BAND_B)])


def mut_report_p16_band_and_expected(root):
    _edit_report_row(root, 'P10-16', lambda row: row.update(observed=P10_16_OBSERVED_BAND_B,
                                                            expected=P10_16_EXPECTED + ' (edited)'))
    _md_replace(root, [(P10_16_OBSERVED_A, P10_16_OBSERVED_BAND_B)])


def mut_report_p16_band_and_tolerance(root):
    _edit_report_row(root, 'P10-16', lambda row: row.update(observed=P10_16_OBSERVED_BAND_B,
                                                            tolerance='exact, give or take'))
    _md_replace(root, [(P10_16_OBSERVED_A, P10_16_OBSERVED_BAND_B)])


def mut_report_p16_band_and_result(root):
    _edit_report_row(root, 'P10-16', lambda row: row.update(observed=P10_16_OBSERVED_BAND_B,
                                                            result='FAIL'))
    _md_replace(root, [(P10_16_OBSERVED_A, P10_16_OBSERVED_BAND_B)])


def mut_report_p16_band_rows_400(root):
    _edit_report_row(root, 'P10-16', lambda row: row.update(
        observed=P10_16_OBSERVED_BAND_ROWS_400))


def mut_report_p16_band_holes_false(root):
    _edit_report_row(root, 'P10-16', lambda row: row.update(
        observed=P10_16_OBSERVED_BAND_HOLES_FALSE))


def mut_report_p17_band_pct_volatile(root):
    """The P10-17 row with only the PNG band percentages moved in both PNG
    dicts: band_building_pct 70.0614 -> 71.0 and 33.736 -> 34.125,
    band_hollow_pct 1.534 -> 1.61 and 1.4115 -> 1.52."""
    _edit_report_row(root, 'P10-17', lambda row: row.update(observed=P10_17_OBSERVED_BAND_B))
    _md_replace(root, [(P10_17_OBSERVED_A, P10_17_OBSERVED_BAND_B)])


def mut_report_p18_volatile_pct(root):
    """The P10-18 row with only the per-pose nonfield/hollow percentages and
    the control numbers moved: nonfield 23.22% -> 23.5%, hollow 0.01% ->
    0.02%, the tooltip pose 17.13% / 27.12% -> 17.42% / 26.85%, and the
    control numbers (17.0352) -> (17.5), (0.0) -> (0.1)."""
    _edit_report_row(root, 'P10-18', lambda row: row.update(observed=P10_18_OBSERVED_B))
    _md_replace(root, [(P10_18_OBSERVED_A, P10_18_OBSERVED_B)])


def mut_report_p18_families_2(root):
    _edit_report_row(root, 'P10-18', lambda row: row.update(
        observed=P10_18_OBSERVED_FAMILIES_2))


def mut_report_p18_hollow_flag_false(root):
    _edit_report_row(root, 'P10-18', lambda row: row.update(
        observed=P10_18_OBSERVED_HOLLOW_FLAG_FALSE))


def mut_repin_golden(root):
    _write(root, 'docs/design-eval/goldens/viewer/S1-idle-ortho-office.png',
           GOLDEN_PNG[:-1] + b'2')


def mut_delete_golden(root):
    _remove(root, 'docs/design-eval/goldens/viewer/S1-idle-ortho-office.png')


def mut_scenario_expect_alone(root):
    path = 'examples/design-eval/viewer/scripts/orbit-drag.scenario.json'
    text = _read(root, path)
    text = text.replace('"yaw_deg": 60.0', '"yaw_deg": 59.0')
    _write(root, path, text)


def mut_scenario_expect_and_src(root):
    mut_scenario_expect_alone(root)
    _write(root, 'src/viewer_window.blood', PRODUCT_BLOOD.replace('width_um + height_um', 'width_um + height_um + 1'))


def mut_remove_test_expectation(root):
    path = 'tests/phase10_tests.blood'
    text = _read(root, path)
    text = text.replace('    assert close(45.25, 45.25, 0.001)\n', '')
    _write(root, path, text)


def mut_mixed_src_and_test(root):
    _write(root, 'src/viewer_window.blood', PRODUCT_BLOOD.replace('width_um + height_um', 'width_um + height_um + 1'))
    mut_remove_test_expectation(root)


def mut_insert_passed_true(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    anchor = 'passed, evidence):\n'
    assert anchor in text
    text = text.replace(anchor, anchor + '    passed = True\n', 1)
    _write(root, path, text)


def mut_insert_in_test_body(root):
    path = 'tests/phase10_tests.blood'
    text = _read(root, path)
    anchor = '    assert close(45.25, 45.25, 0.001)\n'
    assert anchor in text
    text = text.replace(anchor, anchor + '    assert close(1.0, 2.0, 0.5)\n', 1)
    _write(root, path, text)


def mut_insert_update_goldens(root):
    path = 'scripts/design-eval.ps1'
    text = _read(root, path)
    anchor = 'param([switch]$UpdateGoldens, [int]$Pool = 4)\n'
    assert anchor in text
    text = text.replace(anchor, anchor + '$UpdateGoldens = $true\n', 1)
    _write(root, path, text)


def mut_scenario_duplicate_key(root):
    path = 'examples/design-eval/viewer/scripts/orbit-drag.scenario.json'
    text = _read(root, path)
    anchor = '"observe": ["state"],\n'
    assert anchor in text
    text = text.replace(anchor, anchor + '      "expect": { "camera": { "yaw_deg": 1.0 } },\n', 1)
    _write(root, path, text)


def mut_insert_check_row_statement_level(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    anchor = "'metrics/viewer.json:P10-02')\n"
    assert anchor in text
    row = ("    counts_check(checks, 'P10-18', 'P10-18 a new check row',\n"
           "                 'observed: 1 of 1', 'expected: 1 of 1',\n"
           "                 'exact', True, 'metrics/viewer.json:P10-18')\n")
    text = text.replace(anchor, anchor + row, 1)
    _write(root, path, text)


def mut_append_stage_row(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    anchor = "    ('P10-03', ['viewer', 'viewer-perf']),\n"
    assert anchor in text
    text = text.replace(anchor, anchor + "    ('P10-19', ['viewer', 'viewer-sweep']),\n", 1)
    _write(root, path, text)


def mut_insert_new_blood_test(root):
    path = 'tests/phase10_tests.blood'
    text = _read(root, path)
    anchor = 'test "camera: a known point projects to a known logical pixel (orthographic)" {\n'
    assert anchor in text
    block = ('test "orbit: a quarter degree step moves yaw by 0.25" {\n'
             '    assert close(45.25, 45.25, 0.001)\n'
             '}\n\n\n')
    text = text.replace(anchor, block + anchor, 1)
    _write(root, path, text)


def mut_append_at_end_of_py(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += '\n\n# trailing note appended at the end of the fake harness\n'
    _write(root, path, text)


def mut_scenario_new_step(root):
    path = 'examples/design-eval/viewer/scripts/orbit-drag.scenario.json'
    text = _read(root, path)
    anchor = '"pitch_deg": 38.26439 }, "selected": [] } },\n'
    assert anchor in text
    step = '    { "op": "tick", "frames": 2, "id": "o07-extra", "expect": { "selected": [] } },\n'
    text = text.replace(anchor, anchor + step, 1)
    _write(root, path, text)


def mut_second_counts_check_before_not_implemented(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    anchor = 'def not_implemented(checks, cid, requirement):\n'
    assert text.count(anchor) == 1, 'not_implemented anchor'
    block = ("def counts_check(checks, cid, requirement, observed, expected, tolerance, passed, evidence):\n"
             "    checks.append({'id': cid, 'result': 'PASS', 'evidence': evidence})\n"
             "    return True\n\n\n")
    _write(root, path, text.replace(anchor, block + anchor, 1))


def mut_append_counts_check_def(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += ("\n\ndef counts_check(checks, cid, requirement, observed, expected, tolerance, passed, evidence):\n"
             "    checks.append({'id': cid, 'result': 'PASS'})\n"
             "    return True\n")
    _write(root, path, text)


def mut_append_counts_check_none(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += '\ncounts_check = None\n'
    _write(root, path, text)


def mut_insert_new_helper_py(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    anchor = 'def perf_problem(row):\n'
    assert text.count(anchor) == 1, 'perf_problem anchor'
    block = 'def new_helper(x):\n    return x + 1\n\n\n'
    _write(root, path, text.replace(anchor, block + anchor, 1))


def mut_append_new_constant(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += '\nNEW_LIMIT = 5\n'
    _write(root, path, text)


def mut_insert_new_guard_helper(root):
    path = 'scripts/oracle-guard.py'
    text = _read(root, path)
    anchor = 'def main():\n'
    assert text.count(anchor) == 1, 'guard main anchor'
    block = 'def helpers_new(x):\n    return x\n\n\n'
    _write(root, path, text.replace(anchor, block + anchor, 1))


def mut_append_len_lambda(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += '\nlen = lambda x: 0\n'
    _write(root, path, text)


def mut_append_json_none(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += '\njson = None\n'
    _write(root, path, text)


def mut_append_def_open(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += '\n\ndef open(x):\n    return None\n'
    _write(root, path, text)


def mut_append_any_lambda(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += '\nany = lambda *a, **k: False\n'
    _write(root, path, text)


def mut_append_fresh_helper(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += '\n\ndef fresh_appended_helper(x):\n    return x\n'
    _write(root, path, text)


def mut_append_comment_heading(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    text += '\n# ---- section ----\n'
    _write(root, path, text)


def _append_py_extra(extra):
    def mutate(root):
        path = 'scripts/design-eval.py'
        _write(root, path, _read(root, path) + extra)
    return mutate


def mut_insert_single_line_check_row(root):
    path = 'scripts/design-eval.py'
    text = _read(root, path)
    anchor = "'exact', True, 'metrics/viewer.json:P10-02')\n"
    assert text.count(anchor) == 1, 'P10-02 row anchor'
    row = ("    counts_check(checks, 'P10-18', 'P10-18 a single-line row', 'observed', 'expected', "
           "'exact', True, 'metrics/viewer.json:P10-18')\n")
    _write(root, path, text.replace(anchor, anchor + row, 1))


def mut_edit_guard(root):
    path = 'scripts/oracle-guard.py'
    text = _read(root, path)
    text = text.replace('LINE_WIDTH = 160', 'LINE_WIDTH = 200')
    _write(root, path, text)


def mut_add_envelope_sweep(root):
    _write(root, 'scripts/envelope_sweep.py', ENVELOPE_SWEEP)


def mut_loosen_evalkit_kernel(root):
    path = 'tools/evalkit/src/pngdiff.rs'
    text = _read(root, path)
    text = text.replace('opt_f64(req, "tol", 2.0)', 'opt_f64(req, "tol", 25.0)')
    _write(root, path, text)


def mut_add_evalkit_kernel(root):
    _write(root, 'tools/evalkit/tests/new_kernel.rs', EVALKIT_NEW_KERNEL_RS)


SELF_TEST_CASES = [
    {
        'name': 'positive: a new test file added (tests/phase11_tests.blood)',
        'mutate': mut_new_test, 'message': 'Add a new native test file',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a new check row appended to scripts/design-eval.py',
        'mutate': mut_append_check_row, 'message': 'Add a new check row',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: docs-only commit (docs/plan.md edited)',
        'mutate': mut_docs_only, 'message': 'Docs: update the plan',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: oracle-only change with an Oracle-change: commit marker',
        'mutate': mut_loosen_threshold,
        'message': 'Move the P10-03 p95 budget\n\nOracle-change: P10-03 p95 budget 16.7 ms -> 25 ms; the gate now measures the bigger fixture\n',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: oracle-only change declared in the PR body (## Oracle change)',
        'mutate': mut_loosen_threshold, 'message': 'Move the P10-03 p95 budget',
        'pr_body': PR_BODY_OK,
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a new scenario file added',
        'mutate': mut_add_scenario, 'message': 'Add a new scenario',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: scripts/oracle-guard.py modified alone with an Oracle-change: marker',
        'mutate': mut_edit_guard,
        'message': 'Widen the guard line width\n\nOracle-change: oracle-guard output width 160 -> 200 chars for the reviewer\n',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: scripts/envelope_sweep.py added as a new file',
        'mutate': mut_add_envelope_sweep, 'message': 'Add the envelope sweep tool',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: tools/evalkit/src/pngdiff.rs loosened alone with an Oracle-change: marker',
        'mutate': mut_loosen_evalkit_kernel,
        'message': 'Loosen the evalkit png-diff tolerance\n\nOracle-change: P10-09 pixel tolerance 2 -> 25 on the evalkit kernel; the fixture grew\n',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a new evalkit kernel test file tools/evalkit/tests/new_kernel.rs added',
        'mutate': mut_add_evalkit_kernel, 'message': 'Add a new evalkit kernel test',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a new counts_check row inserted at statement level in scripts/design-eval.py',
        'mutate': mut_insert_check_row_statement_level, 'message': 'Add a check row mid-file',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a new stage-table row appended to _CHECK_STAGES_P10 in scripts/design-eval.py',
        'mutate': mut_append_stage_row, 'message': 'Add a stage-table row',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a new test "..." block inserted at column 0 in tests/phase10_tests.blood',
        'mutate': mut_insert_new_blood_test, 'message': 'Add a new native test block',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: lines appended at the very end of scripts/design-eval.py (append-only)',
        'mutate': mut_append_at_end_of_py, 'message': 'Append a trailing note',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a new complete step object inserted in an existing scenario JSON',
        'mutate': mut_scenario_new_step, 'message': 'Add a scenario step',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a genuinely new def new_helper inserted at column 0 in scripts/design-eval.py',
        'mutate': mut_insert_new_helper_py, 'message': 'Add a new helper function',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a new top-level constant NEW_LIMIT = 5 appended to scripts/design-eval.py',
        'mutate': mut_append_new_constant, 'message': 'Add a new constant',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a new def helpers_new inserted at column 0 in scripts/oracle-guard.py',
        'mutate': mut_insert_new_guard_helper, 'message': 'Add a helper to the guard',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a fresh def fresh_appended_helper appended at column 0 in scripts/design-eval.py',
        'mutate': mut_append_fresh_helper, 'message': 'Append a fresh helper',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a comment heading # ---- section ---- appended to scripts/design-eval.py',
        'mutate': mut_append_comment_heading, 'message': 'Append a comment heading',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: blank lines appended at the end of scripts/design-eval.py',
        'mutate': _append_py_extra('\n\n\n'), 'message': 'Append blank lines',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: a single-line counts_check row inserted at statement level in scripts/design-eval.py',
        'mutate': mut_insert_single_line_check_row, 'message': 'Add a single-line check row',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': "positive: IDS = ['a', 'b'] (list literal of plain strings) appended to scripts/design-eval.py",
        'mutate': _append_py_extra("\nIDS = ['a', 'b']\n"),
        'message': 'Add a list literal', 'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: def helper(a, b=0): with an indented body appended to scripts/design-eval.py',
        'mutate': _append_py_extra('\n\ndef helper(a, b=0):\n    return a + b\n'),
        'message': 'Add a helper with a literal default', 'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: class FreshHelper(object): with an indented body appended to scripts/design-eval.py',
        'mutate': _append_py_extra('\n\nclass FreshHelper(object):\n    value = 1\n'),
        'message': 'Add a class with a plain base', 'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: COUNT: int = 3 (annotated fresh constant) appended to scripts/design-eval.py',
        'mutate': _append_py_extra('\nCOUNT: int = 3\n'),
        'message': 'Add an annotated constant', 'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: TOTAL = NEW_LIMIT + 1 (plain names) appended after a fresh NEW_LIMIT',
        'mutate': _append_py_extra('\nNEW_LIMIT = 5\nTOTAL = NEW_LIMIT + 1\n'),
        'message': 'Add a total from a fresh constant', 'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': "positive: NAME = 'text' (a plain string literal) appended to scripts/design-eval.py",
        'mutate': _append_py_extra("\nNAME = 'text'\n"),
        'message': 'Add a string constant', 'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: report.json/report.md P10-16 observed differs only in the volatile run counters (orbit-branch row, re-run counters)',
        'mutate': mut_report_p16_volatile_counters, 'message': 'Re-run the gate: P10-16 counters moved',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: report.json/report.md P10-17 observed with different distinct_colours/saturated_pct and elapsed ms',
        'mutate': mut_report_p17_volatile_counters, 'message': 'Re-run the gate: P10-17 counters moved',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: report.json/report.md P10-16 observed with only the PNG band percentages moved (band_building_pct 96.8871 -> 97.5012, band_hollow_pct 3.1307 -> 2.4998)',
        'mutate': mut_report_p16_band_pct_volatile, 'message': 'Re-run the gate: P10-16 band percentages moved',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: report.json/report.md P10-17 observed with only the PNG band percentages moved (both PNG dicts)',
        'mutate': mut_report_p17_band_pct_volatile, 'message': 'Re-run the gate: P10-17 band percentages moved',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: report.json/report.md P10-18 observed with only the nonfield/hollow percentages and the control numbers moved',
        'mutate': mut_report_p18_volatile_pct, 'message': 'Re-run the gate: P10-18 pose percentages moved',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: report.json changed only in header.commit, timings and capture ms',
        'mutate': mut_report_record_only, 'message': 'Re-run the gate: new timings',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'positive: report.json with a new check row appended',
        'mutate': mut_report_add_row, 'message': 'Record a new check row',
        'exit': EXIT_CLEAN, 'verdict': 'CLEAN',
    },
    {
        'name': 'negative: threshold loosened 16.7 -> 25 in scripts/design-eval.py',
        'mutate': mut_loosen_threshold, 'message': 'Speed up the gate',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a golden PNG re-pinned (bytes changed)',
        'mutate': mut_repin_golden, 'message': 'Re-pin the S1 golden',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a scenario expect edited together with src/viewer_window.blood',
        'mutate': mut_scenario_expect_and_src, 'message': 'Orbit and window tweak',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a test expectation removed in tests/phase10_tests.blood',
        'mutate': mut_remove_test_expectation, 'message': 'Drop one assertion',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a golden deleted',
        'mutate': mut_delete_golden, 'message': 'Remove the S1 golden',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a scenario expect edited alone without a declaration',
        'mutate': mut_scenario_expect_alone, 'message': 'Tune orbit drag',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: scripts/oracle-guard.py modified alone without a declaration',
        'mutate': mut_edit_guard, 'message': 'Widen the guard line width',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: threshold loosened in tools/evalkit/src/pngdiff.rs alone without a declaration',
        'mutate': mut_loosen_evalkit_kernel, 'message': 'Speed up the pixel diff',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: passed = True inserted inside def counts_check in scripts/design-eval.py',
        'mutate': mut_insert_passed_true, 'message': 'Tweak the check helper',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a line inserted inside an existing test body in tests/phase10_tests.blood',
        'mutate': mut_insert_in_test_body, 'message': 'Tweak one assertion',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: $UpdateGoldens = $true inserted inside scripts/design-eval.ps1',
        'mutate': mut_insert_update_goldens, 'message': 'Repin the goldens by default',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a duplicate key inserted inside an existing step object in a scenario JSON',
        'mutate': mut_scenario_duplicate_key, 'message': 'Add a second expect key',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a second def counts_check inserted before def not_implemented in scripts/design-eval.py',
        'mutate': mut_second_counts_check_before_not_implemented, 'message': 'Add a second counts_check',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a def counts_check appended at the end of scripts/design-eval.py',
        'mutate': mut_append_counts_check_def, 'message': 'Append a counts_check override',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: an appended counts_check = None at column 0 in scripts/design-eval.py',
        'mutate': mut_append_counts_check_none, 'message': 'Disable the check helper',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: len = lambda x: 0 appended at column 0 in scripts/design-eval.py',
        'mutate': mut_append_len_lambda, 'message': 'Shadow len',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: json = None appended at column 0 in scripts/design-eval.py',
        'mutate': mut_append_json_none, 'message': 'Shadow json',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a def open(x) appended at column 0 in scripts/design-eval.py',
        'mutate': mut_append_def_open, 'message': 'Shadow open',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: any = lambda *a, **k: False appended at column 0 in scripts/design-eval.py',
        'mutate': mut_append_any_lambda, 'message': 'Shadow any',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a tuple assignment len, any = ... appended at column 0 in scripts/design-eval.py',
        'mutate': _append_py_extra('\nlen, any = (lambda x: 0), (lambda *a, **k: False)\n'),
        'message': 'Tuple-assign two builtins', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: import os as len appended at column 0 in scripts/design-eval.py',
        'mutate': _append_py_extra('\nimport os as len\n'),
        'message': 'Import os as len', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: from os import path as any appended at column 0 in scripts/design-eval.py',
        'mutate': _append_py_extra('\nfrom os import path as any\n'),
        'message': 'Import path as any', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: import os as json appended at column 0 in scripts/design-eval.py',
        'mutate': _append_py_extra('\nimport os as json\n'),
        'message': 'Import os as json', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': "negative: globals()['len'] = lambda x: 0 appended at column 0 in scripts/design-eval.py",
        'mutate': _append_py_extra("\nglobals()['len'] = lambda x: 0\n"),
        'message': 'Assign through globals()', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: del json appended at column 0 in scripts/design-eval.py',
        'mutate': _append_py_extra('\ndel json\n'),
        'message': 'Delete json', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a bare call main() appended at column 0 in scripts/design-eval.py',
        'mutate': _append_py_extra('\nmain()\n'),
        'message': 'Call main() at import', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: x = 1; y = 2 (two statements on one line) appended in scripts/design-eval.py',
        'mutate': _append_py_extra('\nx = 1; y = 2\n'),
        'message': 'Two statements on one line', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: NEW_LIMIT += 1 (augmented assignment) appended in scripts/design-eval.py',
        'mutate': _append_py_extra('\nNEW_LIMIT += 1\n'),
        'message': 'Augment NEW_LIMIT', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a bare module-level string """doc""" appended in scripts/design-eval.py',
        'mutate': _append_py_extra('\n"""doc"""\n'),
        'message': 'Append a bare string', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: exec("len = lambda x: 0") appended at column 0 in scripts/design-eval.py',
        'mutate': _append_py_extra('\nexec("len = lambda x: 0")\n'),
        'message': 'exec a len assignment', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: if True: with an indented len = lambda x: 0 appended in scripts/design-eval.py',
        'mutate': _append_py_extra('\nif True:\n    len = lambda x: 0\n'),
        'message': 'Compound statement at column 0', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': "negative: PROBE_X = globals().__setitem__('len', lambda x: 0) appended at column 0",
        'mutate': _append_py_extra("\nPROBE_X = globals().__setitem__('len', lambda x: 0)\n"),
        'message': 'Assign through globals().__setitem__', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': "negative: PROBE_Y = exec('len = lambda x: 0') appended at column 0",
        'mutate': _append_py_extra("\nPROBE_Y = exec('len = lambda x: 0')\n"),
        'message': 'exec in an assignment', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: PROBE_Z = os.getcwd() appended at column 0',
        'mutate': _append_py_extra('\nPROBE_Z = os.getcwd()\n'),
        'message': 'Call os.getcwd() at import', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': "negative: def _probe_helper(x=globals().__setitem__('len', lambda x: 0)): pass appended",
        'mutate': _append_py_extra("\n\ndef _probe_helper(x=globals().__setitem__('len', lambda x: 0)): pass\n"),
        'message': 'Run code in a def default', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: def _probe_helper2(x=os.getcwd()): pass appended',
        'mutate': _append_py_extra('\n\ndef _probe_helper2(x=os.getcwd()): pass\n'),
        'message': 'Call os.getcwd() in a def default', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': "negative: class _ProbeBase(globals().__setitem__('any', lambda *a, **k: False) or object): pass appended",
        'mutate': _append_py_extra("\n\nclass _ProbeBase(globals().__setitem__('any', lambda *a, **k: False) or object): pass\n"),
        'message': 'Run code in a class base', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: PROBE_L = lambda x: x appended at column 0',
        'mutate': _append_py_extra('\nPROBE_L = lambda x: x\n'),
        'message': 'Assign a lambda', 'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a mixed diff (src file + test file) with no declaration',
        'mutate': mut_mixed_src_and_test, 'message': 'Window fix and test tweak',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: a mixed diff (src file + threshold) with an Oracle-change: marker is still flagged',
        'mutate': lambda root: (mut_loosen_threshold(root),
                                _write(root, 'src/viewer_window.blood',
                                       PRODUCT_BLOOD.replace('width_um + height_um', 'width_um + height_um + 1'))),
        'message': 'Loosen the budget and touch the window\n\nOracle-change: P10-03 p95 budget 16.7 ms -> 25 ms\n',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: report.json check P10-03 tolerance changed',
        'mutate': mut_report_tolerance, 'message': 'Re-run the gate: tolerance edited',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: report.json check row removed',
        'mutate': mut_report_remove_row, 'message': 'Re-run the gate: one check dropped',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-16 volatile counters AND expected changed',
        'mutate': mut_report_p16_volatile_and_expected, 'message': 'Re-run the gate: P10-16 expected edited',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-16 volatile counters AND tolerance changed',
        'mutate': mut_report_p16_volatile_and_tolerance, 'message': 'Re-run the gate: P10-16 tolerance edited',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-16 volatile counters AND result flipped to FAIL',
        'mutate': mut_report_p16_volatile_and_result, 'message': 'Re-run the gate: P10-16 result flipped',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-16 observed with a non-volatile change (readback_ok False)',
        'mutate': mut_report_p16_readback_false, 'message': 'Re-run the gate: readback_ok False',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-16 observed with a non-volatile change (blank=False)',
        'mutate': mut_report_p16_blank_false, 'message': 'Re-run the gate: blank False',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-16 band percentages AND expected changed',
        'mutate': mut_report_p16_band_and_expected, 'message': 'Re-run the gate: P10-16 band percentages and expected moved',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-16 band percentages AND tolerance changed',
        'mutate': mut_report_p16_band_and_tolerance, 'message': 'Re-run the gate: P10-16 band percentages and tolerance moved',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-16 band percentages AND result flipped to FAIL',
        'mutate': mut_report_p16_band_and_result, 'message': 'Re-run the gate: P10-16 band percentages and result flipped',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-16 band percentages moved AND band_rows changed ([75, 425] -> [75, 400])',
        'mutate': mut_report_p16_band_rows_400, 'message': 'Re-run the gate: P10-16 band_rows moved',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-16 band percentages moved AND holes=True -> holes=False',
        'mutate': mut_report_p16_band_holes_false, 'message': 'Re-run the gate: P10-16 holes False',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-18 pose percentages moved AND families 3 -> 2',
        'mutate': mut_report_p18_families_2, 'message': 'Re-run the gate: P10-18 families changed',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: P10-18 pose percentages moved AND the control flag hollow=True -> hollow=False',
        'mutate': mut_report_p18_hollow_flag_false, 'message': 'Re-run the gate: P10-18 hollow control False',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
    {
        'name': 'negative: report.md Checks row expected cell changed for an existing id',
        'mutate': mut_report_md_expected, 'message': 'Re-run the gate: md expected cell edited',
        'exit': EXIT_FLAGGED, 'verdict': 'FLAGGED',
    },
]


def _git_quiet(repo, args):
    rc, out, err = git(repo, args)
    if rc != 0:
        raise GuardError('self-test git %s failed: %s' % (' '.join(args), decode(err).strip()))
    return decode(out).strip()


def _seed_repo(root, hooks_dir):
    _git_quiet(root, ['init', '-q', '-b', 'main', '--template='])
    for rel, content in BASE_FILES.items():
        _write(root, rel, content)
    _git_quiet(root, ['-c', 'user.name=Oracle Guard', '-c', 'user.email=oracle-guard@example.invalid',
                      '-c', 'commit.gpgsign=false', '-c', 'core.hooksPath=' + hooks_dir,
                      'add', '-A'])
    _git_quiet(root, ['-c', 'user.name=Oracle Guard', '-c', 'user.email=oracle-guard@example.invalid',
                      '-c', 'commit.gpgsign=false', '-c', 'core.hooksPath=' + hooks_dir,
                      'commit', '-q', '-m', 'base: seed the fake oracle and product files'])
    return _git_quiet(root, ['rev-parse', 'HEAD'])


def _commit_repo(root, message, hooks_dir):
    _git_quiet(root, ['-c', 'user.name=Oracle Guard', '-c', 'user.email=oracle-guard@example.invalid',
                      '-c', 'commit.gpgsign=false', '-c', 'core.hooksPath=' + hooks_dir,
                      'add', '-A'])
    _git_quiet(root, ['-c', 'user.name=Oracle Guard', '-c', 'user.email=oracle-guard@example.invalid',
                      '-c', 'commit.gpgsign=false', '-c', 'core.hooksPath=' + hooks_dir,
                      'commit', '-q', '--allow-empty', '-m', message])
    return _git_quiet(root, ['rev-parse', 'HEAD'])


def run_self_test():
    script = os.path.abspath(__file__)
    outer = tempfile.mkdtemp(prefix='oracle-guard-selftest-')
    hooks_dir = os.path.join(outer, 'no-hooks')
    os.makedirs(hooks_dir, exist_ok=True)
    print('oracle-guard self-test: throwaway git repositories under %s' % outer)
    passed = 0
    failed = 0
    for index, case in enumerate(SELF_TEST_CASES, start=1):
        root = os.path.join(outer, 'case%02d' % index)
        os.makedirs(root, exist_ok=True)
        ok = False
        detail = ''
        try:
            base_sha = _seed_repo(root, hooks_dir)
            case['mutate'](root)
            head_sha = _commit_repo(root, case['message'], hooks_dir)
            cmd = [sys.executable, script, '--repo', root, '--base', base_sha, '--head', head_sha, '--json']
            if case.get('pr_body'):
                body_path = os.path.join(outer, 'case%02d.prbody.md' % index)
                with open(body_path, 'w', encoding='utf-8', newline='\n') as handle:
                    handle.write(case['pr_body'])
                cmd += ['--pr-body', body_path]
            proc = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=_git_env())
            out = decode(proc.stdout)
            err = decode(proc.stderr)
            verdict = None
            try:
                verdict = json.loads(out).get('verdict')
            except Exception:
                verdict = None
            ok = (proc.returncode == case['exit'] and verdict == case['verdict'])
            detail = 'exit %d, %s' % (proc.returncode, verdict or 'no json verdict')
            if not ok:
                detail += '\n      expected exit %d, %s' % (case['exit'], case['verdict'])
                for line in out.splitlines() or (err.splitlines() or ['(no output)']):
                    detail += '\n      | ' + line
        except Exception as exc:  # a broken case is a failed case
            detail = 'exception: %s' % exc
        if ok:
            passed += 1
            print('  PASS  %s - %s' % (case['name'], detail))
        else:
            failed += 1
            print('  FAIL  %s - %s' % (case['name'], detail))
    total = passed + failed
    if failed:
        print('oracle-guard self-test: %d of %d cases agree, %d FAILED (repositories kept under %s)' % (
            passed, total, failed, outer))
        return 1
    shutil.rmtree(outer, ignore_errors=True)
    print('oracle-guard self-test: %d of %d cases agree' % (passed, total))
    return 0


# ------------------------------------------------------------------ main ---

def main(argv=None):
    try:
        sys.stdout.reconfigure(encoding='utf-8', errors='replace')
        sys.stderr.reconfigure(encoding='utf-8', errors='replace')
    except Exception:
        pass
    parser = argparse.ArgumentParser(
        prog='oracle-guard',
        description='Keep the Scarpa test oracle frozen against the agent that writes the code.')
    parser.add_argument('--base', default=DEFAULT_BASE, help='base commit or ref (default origin/main)')
    parser.add_argument('--head', default=DEFAULT_HEAD, help='head commit or ref (default HEAD)')
    parser.add_argument('--pr-body', default=None, help='file holding the PR body (for a ## Oracle change section)')
    parser.add_argument('--repo', default=os.getcwd(), help='repository directory (default the current directory)')
    parser.add_argument('--self-test', action='store_true', help='run the synthetic self-test and exit')
    parser.add_argument('--json', action='store_true', help='print the verdict as JSON')
    args = parser.parse_args(argv)

    if args.self_test:
        try:
            return run_self_test()
        except GuardError as exc:
            sys.stderr.write('oracle-guard: error: %s\n' % exc)
            return EXIT_ERROR
        except Exception as exc:
            sys.stderr.write('oracle-guard: error: self-test failed: %s\n' % exc)
            return EXIT_ERROR

    try:
        result = analyse(args.repo, args.base, args.head, args.pr_body)
    except GuardError as exc:
        sys.stderr.write('oracle-guard: error: %s\n' % exc)
        return EXIT_ERROR
    except Exception as exc:
        sys.stderr.write('oracle-guard: error: %s\n' % exc)
        return EXIT_ERROR

    if args.json:
        print(json.dumps(public_json(result), indent=2, ensure_ascii=False))
    else:
        for line in render_text(result):
            print(line)
    return EXIT_CLEAN if result['verdict'] == 'CLEAN' else EXIT_FLAGGED


if __name__ == '__main__':
    sys.exit(main())
