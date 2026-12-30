"""Equality proof comparator for the design-eval harness (RQ-182).

Compares two design-eval report.json files (and the sibling report.md files)
deeply and masks ONLY declared timing fields and timing figures inside the
`observed` and `evidence` strings of check rows. Everything else is compared
literally: every check id, requirement, expected, tolerance, result, evidence
path, and every non-timing number (counts, pcts, pixels, texts, boxes,
sample counts).

    python scripts/eval-report-compare.py A/report.json B/report.json
        [--label-a reference] [--label-b native] [--no-md]
        [--ignore-header] [--ignore-rq171-artefact-met]
        [--self-test [SEED]]

Masked JSON keys (declared list; matched at any depth):

    ms, capture_ms, capture_wall_ms, frame_times_ms,
    frame_time_p50_ms, frame_time_p95_ms, frame_time_p99_ms, frame_time_max_ms,
    load_to_first_frame_ms, frame_p50_ms, frame_p95_ms, frame_max_ms,
    first_frame_ms, mesh_build_ms, timings_ms, value_ms,
    b1_cold_first_frame_p50_ms, b1_cold_first_frame_p95_ms,
    b1_steady_state_p50_ms, b1_steady_state_p95_ms,
    pick_latency_p50_ms, pick_latency_p95_ms, pick_latency_max_ms,
    timing, wall, wall_ms, p50, p95, p99 (the bare keys of the viewer perf rows)

NOT masked (compared exactly), although they sit beside timings:

- the `met` booleans and `value` counts of /viewer/artefacts/RQ-171/measured
  (`value_ms` / `load_to_first_frame_ms` inside it are timing and masked).
  RQ-171 is a recorded artefact, not an asserted check row: its `met` is
  derived from a timing measurement on a shared host, so a flip in the default
  comparison is reported as a non-timing difference (the truth). Pass
  --ignore-rq171-artefact-met to mask ONLY those `met` booleans.
- `pick_latency_frames_max` (a frame-count budget, not milliseconds).
- the check-row fields id, requirement, expected, tolerance and result —
  never string-masked, in report.json and in report.md check rows.

Masked timing figures inside strings — ONLY a check row's `observed` and
`evidence` fields, and the report.md timing columns / rows:

    <number> ms                     -> <T> ms          (p50 0.516 ms, 2546.0 ms)
    p50|p95|p99 <number>            -> p50|p95|p99 <T> (p50 0.516 / p95 0.826 ms)
    'ms': <number>                  -> 'ms': <T>       (P10-15 smoke runs)
    latency <number> frame(s) max   -> latency <T> frame(s) max
    the `ms` column of the report.md Captures table
    the p50/p95/p99/load_to_first_frame_ms/capture_ms columns of the report.md
    Performance table
    the number in "total capture wall ms (two full runs) N" (report.md)

Options (both default off; neither ever masks a check field):

    --ignore-header   masks ONLY the run metadata header.commit, branch,
                      built_binary, built_binary_sha256 and blood_version (in
                      report.json and in the report.md '- commit:', '- built
                      binary:' and '- blood:' header lines). For comparing runs
                      made at different commits; every other header field and
                      everything else stays literal.
    --ignore-rq171-artefact-met   masks only the `met` booleans under
                      /viewer/artefacts/RQ-171/measured/<name>/met; their
                      timing values are masked as timing either way and the
                      `value` counts are still compared exactly.

Exit code 0 when the two reports are equal after masking, 1 on any non-timing
difference, 2 on a usage/read error.
"""
import argparse
import json
import os
import re
import sys

MASK_KEYS = {
    'ms', 'capture_ms', 'capture_wall_ms', 'frame_times_ms',
    'frame_time_p50_ms', 'frame_time_p95_ms', 'frame_time_p99_ms', 'frame_time_max_ms',
    'load_to_first_frame_ms', 'frame_p50_ms', 'frame_p95_ms', 'frame_max_ms',
    'first_frame_ms', 'mesh_build_ms', 'timings_ms', 'value_ms',
    'b1_cold_first_frame_p50_ms', 'b1_cold_first_frame_p95_ms',
    'b1_steady_state_p50_ms', 'b1_steady_state_p95_ms',
    # pick latency in milliseconds (pick_latency_frames_max is a frame-count
    # budget and is compared exactly)
    'pick_latency_p50_ms', 'pick_latency_p95_ms', 'pick_latency_max_ms',
    'timing', 'wall', 'wall_ms',
    # the perf summary rows repeat the p95 under its bare name
    'p50', 'p95', 'p99',
}

