"""Indicative kernel timings for evalkit on real artefacts.

Runs each kernel through the evalkit binary a few times with a request built
exactly as tests/compare.py builds it (same inputs the harness passes), and
prints wall-clock milliseconds per run (including process start-up, PNG
decode, JSON I/O). The host is shared: treat the numbers as indicative only.

    python tools/evalkit/tests/bench.py                 # committed goldens/docs
    python tools/evalkit/tests/bench.py --out-dir DIR   # a harness output dir
    python tools/evalkit/tests/bench.py --python        # also time the Python reference once
    python tools/evalkit/tests/bench.py --runs 5
"""

import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, '..', '..', '..'))
sys.path.insert(0, HERE)

import compare  # noqa: E402
import py_reference as ref  # noqa: E402


def time_rust(exe, sub, req, td, runs):
    req_path = os.path.join(td, 'bench-req.json')
    resp_path = os.path.join(td, 'bench-resp.json')
    with open(req_path, 'w', encoding='utf-8') as fh:
        json.dump(req, fh)
    times = []
    for _ in range(runs):
        t0 = time.perf_counter()
        p = subprocess.run([exe, sub, req_path, resp_path], capture_output=True, text=True, timeout=600)
        dt = (time.perf_counter() - t0) * 1000.0
        if p.returncode != 0:
            raise RuntimeError('%s failed: %s' % (sub, p.stderr))
        times.append(dt)
    return times


def time_python(sub, req):
    t0 = time.perf_counter()
    ref.REFERENCE[sub](req)
    return (time.perf_counter() - t0) * 1000.0


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--exe', default=os.path.join(ROOT, 'tools', 'evalkit', 'target', 'release', 'evalkit.exe'))
    ap.add_argument('--out-dir', default=None)
    ap.add_argument('--runs', type=int, default=3)
    ap.add_argument('--python', action='store_true', help='also time the Python reference once per case')
    args = ap.parse_args(argv)

    td = tempfile.mkdtemp(prefix='evalkit-bench-')
    try:
        cases, src = compare.real_cases(td, ROOT, args.out_dir)
        # one representative case per kernel workload (plus the sheet pair)
        wanted = [
            'real/png-diff/S1-idle-ortho-office-vs-S5-hover-office',
            'real/highlight-count/S1-S5',
            'real/palette-counts/S1-idle-ortho-office',
            'real/palette-counts/S8-legend-open-many-materials',
            'real/grey-indicator/S5-hover-office',
            'real/text-ink/S1-idle-ortho-office',
            'real/svg-colour-scan/all',
        ]
        sel = [c for c in cases if c['name'] in wanted]
        # add extra png-diff sheet pairs from committed goldens if present
        sheet_a = os.path.join(ROOT, 'docs', 'design-eval', 'goldens', 'hapco-house-26-4-sheet-a101.png')
        sheet_b = os.path.join(ROOT, 'docs', 'design-eval', 'goldens', 'hapco-house-26-4-sheet-a201.png')
        if os.path.exists(sheet_a) and os.path.exists(sheet_b) and not args.out_dir:
            sel.append({'name': 'real/png-diff/hapco-sheet-a101-vs-a201', 'sub': 'png-diff',
                        'req': {'a': sheet_a, 'b': sheet_b}, 'expect': 'equal'})
        dpr2 = os.path.join(ROOT, 'docs', 'design-eval', 'goldens', 'viewer', 'S13-dpr2-s1-idle-ortho-office.png')
        dpr2b = os.path.join(ROOT, 'docs', 'design-eval', 'goldens', 'viewer', 'S13-dpr2-s6-selected-single-office.png')
        if os.path.exists(dpr2) and os.path.exists(dpr2b) and not args.out_dir:
            sel.append({'name': 'real/png-diff/S13-dpr2-s1-vs-s6', 'sub': 'png-diff',
                        'req': {'a': dpr2, 'b': dpr2b}, 'expect': 'equal'})

        print('evalkit bench (%s), %d runs each, shared host — indicative only' % (src, args.runs))
        print('%-58s %8s %8s %8s %10s' % ('case', 'min ms', 'med ms', 'max ms', 'py ms'))
        for c in sel:
            req = compare.materialise(c['req'], td, 'rust')
            times = time_rust(args.exe, c['sub'], req, td, args.runs)
            py = ('%10.1f' % time_python(c['sub'], compare.materialise(c['req'], td, 'py'))) if args.python else '%10s' % '-'
            print('%-58s %8.1f %8.1f %8.1f %s' % (c['name'], min(times), statistics.median(times), max(times), py))
        return 0
    finally:
        shutil.rmtree(td, ignore_errors=True)


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
