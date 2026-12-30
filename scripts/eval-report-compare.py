"""Equality proof comparator for the design-eval harness (RQ-182).

Compares two design-eval report.json files (and the sibling report.md files)
deeply and masks ONLY declared timing fields. Everything else must be equal:
every check id, requirement, expected, tolerance, result, evidence path, and
every non-timing number (counts, pcts, pixels, texts, boxes, sample counts).

    python scripts/eval-report-compare.py A/report.json B/report.json
        [--label-a reference] [--label-b native] [--no-md]

Masked JSON keys (declared list; matched at any depth):

    ms, capture_ms, capture_wall_ms, frame_times_ms,
    frame_time_p50_ms, frame_time_p95_ms, frame_time_p99_ms, frame_time_max_ms,
    load_to_first_frame_ms, frame_p50_ms, frame_p95_ms, frame_max_ms,
    first_frame_ms, mesh_build_ms, timings_ms, value_ms,
    b1_cold_first_frame_p50_ms, b1_cold_first_frame_p95_ms,
    b1_steady_state_p50_ms, b1_steady_state_p95_ms,
    measured, timing, wall, wall_ms, pick_latency_* (any key with that prefix),
    p50, p95, p99 (the bare keys of the viewer perf summary rows)

Masked timing figures inside strings (observed strings, report.md lines):

    <number> ms                     -> <T> ms          (p50 0.516 ms, 2546.0 ms)
    p50|p95|p99 <number>            -> p50|p95|p99 <T> (p50 0.516 / p95 0.826 ms)
    'ms': <number>                  -> 'ms': <T>       (P10-15 smoke runs)
    latency <number> frame(s) max   -> latency <T> frame(s) max
    (two full runs) <number>        -> (two full runs) <T>  (report.md capture wall)
    the capture_ms column of the report.md Captures table
    the p50/p95/p99/load_to_first_frame_ms/capture_ms columns of the report.md
    Performance table

Exit code 0 when the two reports are equal after masking (timing-only
differences allowed), 1 on any non-timing difference, 2 on a usage/read error.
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
    'measured', 'timing', 'wall', 'wall_ms',
    # the perf summary rows repeat the p95 under its bare name
    'p50', 'p95', 'p99',
}
MASK_KEY_PREFIXES = ('pick_latency_',)

NUM = r'-?\d+(?:\.\d+)?'
STRING_MASKS = [
    (re.compile(r"('ms':\s*)" + NUM), r'\1<T>'),
    (re.compile(r'(\b(?:p50|p95|p99)\b\s*(?:[:=]|<=|>=|<|>)?\s*)' + NUM), r'\1<T>'),
    (re.compile(r'(' + NUM + r')(\s*ms\b)'), r'<T>\2'),
    (re.compile(r'(latency\s+)' + NUM + r'(\s*frame\(s\)\s*max)'), r'\1<T>\2'),
    (re.compile(r'(\(two full runs\)\s*)' + NUM), r'\1<T>'),
]


def masked_key(key):
    return key in MASK_KEYS or any(key.startswith(p) for p in MASK_KEY_PREFIXES)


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
    """Comparator self-test: timing-only perturbations must compare EQUAL,
    any non-timing change must compare DIFFERENT. Uses `seed` report.json as
    the base when given, else a small synthetic report."""
    import copy
    import tempfile
    if seed and os.path.exists(seed):
        base = json.load(open(seed, encoding='utf-8'))
        base_md = None
        mdp = os.path.join(os.path.dirname(os.path.abspath(seed)), 'report.md')
        if os.path.exists(mdp):
            base_md = open(mdp, encoding='utf-8').read()
    else:
        base = {'header': {'commit': 'abc'}, 'summary': {'total': 2},
                'checks': [
                    {'id': 'P10-03', 'requirement': 'r', 'observed': 'S1 p50 0.567 / p95 0.933 ms; load_to_first_frame_ms S1 2546.0 ms', 'expected': 'e', 'result': 'PASS'},
                    {'id': 'P10-15', 'requirement': 'r', 'observed': "smoke runs [{'tag': 'smoke-a', 'exit': 0, 'ms': 40300}]; byte-identical True", 'expected': 'e', 'result': 'PASS'},
                ],
                'captures': [{'id': 'x', 'capture_ms': 6000, 'bytes': 10}],
                'timing': {'pool': 12, 'wall_ms': 1000, 'sections': {'regen': 100}}}
        base_md = None
    fails = []
    checks_n = 0

    def run_case(name, mutate_json, mutate_md, want_equal):
        nonlocal checks_n
        checks_n += 1
        a = copy.deepcopy(base)
        b = copy.deepcopy(base)
        mutate_json(b)
        ta, tdif = [], []
        walk(a, b, '', ta, tdif)
        eq = not tdif
        if eq != want_equal:
            fails.append('%s: json equal=%s want %s (%s)' % (name, eq, want_equal, tdif[:2]))
        if mutate_md is not None and base_md is not None:
            checks_n += 1
            with tempfile.TemporaryDirectory() as td:
                pa = os.path.join(td, 'a.md')
                pb = os.path.join(td, 'b.md')
                open(pa, 'w', encoding='utf-8').write(base_md)
                open(pb, 'w', encoding='utf-8').write(mutate_md(base_md))
                _tm, md_d, _na, _nb = compare_md(pa, pb)
                if (not md_d) != want_equal:
                    fails.append('%s: md equal=%s want %s (%s)' % (name, not md_d, want_equal, md_d[:2]))

    def bump_ms(rep):
        if 'wall_ms' in rep.get('timing', {}):
            rep['timing']['wall_ms'] += 1
        if rep.get('captures'):
            rep['captures'][0]['capture_ms'] = rep['captures'][0].get('capture_ms', 0) + 5
        for c in rep['checks']:
            c['observed'] = c['observed'].replace('0.567', '0.999').replace('0.933', '1.111') \
                .replace('2546.0 ms', '3111.1 ms').replace("'ms': 40300", "'ms': 41000")

    def change_result(rep):
        rep['checks'][0]['result'] = 'FAIL'

    def change_number(rep):
        if rep.get('captures'):
            rep['captures'][0]['bytes'] = rep['captures'][0].get('bytes', 0) + 1
        else:
            rep['checks'][0]['requirement'] = rep['checks'][0]['requirement'] + ' (tampered)'

    run_case('identical', lambda r: None, None, True)
    run_case('timing-only json', bump_ms, None, True)
    run_case('result flipped', change_result, None, False)
    run_case('non-timing number', change_number, None, False)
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
        run_case('report.md timing columns', lambda r: bump_ms(r), md_timing, True)
        run_case('report.md text change', lambda r: change_result(r), lambda md: md.replace('overall: **PASS**', 'overall: **FAIL**', 1), False)
    print('self-test: %d assertions, %d failed' % (checks_n, len(fails)))
    for f in fails:
        print('  FAIL: ' + f)
    return 1 if fails else 0


def fmt(v, limit=120):
    s = json.dumps(v, ensure_ascii=False)
    return s if len(s) <= limit else s[:limit - 3] + '...'


def walk(a, b, path, timing, diffs):
    """Deep compare a and b; masked keys -> timing list, everything else must
    be equal. `timing` collects (path, value_a, value_b); `diffs` collects
    (path, description)."""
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
        ma, ca = mask_string(na)
        mb, cb = mask_string(nb)
        if ma == mb and (ca or cb):
            timing.append((path, fmt(a, 160), fmt(b, 160)))
        else:
            diffs.append((path, 'A=%s  B=%s' % (fmt(a, 200), fmt(b, 200))))
        return
    if type(a) is not type(b) or a != b:
        diffs.append((path, 'A=%s  B=%s' % (fmt(a), fmt(b))))


def compare_checks(ra, rb):
    """Per-check rows: equal / timing-only / DIFF."""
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
        t, d, s = [], [], []
        walk(x, y, '/checks[%d]' % i, t, d)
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
    for k in sorted(set(ca[0]) | set(cb[0])) if ca and cb else []:
        pass
    return rows, extra_timing, extra_diffs


# ------------------------------------------------------------ report.md ---

def mask_md_line(line, section):
    """Mask the timing cells/figures of one report.md line given its section."""
    raw = line
    if section == 'captures' and line.startswith('| '):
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
    masked, _changed = mask_string(line)
    return masked, masked != raw


def compare_md(path_a, path_b):
    OUT_ROOTS[0] = os.path.dirname(os.path.abspath(path_a))
    OUT_ROOTS[1] = os.path.dirname(os.path.abspath(path_b))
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
            if x.startswith('| id | input | viewport | dpr |'):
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
        xa_n, xb_n = norm_out(xa, 0), norm_out(xb, 1)
        if xa_n == xb_n:
            continue
        ma, _ = mask_md_line(xa_n, section)
        mb, _ = mask_md_line(xb_n, section)
        if ma == mb:
            timing.append((i + 1, fmt(xa, 160), fmt(xb, 160)))
        else:
            diffs.append((i + 1, 'A=%s  B=%s' % (fmt(xa, 200), fmt(xb, 200))))
    return timing, diffs, len(la), len(lb)


def main():
    ap = argparse.ArgumentParser(description='Compare two design-eval report.json (and report.md) files, masking only timing fields.')
    ap.add_argument('a', nargs='?', help='report.json of run A (the reference)')
    ap.add_argument('b', nargs='?', help='report.json of run B (the native run)')
    ap.add_argument('--label-a', default='A')
    ap.add_argument('--label-b', default='B')
    ap.add_argument('--no-md', action='store_true', help='skip the sibling report.md comparison')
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
    ra = json.load(open(args.a, encoding='utf-8'))
    rb = json.load(open(args.b, encoding='utf-8'))
    OUT_ROOTS[0] = derive_out_root(ra, args.a)
    OUT_ROOTS[1] = derive_out_root(rb, args.b)
    rows, timing, diffs = compare_checks(ra, rb)
    # the rest of the report (everything except the checks list, which was
    # compared per row above) must be equal too
    ra2 = {k: v for k, v in ra.items() if k != 'checks'}
    rb2 = {k: v for k, v in rb.items() if k != 'checks'}
    rest_timing, rest_diffs = [], []
    walk(ra2, rb2, '', rest_timing, rest_diffs)

    print('eval-report-compare')
    print('  A (%s): %s' % (args.label_a, args.a))
    print('  B (%s): %s' % (args.label_b, args.b))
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
        print('RESULT: DIFFERENT — %d non-timing difference(s); %d timing-only difference(s)' % (total_diffs, total_timing))
        return 1
    print('RESULT: EQUAL — %d/%d check rows equal, %d timing-only (masked), 0 non-timing differences' % (
        ne + nt, len(rows), total_timing))
    return 0


if __name__ == '__main__':
    sys.exit(main())