NUM = r'-?\d+(?:\.\d+)?'
STRING_MASKS = [
    (re.compile(r"('ms':\s*)" + NUM), r'\1<T>'),
    (re.compile(r'(\b(?:p50|p95|p99)\b\s*(?:[:=]|<=|>=|<|>)?\s*)' + NUM), r'\1<T>'),
    (re.compile(r'(' + NUM + r')(\s*ms\b)'), r'<T>\2'),
    (re.compile(r'(latency\s+)' + NUM + r'(\s*frame\(s\)\s*max)'), r'\1<T>\2'),
    (re.compile(r'(\(two full runs\)\s*)' + NUM), r'\1<T>'),
]

# Check-row fields whose string values get the timing-figure masks. Every
# other check field (id, requirement, expected, tolerance, result) is compared
# literally and is never masked.
CHECK_STRING_MASK_FIELDS = ('observed', 'evidence')

# Option-controlled masks (default off).
IGNORE_HEADER = False
IGNORE_RQ171_ARTEFACT_MET = False
HEADER_IGNORED = ('commit', 'branch', 'built_binary', 'built_binary_sha256', 'blood_version')
HEADER_IGNORED_PATHS = {'/header/' + k for k in HEADER_IGNORED}
OPTION_MASKED = []


def masked_key(key):
    return key in MASK_KEYS


def option_masked(path, key):
    """True when --ignore-header / --ignore-rq171-artefact-met masks this
    exact field (and nothing else)."""
    if IGNORE_HEADER and path in HEADER_IGNORED_PATHS:
        return True
    if IGNORE_RQ171_ARTEFACT_MET and key == 'met' and path.startswith('/viewer/artefacts/RQ-171/measured/'):
        return True
    return False


def mask_string(s):
    """Replace timing figures inside a string; returns (masked, changed)."""
    out = s
    for pat, rep in STRING_MASKS:
        out = pat.sub(rep, out)
    return out, out != s


# The two runs are told apart by their --out directory (out_ref / out_nat);
# absolute paths inside a report under its own out dir are the same artefact
# path, so each side's out root is normalized to <OUT> before comparing.
# The root comes from the report's own paths (a `<out>\viewer\...` string) so
# a copied report (e.g. under docs/design-eval/harness-speed/) still compares
# equal to its partner; the report's directory is the fallback.
OUT_ROOTS = ['', '']
_OUT_PATH_RE = re.compile(r'^(.*?)\\viewer\\(?:grey|linework-card|run1|run2|perf|parity|control|cli)\\')


def derive_out_root(report, report_path):
    found = []

    def scan(o):
        if isinstance(o, dict):
            for v in o.values():
                scan(v)
        elif isinstance(o, list):
            for v in o:
                scan(v)
        elif isinstance(o, str):
            m = _OUT_PATH_RE.match(o)
            if m:
                found.append(m.group(1))

    scan(report)
    if found:
        # the most common prefix wins (ties keep the first)
        return max(dict.fromkeys(found), key=found.count)
    return os.path.dirname(os.path.abspath(report_path))


def norm_out(s, idx):
    root = OUT_ROOTS[idx]
    if root and root in s:
        return s.replace(root, '<OUT>')
    return s


def _self_test(seed):
    """Comparator self-test. Timing-only perturbations must compare EQUAL,
    every non-timing change must compare DIFFERENT — including a changed
    threshold in a check row's requirement / expected / tolerance, a flipped
    RQ-171 artefact `met` (unless --ignore-rq171-artefact-met), a changed
    pick_latency_frames_max, and a changed header field (unless
    --ignore-header). Uses `seed` report.json as the base when given, else
    the committed reference report when it exists, else a small synthetic
    report (fewer cases)."""
    global IGNORE_HEADER, IGNORE_RQ171_ARTEFACT_MET
    import copy
    import tempfile
    if not seed:
        cand = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                            'docs', 'design-eval', 'harness-speed', 'report-reference-python.json')
        if os.path.exists(cand):
            seed = cand
    if seed and os.path.exists(seed):
        base = json.load(open(seed, encoding='utf-8'))
        base_md = None
        mdp = os.path.join(os.path.dirname(os.path.abspath(seed)), 'report.md')
        if os.path.exists(mdp):
            base_md = open(mdp, encoding='utf-8').read()
    else:
        base = {'header': {'commit': 'abc', 'python': '3.14'}, 'summary': {'total': 2},
                'checks': [
                    {'id': 'P10-03', 'requirement': 'r p95 <= 16.7 ms', 'observed': 'S1 p50 0.567 / p95 0.933 ms; load_to_first_frame_ms S1 2546.0 ms', 'expected': 'e <= 16.7 ms', 'tolerance': '16.7 ms p95', 'result': 'PASS', 'evidence': 'x'},
                    {'id': 'P10-15', 'requirement': 'r', 'observed': "smoke runs [{'tag': 'smoke-a', 'exit': 0, 'ms': 40300}]; byte-identical True", 'expected': 'e', 'tolerance': 'exact', 'result': 'PASS', 'evidence': 'x'},
                ],
                'captures': [{'id': 'x', 'capture_ms': 6000, 'bytes': 10}],
                'timing': {'pool': 8, 'wall_ms': 1000, 'sections': {'regen': 100}}}
        base_md = None
    fails = []
    checks_n = 0

    def find_check(rep, cid):
        for c in rep.get('checks', []):
            if c.get('id') == cid:
                return c
        return None

    def run_case(name, mutate_json, mutate_md, want_equal, ignore_header=False, ignore_met=False, want_md=None):
        nonlocal checks_n
        global IGNORE_HEADER, IGNORE_RQ171_ARTEFACT_MET
        if want_md is None:
            want_md = want_equal
        IGNORE_HEADER = ignore_header
        IGNORE_RQ171_ARTEFACT_MET = ignore_met
        OPTION_MASKED.clear()
        checks_n += 1
        a = copy.deepcopy(base)
        b = copy.deepcopy(base)
        mutate_json(b)
        rows, timing, diffs, rest_timing, rest_diffs = compare_reports(a, b)
        eq = not diffs and not rest_diffs
        if eq != want_equal:
            fails.append('%s: json equal=%s want %s (%s %s)' % (name, eq, want_equal, (diffs + rest_diffs)[:2], ''))
        if mutate_md is not None and base_md is not None:
            checks_n += 1
            with tempfile.TemporaryDirectory() as td:
                pa = os.path.join(td, 'a.md')
                pb = os.path.join(td, 'b.md')
                open(pa, 'w', encoding='utf-8').write(base_md)
                open(pb, 'w', encoding='utf-8').write(mutate_md(base_md))
                _tm, md_d, _na, _nb = compare_md(pa, pb)
                if (not md_d) != want_md:
                    fails.append('%s: md equal=%s want %s (%s)' % (name, not md_d, want_md, md_d[:2]))
        IGNORE_HEADER = False
        IGNORE_RQ171_ARTEFACT_MET = False

    def bump_timing(rep):
        """Timing values only: numeric timing keys and timing figures inside
        observed strings."""
        rep['timing']['wall_ms'] += 1
        if rep.get('captures'):
            rep['captures'][0]['capture_ms'] = rep['captures'][0].get('capture_ms', 0) + 5
        for c in rep['checks']:
            c['observed'] = c['observed'].replace('0.567', '0.999').replace('0.933', '1.111') \
                .replace('2546.0 ms', '3111.1 ms').replace("'ms': 40300", "'ms': 41000") \
                .replace('p50 0.496', 'p50 0.601').replace('p95 0.979', 'p95 1.101')
        rq = (((rep.get('viewer') or {}).get('artefacts') or {}).get('RQ-171') or {}).get('measured') or {}
        if '5M_triangles_p95_ms' in rq and isinstance(rq['5M_triangles_p95_ms'], dict):
            rq['5M_triangles_p95_ms']['value_ms'] = rq['5M_triangles_p95_ms'].get('value_ms', 0) + 7.5
        p10_13 = (((rep.get('viewer') or {}).get('artefacts') or {}).get('P10-13') or {}).get('async') or {}
        if 'pick_latency_p50_ms' in p10_13:
            p10_13['pick_latency_p50_ms'] = p10_13['pick_latency_p50_ms'] + 1.0
        p10_14 = (((rep.get('viewer') or {}).get('artefacts') or {}).get('P10-14') or {}).get('bench') or {}
        if isinstance(p10_14.get('timings_ms'), dict):
            p10_14['timings_ms']['gpu'] = p10_14['timings_ms'].get('gpu', 0) + 1.0

    def change_result(rep):
        rep['checks'][0]['result'] = 'FAIL'

    def change_number(rep):
        if rep.get('captures'):
            rep['captures'][0]['bytes'] = rep['captures'][0].get('bytes', 0) + 1
        else:
            rep['checks'][0]['requirement'] = rep['checks'][0]['requirement'] + ' (tampered)'

    run_case('identical', lambda r: None, None, True)
    run_case('timing-only json (keys + observed figures)', bump_timing, None, True)
    run_case('result flipped', change_result, None, False)
    run_case('non-timing number', change_number, None, False)

    c03 = find_check(base, 'P10-03')
    if c03 is not None:
        def _set(field, old, new):
            def mut(rep):
                find_check(rep, 'P10-03')[field] = find_check(rep, 'P10-03')[field].replace(old, new)
            return mut
        for field in ('expected', 'tolerance', 'requirement'):
            if '16.7' in c03.get(field, ''):
                run_case('P10-03 %s 16.7 -> 17.5' % field, _set(field, '16.7', '17.5'), None, False)
    c02 = find_check(base, 'P10-02')
    if c02 is not None and '180 ms' in c02.get('requirement', ''):
        def mut02(rep):
            c = find_check(rep, 'P10-02')
            c['requirement'] = c['requirement'].replace('180 ms', '190 ms')
        run_case('P10-02 requirement <= 180 ms -> <= 190 ms', mut02, None, False)
    c13 = find_check(base, 'P10-13')
    if c13 is not None:
        for field in ('expected', 'tolerance'):
            if '16.7' in c13.get(field, ''):
                def mut13(rep, field=field):
                    c = find_check(rep, 'P10-13')
                    c[field] = c[field].replace('16.7', '17.5')
                run_case('P10-13 %s 16.7 -> 17.5' % field, mut13, None, False)
    p10_13a = (((base.get('viewer') or {}).get('artefacts') or {}).get('P10-13') or {}).get('async') or {}
    if 'pick_latency_frames_max' in p10_13a:
        def mut_frames(rep):
            a = rep['viewer']['artefacts']['P10-13']['async']
            a['pick_latency_frames_max'] = a['pick_latency_frames_max'] + 1
        run_case('pick_latency_frames_max 1 -> 2', mut_frames, None, False)
    rq = (((base.get('viewer') or {}).get('artefacts') or {}).get('RQ-171') or {}).get('measured') or {}
    if '5M_triangles_p95_ms' in rq:
        def mut_met(rep):
            r = rep['viewer']['artefacts']['RQ-171']['measured']['5M_triangles_p95_ms']
            r['met'] = not r['met']
        run_case('RQ-171 5M met flipped (default: reported)', mut_met, None, False)
        run_case('RQ-171 5M met flipped (--ignore-rq171-artefact-met)', mut_met, None, True, ignore_met=True)
    if '100k_instances_draw_calls' in rq:
        def mut_val(rep):
            r = rep['viewer']['artefacts']['RQ-171']['measured']['100k_instances_draw_calls']
            r['value'] = r.get('value', 0) + 1
        run_case('RQ-171 draw_calls value changed (ignore flag still DIFF)', mut_val, None, False, ignore_met=True)
    def mut_commit(rep):
        rep['header']['commit'] = 'ffffffffffffffffffffffffffffffffffffffff'
    run_case('header.commit changed (default)', mut_commit, None, False)
    run_case('header.commit changed (--ignore-header)', mut_commit, None, True, ignore_header=True)
    def mut_python(rep):
        rep['header']['python'] = '9.9.9'
    run_case('header.python changed (--ignore-header still DIFF)', mut_python, None, False, ignore_header=True)

    if base_md is not None:
        def md_timing(md):
            md = re.sub(r'(\(two full runs\) )\d+', r'\g<1>999999', md)
            out = []
            for ln in md.splitlines():
                if ln.startswith('| ') and re.search(r'\| \d+\.\d+ \| \d+\.\d+ \| \d+\.\d+ \|', ln):
                    cells = ln.split('|')
                    for i in (2, 3, 4, 5, 6):
                        if re.match(r'^\s*\d+(\.\d+)?\s*$', cells[i]):
                            cells[i] = ' 9.99 '
                    ln = '|'.join(cells)
                out.append(ln)
            return '\n'.join(out) + '\n'
        def md_check_observed(md):
            out = []
            for ln in md.splitlines():
                if ln.startswith('| P10-03 |'):
                    cells = ln.split('|')
                    cells[3] = cells[3].replace('0.496', '0.601').replace('16.7', '18.0')
                    ln = '|'.join(cells)
                out.append(ln)
            return '\n'.join(out) + '\n'
        def md_check_expected(md):
            out = []
            for ln in md.splitlines():
                if ln.startswith('| P10-03 |'):
                    cells = ln.split('|')
                    cells[4] = cells[4].replace('16.7', '17.5')
                    ln = '|'.join(cells)
                out.append(ln)
            return '\n'.join(out) + '\n'
        def md_check_requirement(md):
            out = []
            for ln in md.splitlines():
                if ln.startswith('| P10-03 |'):
                    cells = ln.split('|')
                    cells[2] = cells[2].replace('16.7', '17.5')
                    ln = '|'.join(cells)
                out.append(ln)
            return '\n'.join(out) + '\n'
        def md_commit_change(md):
            return re.sub(r'^- commit: `[^`]*`', '- commit: `ffffffff`', md, count=1, flags=re.M)
        run_case('report.md timing columns', lambda r: bump_timing(r), md_timing, True)
        run_case('report.md check observed cell timing figure', lambda r: bump_timing(r), md_check_observed, True)
        run_case('report.md check expected cell 16.7 -> 17.5', lambda r: None, md_check_expected, True, want_md=False)
        run_case('report.md check requirement cell 16.7 -> 17.5', lambda r: None, md_check_requirement, True, want_md=False)
        run_case('report.md overall PASS -> FAIL', lambda r: None, lambda md: md.replace('overall: **PASS**', 'overall: **FAIL**', 1), True, want_md=False)
        run_case('report.md commit line (default)', lambda r: None, md_commit_change, True, want_md=False)
        run_case('report.md commit line (--ignore-header)', lambda r: None, md_commit_change, True, ignore_header=True, want_md=True)
    print('self-test: %d assertions, %d failed' % (checks_n, len(fails)))
    for f in fails:
        print('  FAIL: ' + f)
    return 1 if fails else 0


def fmt(v, limit=120):
    s = json.dumps(v, ensure_ascii=False)
    return s if len(s) <= limit else s[:limit - 3] + '...'


def walk(a, b, path, timing, diffs):
    """Deep compare a and b; masked keys -> timing list, everything else must
    be equal. Strings are compared literally here (after out-root
    normalization); the check-row observed/evidence string masks live in
    compare_checks. `timing` collects (path, value_a, value_b); `diffs`
    collects (path, description)."""
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b), key=str):
            p = path + '/' + str(k)
            if k not in a:
                diffs.append((p, 'key only in B: ' + fmt(b[k])))
            elif k not in b:
                diffs.append((p, 'key only in A: ' + fmt(a[k])))
            elif masked_key(str(k)):
                if a[k] != b[k]:
                    timing.append((p, fmt(a[k], 160), fmt(b[k], 160)))
            elif option_masked(p, str(k)):
                if a[k] != b[k]:
                    OPTION_MASKED.append((p, fmt(a[k], 160), fmt(b[k], 160)))
            else:
                walk(a[k], b[k], p, timing, diffs)
        return
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            diffs.append((path, 'list length %d != %d' % (len(a), len(b))))
            return
        for i, (x, y) in enumerate(zip(a, b)):
            walk(x, y, path + '[%d]' % i, timing, diffs)
        return
    if masked_key(path.rsplit('/', 1)[-1]):
        if a != b:
            timing.append((path, fmt(a), fmt(b)))
        return
    if isinstance(a, str) and isinstance(b, str):
        na, nb = norm_out(a, 0), norm_out(b, 1)
        if na == nb:
            return
        diffs.append((path, 'A=%s  B=%s' % (fmt(a, 200), fmt(b, 200))))
        return
    if type(a) is not type(b) or a != b:
        diffs.append((path, 'A=%s  B=%s' % (fmt(a), fmt(b))))


def compare_string_field(x, y, path, timing, diffs):
    """Compare one check-row string field that may carry timing figures
    (observed / evidence): equal as-is, or equal after mask_string (timing-
    only), else a difference."""
    nx, ny = norm_out(x, 0), norm_out(y, 1)
    if nx == ny:
        return
    mx, cx = mask_string(nx)
    my, cy = mask_string(ny)
    if mx == my and (cx or cy):
        timing.append((path, fmt(x, 160), fmt(y, 160)))
    else:
        diffs.append((path, 'A=%s  B=%s' % (fmt(x, 200), fmt(y, 200))))


def compare_checks(ra, rb):
    """Per-check rows: equal / timing-only / DIFF. Only the `observed` and
    `evidence` fields of a row are string-masked (timing figures); id,
    requirement, expected, tolerance and result are compared literally."""
    ca = ra.get('checks', [])
    cb = rb.get('checks', [])
    rows = []
    extra_diffs = []
    extra_timing = []
    ids_a = [c.get('id') for c in ca]
    ids_b = [c.get('id') for c in cb]
    if ids_a != ids_b:
        extra_diffs.append(('/checks', 'check id list differs: A=%s B=%s' % (ids_a, ids_b)))
        rows = [(i, 'DIFF', 'check id list differs') for i in ids_a]
        return rows, extra_timing, extra_diffs
    for i, (x, y) in enumerate(zip(ca, cb)):
        t, d = [], []
        for k in sorted(set(x) | set(y), key=str):
            p = '/checks[%d]/%s' % (i, k)
            if k not in x:
                d.append((p, 'key only in B: ' + fmt(y[k])))
            elif k not in y:
                d.append((p, 'key only in A: ' + fmt(x[k])))
            elif k in CHECK_STRING_MASK_FIELDS and isinstance(x[k], str) and isinstance(y[k], str):
                compare_string_field(x[k], y[k], p, t, d)
            else:
                walk(x[k], y[k], p, t, d)
        if d:
            status = 'DIFF'
            detail = '; '.join('%s: %s' % (p, msg) for p, msg in d[:3])
        elif t:
            status = 'timing-only'
            detail = ', '.join('%s %s -> %s' % (p.rsplit('/', 1)[-1].split('[')[0], va, vb) for p, va, vb in t[:4])
        else:
            status = 'equal'
            detail = ''
        rows.append((x.get('id'), status, detail))
        extra_timing.extend(t)
        extra_diffs.extend(d)
    return rows, extra_timing, extra_diffs


def compare_reports(ra, rb):
    """The whole comparison: check rows, then everything else in the report."""
    rows, timing, diffs = compare_checks(ra, rb)
    ra2 = {k: v for k, v in ra.items() if k != 'checks'}
    rb2 = {k: v for k, v in rb.items() if k != 'checks'}
    rest_timing, rest_diffs = [], []
    walk(ra2, rb2, '', rest_timing, rest_diffs)
    return rows, timing, diffs, rest_timing, rest_diffs


# ------------------------------------------------------------ report.md ---

def mask_md_header(line):
    """--ignore-header in report.md: mask only the commit/branch, the built
    binary path and sha, and the blood version of the three header lines."""
    if line.startswith('- commit: `'):
        return re.sub(r'^- commit: `[^`]*` \(branch `[^`]*`\)$', '- commit: `<H>` (branch `<H>`)', line)
    if line.startswith('- built binary: `'):
        return re.sub(r'^- built binary: `[^`]*` sha256 `[^`]*`', '- built binary: `<H>` sha256 `<H>`', line)
    if line.startswith('- blood: '):
        return re.sub(r'^- blood: [^;]*;', '- blood: <H>;', line, count=1)
    return line


def mask_md_line(line, section):
    """Mask the timing cells/figures of one report.md line given its section.
    In the Checks table only the `observed` (and `evidence`) cells are masked;
    requirement, expected and result are never masked. Outside the timing
    columns/rows nothing is masked."""
    raw = line
    if section == 'checks' and line.startswith('| '):
        cells = line.split('|')
        # | id | requirement | observed | expected | result | evidence |
        if len(cells) == 8:
            for idx in (3, 6):
                # the caller has already applied each side's out-root
                # normalization to the line
                m, _c = mask_string(cells[idx])
                cells[idx] = m
            line = '|'.join(cells)
    elif section == 'captures' and line.startswith('| '):
        cells = line.split('|')
        # | id | input | viewport | dpr | png | sha256 | bytes | ms |
        if len(cells) == 10 and cells[4].strip().isdigit() and re.match(r'^\s*\d+\s*$', cells[8]):
            cells[8] = ' <T> '
            line = '|'.join(cells)
    elif section == 'perf' and line.startswith('| '):
        cells = line.split('|')
        # | state | p50 ms | p95 ms | p99 ms | load_to_first_frame_ms | capture_ms | draw calls | triangles |
        if len(cells) == 10 and re.match(r'^\s*\d+(\.\d+)?\s*$', cells[2]) and re.match(r'^\s*\d+(\.\d+)?\s*$', cells[3]):
            for idx in (2, 3, 4, 5, 6):
                cells[idx] = ' <T> '
            line = '|'.join(cells)
    elif line.startswith('Built binary sha256 ') and '(two full runs) ' in line:
        line = re.sub(r'(\(two full runs\) )' + NUM, r'\1<T>', line)
    return line, line != raw


def compare_md(path_a, path_b):
    la = open(path_a, encoding='utf-8').read().splitlines()
    lb = open(path_b, encoding='utf-8').read().splitlines()
    timing, diffs = [], []
    section = None
    for i in range(max(len(la), len(lb))):
        xa = la[i] if i < len(la) else None
        xb = lb[i] if i < len(lb) else None
        for x in (xa, xb):
            if x is None:
                continue
            if x.startswith('| id | requirement | observed | expected | result | evidence |'):
                section = 'checks'
            elif x.startswith('| id | input | viewport | dpr |'):
                section = 'captures'
            elif x.startswith('| state | p50 ms |'):
                section = 'perf'
            elif x.startswith('#') or x.strip() == '':
                section = None
        if xa is None or xb is None:
            diffs.append((i + 1, 'line only in ' + ('B: ' + fmt(xb) if xa is None else 'A: ' + fmt(xa))))
            continue
        if xa == xb:
            continue
        # per-side out-root normalization, then the optional header mask
        ma, mb = norm_out(xa, 0), norm_out(xb, 1)
        if IGNORE_HEADER:
            ma, mb = mask_md_header(ma), mask_md_header(mb)
        if ma == mb:
            continue
        ra_, _ca = mask_md_line(ma, section)
        rb_, _cb = mask_md_line(mb, section)
        if ra_ == rb_:
            timing.append((i + 1, fmt(xa, 160), fmt(xb, 160)))
        else:
            diffs.append((i + 1, 'A=%s  B=%s' % (fmt(xa, 200), fmt(xb, 200))))
    return timing, diffs, len(la), len(lb)


def main():
    global IGNORE_HEADER, IGNORE_RQ171_ARTEFACT_MET
    ap = argparse.ArgumentParser(description='Compare two design-eval report.json (and report.md) files, masking only declared timing fields and timing figures inside observed/evidence.')
    ap.add_argument('a', nargs='?', help='report.json of run A (the reference)')
    ap.add_argument('b', nargs='?', help='report.json of run B (the native run)')
    ap.add_argument('--label-a', default='A')
    ap.add_argument('--label-b', default='B')
    ap.add_argument('--no-md', action='store_true', help='skip the sibling report.md comparison')
    ap.add_argument('--ignore-header', action='store_true',
                    help='mask ONLY header.commit/branch/built_binary/built_binary_sha256/blood_version (never a check field); for runs at different commits')
    ap.add_argument('--ignore-rq171-artefact-met', action='store_true',
                    help='mask ONLY the `met` booleans of /viewer/artefacts/RQ-171/measured/* (the recorded artefact; default reports a flip as a difference)')
    ap.add_argument('--self-test', action='store_true',
                    help='run the comparator self-test (optionally on a seed report.json given as A) and exit')
    args = ap.parse_args()
    if args.self_test:
        return _self_test(args.a)
    if not args.a or not args.b:
        ap.error('two report.json paths are required (or --self-test)')
    for p in (args.a, args.b):
        if not os.path.exists(p):
            print('eval-report-compare: missing %s' % p, file=sys.stderr)
            return 2
    IGNORE_HEADER = bool(args.ignore_header)
    IGNORE_RQ171_ARTEFACT_MET = bool(args.ignore_rq171_artefact_met)
    OPTION_MASKED.clear()
    ra = json.load(open(args.a, encoding='utf-8'))
    rb = json.load(open(args.b, encoding='utf-8'))
    OUT_ROOTS[0] = derive_out_root(ra, args.a)
    OUT_ROOTS[1] = derive_out_root(rb, args.b)
    rows, timing, diffs, rest_timing, rest_diffs = compare_reports(ra, rb)

    print('eval-report-compare')
    print('  A (%s): %s' % (args.label_a, args.a))
    print('  B (%s): %s' % (args.label_b, args.b))
    opts = []
    if IGNORE_HEADER:
        opts.append('--ignore-header')
    if IGNORE_RQ171_ARTEFACT_MET:
        opts.append('--ignore-rq171-artefact-met')
    if opts:
        print('  options: ' + ' '.join(opts))
    ne = sum(1 for _i, s, _d in rows if s == 'equal')
    nt = sum(1 for _i, s, _d in rows if s == 'timing-only')
    nd = sum(1 for _i, s, _d in rows if s == 'DIFF')
    print('')
    print('checks: %d rows — %d equal, %d timing-only, %d DIFF' % (len(rows), ne, nt, nd))
    print('%-18s %-12s %s' % ('check id', 'status', 'detail'))
    for cid, status, detail in rows:
        print('%-18s %-12s %s' % (cid, status, detail))
    print('')
    print('non-check report.json structure: %d timing-only field(s), %d DIFF' % (len(rest_timing), len(rest_diffs)))
    if rest_timing:
        print('  timing-only fields outside checks:')
        for p, va, vb in rest_timing[:60]:
            print('    %s: %s -> %s' % (p, va, vb))
        if len(rest_timing) > 60:
            print('    ... %d more' % (len(rest_timing) - 60))
    if rest_diffs:
        print('  non-timing DIFFs:')
        for p, msg in rest_diffs[:60]:
            print('    %s: %s' % (p or '/', msg))
        if len(rest_diffs) > 60:
            print('    ... %d more' % (len(rest_diffs) - 60))
    if OPTION_MASKED:
        print('  masked by option(s) %s: %d field(s)' % (' '.join(opts), len(OPTION_MASKED)))
        for p, va, vb in OPTION_MASKED[:20]:
            print('    %s: %s -> %s' % (p, va, vb))
        if len(OPTION_MASKED) > 20:
            print('    ... %d more' % (len(OPTION_MASKED) - 20))
    md_timing, md_diffs = [], []
    if not args.no_md:
        mda = os.path.join(os.path.dirname(os.path.abspath(args.a)), 'report.md')
        mdb = os.path.join(os.path.dirname(os.path.abspath(args.b)), 'report.md')
        if os.path.exists(mda) and os.path.exists(mdb):
            md_timing, md_diffs, na, nb = compare_md(mda, mdb)
            print('')
            print('report.md: %d vs %d lines — %d timing-only line(s), %d DIFF' % (
                na, nb, len(md_timing), len(md_diffs)))
            for ln, va, vb in md_timing[:40]:
                print('  line %d timing-only: A=%s B=%s' % (ln, va, vb))
            if len(md_timing) > 40:
                print('  ... %d more timing-only lines' % (len(md_timing) - 40))
            for ln, msg in md_diffs[:40]:
                print('  line %d DIFF: %s' % (ln, msg))
            if len(md_diffs) > 40:
                print('  ... %d more DIFF lines' % (len(md_diffs) - 40))
        else:
            print('')
            print('report.md: skipped (missing next to one of the report.json files)')
    total_diffs = len(diffs) + len(rest_diffs) + len(md_diffs)
    total_timing = len(timing) + len(rest_timing) + len(md_timing)
    print('')
    if total_diffs:
        print('RESULT: DIFFERENT — %d non-timing difference(s); %d timing-only difference(s)%s' % (
            total_diffs, total_timing,
            ('; %d field(s) masked by option(s) %s' % (len(OPTION_MASKED), ' '.join(opts))) if OPTION_MASKED else ''))
        return 1
    print('RESULT: EQUAL — %d/%d check rows equal, %d timing-only (masked), 0 non-timing differences%s' % (
        ne + nt, len(rows), total_timing,
        ('; %d field(s) masked by option(s) %s' % (len(OPTION_MASKED), ' '.join(opts))) if OPTION_MASKED else ''))
    return 0


if __name__ == '__main__':
    sys.exit(main())
