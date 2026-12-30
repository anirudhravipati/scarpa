"""Compare evalkit.exe against the Python reference (py_reference.py).

Usage (from anywhere):

    python tools/evalkit/tests/compare.py                # synthetic + committed real artefacts
    python tools/evalkit/tests/compare.py --synthetic    # synthetic fixtures only
    python tools/evalkit/tests/compare.py --real         # committed real artefacts only
    python tools/evalkit/tests/compare.py --out-dir DIR  # also/instead use a harness output dir
                                                         # (DIR/viewer/run1 captures, DIR/regen/**/*.svg)
    python tools/evalkit/tests/compare.py --exe PATH     # evalkit binary (default target/release)

For every case the script
  1. runs `evalkit.exe <sub> request.json response.json` (paths rewritten per side),
  2. computes the expected answer with the Python reference copied from
     scripts/design-eval.py (py_reference.py),
  3. compares the two JSON responses with exact value equality, and compares
     any written `diff_out` / `grey_out` PNG pixel-for-pixel against the PNG
     Pillow wrote from the same Python code.

Exit status is 0 only when every case passes. Real artefacts are read-only.
"""

import argparse
import glob
import json
import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, '..', '..', '..'))
sys.path.insert(0, HERE)

from PIL import Image, ImageDraw  # noqa: E402

import py_reference as ref  # noqa: E402


# ---------------------------------------------------------------------------
# comparison helpers
# ---------------------------------------------------------------------------

def deep_equal(a, b, path='$'):
    """Exact JSON value equality; numbers compare by value (int/float equal)."""
    if isinstance(a, bool) or isinstance(b, bool):
        if isinstance(a, bool) and isinstance(b, bool) and a == b:
            return True, ''
        return False, '%s: python %r != rust %r' % (path, a, b)
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        if float(a) == float(b):
            return True, ''
        return False, '%s: python %r != rust %r' % (path, a, b)
    if a is None or b is None:
        if a is None and b is None:
            return True, ''
        return False, '%s: python %r != rust %r' % (path, a, b)
    if isinstance(a, str) or isinstance(b, str):
        if isinstance(a, str) and isinstance(b, str) and a == b:
            return True, ''
        return False, '%s: python %r != rust %r' % (path, a, b)
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return False, '%s: list length %d != %d' % (path, len(a), len(b))
        for i, (x, y) in enumerate(zip(a, b)):
            ok, msg = deep_equal(x, y, '%s[%d]' % (path, i))
            if not ok:
                return False, msg
        return True, ''
    if isinstance(a, dict) and isinstance(b, dict):
        if set(a.keys()) != set(b.keys()):
            return False, '%s: keys python-only %s, rust-only %s' % (
                path, sorted(set(a) - set(b)), sorted(set(b) - set(a)))
        for k in sorted(a.keys()):
            ok, msg = deep_equal(a[k], b[k], '%s.%s' % (path, k))
            if not ok:
                return False, msg
        return True, ''
    return False, '%s: type %s != %s (%r vs %r)' % (path, type(a).__name__, type(b).__name__, a, b)


def compare_l_png(py_path, rust_path):
    """Compare two PNGs as Pillow sees them: 8-bit greyscale, same size, same pixels."""
    a = Image.open(py_path)
    b = Image.open(rust_path)
    if a.size != b.size:
        return False, 'size %s != %s' % (a.size, b.size)
    if a.mode != 'L' or b.mode != 'L':
        return False, 'modes %s / %s (want both L)' % (a.mode, b.mode)
    pa = a.tobytes()
    pb = b.tobytes()
    if pa != pb:
        n = sum(1 for x, y in zip(pa, pb) if x != y)
        return False, '%d of %d pixels differ' % (n, len(pa))
    return True, ''


# ---------------------------------------------------------------------------
# synthetic PNG builders (Pillow for ordinary images, raw chunks for uncommon
# bit depths / colour types Pillow cannot easily save)
# ---------------------------------------------------------------------------

def raw_png(w, h, bit_depth, color_type, rows, palette=None, trns=None, interlace=0):
    def chunk(tag, data):
        return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data) & 0xffffffff)
    out = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, bit_depth, color_type, 0, 0, interlace))
    if palette is not None:
        out += chunk(b'PLTE', palette)
    if trns is not None:
        out += chunk(b'tRNS', trns)
    raw = b''.join(b'\x00' + bytes(r) for r in rows)
    out += chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b'')
    return out


def save_bytes(path, data):
    with open(path, 'wb') as fh:
        fh.write(data)


def save_rgb(path, w, h, pixels):
    """pixels: list of (r, g, b) in row-major order."""
    im = Image.new('RGB', (w, h))
    im.putdata([tuple(p) for p in pixels])
    im.save(path)


def synthetic_cases(td):
    """Return the synthetic case list; fixture files live under td/fix."""
    fix = os.path.join(td, 'fix')
    os.makedirs(fix, exist_ok=True)
    cases = []

    def add(name, sub, req, expect='equal'):
        cases.append({'name': 'synthetic/' + name, 'sub': sub, 'req': req, 'expect': expect})

    # ---------------- png-diff ----------------
    W, H = 8, 6
    base = [(10, 20, 30)] * (W * H)
    a = list(base)
    b = list(base)
    b[0 * W + 0] = (12, 20, 30)       # +2 red -> not changed at tol 2
    b[0 * W + 1] = (12, 22, 32)       # +2 all -> not changed at tol 2
    b[0 * W + 2] = (10, 20, 33)       # +3 blue -> changed
    b[0 * W + 3] = (7, 20, 30)        # -3 red -> changed
    b[1 * W + 0] = (30, 40, 50)       # +20 all -> changed (used by negative-coordinate exclude)
    b[5 * W + 7] = (20, 30, 40)       # +10 all -> changed
    a_p = os.path.join(fix, 'diff_a.png')
    b_p = os.path.join(fix, 'diff_b.png')
    save_rgb(a_p, W, H, a)
    save_rgb(b_p, W, H, b)

    add('png-diff/basic', 'png-diff', {'a': a_p, 'b': b_p})
    add('png-diff/with-diff-out', 'png-diff', {'a': a_p, 'b': b_p, 'diff_out': '{diff_out}'})
    add('png-diff/same-file', 'png-diff', {'a': a_p, 'b': a_p, 'diff_out': '{diff_out}'})
    add('png-diff/tol-0', 'png-diff', {'a': a_p, 'b': b_p, 'tol': 0})
    add('png-diff/tol-1', 'png-diff', {'a': a_p, 'b': b_p, 'tol': 1})
    add('png-diff/exclude-row', 'png-diff', {'a': a_p, 'b': b_p, 'exclude': [[0, 0, 8, 1]]})
    add('png-diff/exclude-clip', 'png-diff',
        {'a': a_p, 'b': b_p, 'exclude': [[6, 4, 40, 40], [3, 4, 4, 6]]})
    add('png-diff/exclude-negative', 'png-diff', {'a': a_p, 'b': b_p, 'exclude': [[-3, -2, 1, 1]]})
    add('png-diff/exclude-all', 'png-diff',
        {'a': a_p, 'b': b_p, 'exclude': [[0, 0, 8, 1], [0, 1, 1, 2], [6, 4, 40, 40]], 'diff_out': '{diff_out}'})
    add('png-diff/exclude-float-coords', 'png-diff', {'a': a_p, 'b': b_p, 'exclude': [[0.9, 0.2, 8.7, 1.4]]})

    # degenerate exclude rects: Pillow 12.3.0 ImageDraw.rectangle raises ValueError
    add('png-diff/exclude-inverted', 'png-diff', {'a': a_p, 'b': b_p, 'exclude': [[3, 3, 3, 3]]}, expect='both_error')
    add('png-diff/exclude-outside-left', 'png-diff', {'a': a_p, 'b': b_p, 'exclude': [[-5, 0, 0, 2]]}, expect='both_error')
    add('png-diff/exclude-outside-right', 'png-diff', {'a': a_p, 'b': b_p, 'exclude': [[8, 0, 12, 2]]}, expect='both_error')
    add('png-diff/exclude-empty-width', 'png-diff', {'a': a_p, 'b': b_p, 'exclude': [[0, 0, 0, 4]]}, expect='both_error')

    # size mismatch
    small = os.path.join(fix, 'diff_small.png')
    save_rgb(small, 7, 6, [(10, 20, 30)] * (7 * 6))
    add('png-diff/size-mismatch', 'png-diff', {'a': a_p, 'b': small})

    # colour type conversions (convert('RGB') semantics)
    rgba_src = os.path.join(fix, 'rgba_src.png')
    rgba2_src = os.path.join(fix, 'rgba2_src.png')
    rgb_src = os.path.join(fix, 'rgb_src.png')
    px = [(1, 2, 3, 255), (250, 251, 252, 255), (0, 128, 255, 255), (7, 7, 7, 255),
          (9, 10, 11, 255), (60, 70, 80, 255), (200, 100, 50, 255), (255, 255, 255, 255)]
    im = Image.new('RGBA', (4, 2))
    im.putdata(px)
    im.save(rgba_src)
    im2 = Image.new('RGBA', (4, 2))
    im2.putdata([(p[0], p[1], p[2], 0 if i % 2 else 255) for i, p in enumerate(px)])
    im2.save(rgba2_src)
    save_rgb(rgb_src, 4, 2, [(p[0], p[1], p[2]) for p in px])
    add('png-diff/rgba-alpha-ignored', 'png-diff', {'a': rgba_src, 'b': rgba2_src})

    # palette PNG with tRNS
    pal = os.path.join(fix, 'pal_src.png')
    im = Image.new('P', (4, 2))
    pal_im = Image.new('RGB', (4, 2))
    palette_bytes = bytearray()
    colours = [(10, 20, 30), (200, 100, 50), (1, 2, 3), (4, 5, 6)]
    for c in colours:
        palette_bytes += bytes(c)
    palette_bytes += bytes(256 * 3 - len(palette_bytes))
    im.putpalette(bytes(palette_bytes))
    im.putdata([0, 1, 2, 3, 1, 0, 3, 2])
    im.save(pal, transparency=0)
    save_rgb(rgb_src, 4, 2, [colours[i] for i in [0, 1, 2, 3, 1, 0, 3, 2]])
    add('png-diff/palette-vs-rgb', 'png-diff', {'a': pal, 'b': rgb_src})

    # greyscale L and LA
    l_src = os.path.join(fix, 'l_src.png')
    la_src = os.path.join(fix, 'la_src.png')
    im = Image.new('L', (4, 2))
    im.putdata([10, 200, 0, 255, 128, 64, 32, 16])
    im.save(l_src)
    im = Image.new('LA', (4, 2))
    im.putdata([(10, 0), (200, 128), (0, 255), (255, 1), (128, 0), (64, 0), (32, 0), (16, 0)])
    im.save(la_src)
    save_rgb(rgb_src, 4, 2, [(g, g, g) for g in [10, 200, 0, 255, 128, 64, 32, 16]])
    add('png-diff/l-vs-rgb', 'png-diff', {'a': l_src, 'b': rgb_src})
    add('png-diff/la-vs-rgb', 'png-diff', {'a': la_src, 'b': rgb_src})

    # 1/2/4-bit greyscale and palette raw PNGs (PIL bit-replication expansion)
    g1 = os.path.join(fix, 'gray1.png')
    save_bytes(g1, raw_png(8, 1, 1, 0, [[0b10100000]]))
    save_rgb(rgb_src, 8, 1, [(255, 255, 255), (0, 0, 0), (255, 255, 255), (0, 0, 0), (0, 0, 0), (0, 0, 0), (0, 0, 0), (0, 0, 0)])
    add('png-diff/gray1-vs-rgb', 'png-diff', {'a': g1, 'b': rgb_src})
    g2 = os.path.join(fix, 'gray2.png')
    save_bytes(g2, raw_png(4, 1, 2, 0, [[0b00011011]]))
    save_rgb(rgb_src, 4, 1, [(0, 0, 0), (85, 85, 85), (170, 170, 170), (255, 255, 255)])
    add('png-diff/gray2-vs-rgb', 'png-diff', {'a': g2, 'b': rgb_src})
    g4 = os.path.join(fix, 'gray4.png')
    save_bytes(g4, raw_png(2, 1, 4, 0, [[0x1f]]))
    save_rgb(rgb_src, 2, 1, [(17, 17, 17), (255, 255, 255)])
    add('png-diff/gray4-vs-rgb', 'png-diff', {'a': g4, 'b': rgb_src})
    p4 = os.path.join(fix, 'pal4.png')
    pal3 = bytes([10, 20, 30, 200, 100, 50] + [0] * (768 - 6))
    save_bytes(p4, raw_png(2, 1, 4, 3, [[0x01]], palette=pal3))
    save_rgb(rgb_src, 2, 1, [(10, 20, 30), (200, 100, 50)])
    add('png-diff/pal4-vs-rgb', 'png-diff', {'a': p4, 'b': rgb_src})
    p1 = os.path.join(fix, 'pal1.png')
    save_bytes(p1, raw_png(8, 1, 1, 3, [[0b01000000]], palette=pal3))
    save_rgb(rgb_src, 8, 1, [(10, 20, 30), (200, 100, 50), (10, 20, 30), (10, 20, 30),
                             (10, 20, 30), (10, 20, 30), (10, 20, 30), (10, 20, 30)])
    add('png-diff/pal1-vs-rgb', 'png-diff', {'a': p1, 'b': rgb_src})

    # 16-bit and interlaced-with-16-bit: evalkit reports an error (documented)
    rgb16 = os.path.join(fix, 'rgb16.png')
    save_bytes(rgb16, raw_png(2, 1, 16, 2, [bytes([1, 2, 3, 4, 5, 6, 255, 255, 128, 128, 0, 0])]))
    add('png-diff/rgb16-unsupported', 'png-diff', {'a': rgb16, 'b': rgb_src}, expect='rust_error')

    # ---------------- highlight-count ----------------
    HW, HH = 12, 10
    field = (241, 238, 231)
    want = (78, 121, 167)
    edge = (32, 38, 44)

    def blend(cov):
        return tuple(int(round(want[k] * (1.0 - cov) + edge[k] * cov)) for k in range(3))

    s1 = [field] * (HW * HH)
    for y in range(4, 7):
        for x in range(4, 8):
            s1[y * HW + x] = want                       # 4 x 3 = 12 want pixels
    s1[4 * HW + 3] = blend(0.5)                         # edge blend, cov ~0.5 -> hit
    s1[3 * HW + 4] = blend(0.2)                         # edge blend, cov ~0.2 -> hit
    s1[5 * HW + 8] = blend(1.04)                        # cov ~1.04 boundary (allowed <= 1.04)
    s1[6 * HW + 3] = blend(0.10)                        # cov ~0.10 < 0.15 -> not hit
    s1[2 * HW + 4] = blend(1.2)                         # cov > 1.04 -> not hit
    s1[1 * HW + 1] = (want[0] + 2, want[1] - 2, want[2] + 2)   # max diff 2, not equal -> not hit
    s5 = list(s1)
    s5[5 * HW + 5] = (250, 250, 250)                    # inside mask -> inside (near 1)
    s5[3 * HW + 4] = (1, 2, 3)                          # mask pixel changed -> differing, inside
    s5[2 * HW + 4] = (2, 3, 4)                          # distance 2 from mask -> neither inside nor outside
    s5[2 * HW + 3] = (3, 4, 5)                          # distance 2 (dx=1,dy=2) -> neither
    s5[1 * HW + 4] = (4, 5, 6)                          # distance 3 from row 4 mask, 2 from row 3 blend? (3,4) is mask -> dy=2 dx=0 -> neither
    s5[1 * HW + 3] = (5, 6, 7)                          # distance 3 from (3,4) blend? dy=2,dx=1 -> (3,3) not mask; (3,4) is mask -> dy=2 -> near 2
    s5[0 * HW + 0] = (6, 7, 8)                          # outside viewport [1,1,11,9] -> excluded
    s5[9 * HW + 10] = (7, 8, 9)                         # outside viewport -> excluded
    s5[8 * HW + 9] = (8, 9, 10)                         # inside viewport, far from mask -> outside
    s5[4 * HW + 10] = (9, 10, 11)                       # inside excluded rect [10,4,12,6] -> excluded
    s5[6 * HW + 9] = (10, 11, 12)                       # inside viewport, distance: mask at (8,5)? (7,4)-(7,6): dx=2 -> near 2 -> neither
    s5[4 * HW + 1] = (11, 12, 13)                       # inside viewport, far -> outside
    s1_p = os.path.join(fix, 'hl_s1.png')
    s5_p = os.path.join(fix, 'hl_s5.png')
    save_rgb(s1_p, HW, HH, s1)
    save_rgb(s5_p, HW, HH, s5)
    hl_req = {'a': s1_p, 'b': s5_p, 'want': list(want), 'edge_ink': list(edge),
              'viewport': [1, 1, 11, 9], 'excluded': [[10, 4, 12, 6]]}
    add('highlight-count/basic', 'highlight-count', hl_req)
    add('highlight-count/excluded-alias', 'highlight-count',
        {'a': s1_p, 'b': s5_p, 'want': list(want), 'edge_ink': list(edge),
         'viewport': [1, 1, 11, 9], 'excluded_rects': [[10, 4, 12, 6]]})
    add('highlight-count/no-excluded', 'highlight-count',
        {'a': s1_p, 'b': s5_p, 'want': list(want), 'edge_ink': list(edge), 'viewport': [0, 0, HW, HH]})
    add('highlight-count/size-mismatch', 'highlight-count',
        {'a': s1_p, 'b': small, 'want': list(want), 'edge_ink': list(edge), 'viewport': [0, 0, HW, HH]})
    add('highlight-count/zero-diff', 'highlight-count',
        {'a': s1_p, 'b': s1_p, 'want': list(want), 'edge_ink': list(edge), 'viewport': [0, 0, HW, HH]})
    # want == edge_ink -> denom 0 -> only exact colour hits
    add('highlight-count/denom-zero', 'highlight-count',
        {'a': s1_p, 'b': s5_p, 'want': list(edge), 'edge_ink': list(edge), 'viewport': [0, 0, HW, HH]})
    # viewport larger than image / negative origin
    add('highlight-count/viewport-large', 'highlight-count',
        {'a': s1_p, 'b': s5_p, 'want': list(want), 'edge_ink': list(edge), 'viewport': [-3, -2, 40, 40]})

    # ---------------- palette-counts ----------------
    PW, PH = 10, 8
    pp = [(241, 238, 231)] * (PW * PH)

    def pset(x, y, c):
        pp[y * PW + x] = c

    pset(2, 1, (78, 121, 167))
    pset(3, 1, (78, 121, 167))
    pset(4, 1, (79, 123, 165))      # +1, +2, -2 -> match m1
    pset(5, 1, (78, 121, 170))      # +3 blue -> no match m1
    pset(6, 1, (76, 119, 165))      # -2 each -> match m1
    pset(2, 2, (255, 0, 255))       # magenta painted by exclusion (once exclusions applied)
    pset(3, 2, (254, 1, 254))       # within 2 of m2
    pset(4, 2, (253, 0, 255))       # within 2 of m2
    pset(5, 2, (9, 9, 9))           # no match
    pset(0, 0, (78, 121, 167))      # outside crop (viewport starts at 1,1)
    pset(7, 4, (254, 1, 254))       # in crop, matches m2
    pset(1, 1, (78, 121, 167))      # in crop corner
    pal_a = os.path.join(fix, 'pal_a.png')
    save_rgb(pal_a, PW, PH, pp)
    pal_mats = [['m1', 78, 121, 167], ['m2', 254, 1, 254], ['m3', 78, 121, 167],
                ['m3', 100, 100, 100], ['m4', 1, 2, 3]]
    add('palette-counts/basic', 'palette-counts',
        {'png': pal_a, 'viewport': [1, 1, 9, 7], 'exclusions': [[3, 2, 5, 4], [0, 0, 2, 2]],
         'materials': pal_mats})
    add('palette-counts/no-exclusions', 'palette-counts',
        {'png': pal_a, 'viewport': [1, 1, 9, 7], 'exclusions': [], 'materials': pal_mats})
    add('palette-counts/viewport-clipped', 'palette-counts',
        {'png': pal_a, 'viewport': [-2, -1, 12, 10], 'exclusions': [[0, 0, 2, 2]], 'materials': pal_mats})
    add('palette-counts/exclusion-inverted', 'palette-counts',
        {'png': pal_a, 'viewport': [1, 1, 9, 7], 'exclusions': [[5, 2, 3, 4]], 'materials': pal_mats},
        expect='both_error')
    add('palette-counts/exclusion-outside-crop', 'palette-counts',
        {'png': pal_a, 'viewport': [1, 1, 9, 7], 'exclusions': [[0, 0, 1, 1]], 'materials': pal_mats},
        expect='both_error')
    add('palette-counts/crop-inverted', 'palette-counts',
        {'png': pal_a, 'viewport': [5, 1, 3, 7], 'exclusions': [], 'materials': pal_mats},
        expect='both_error')
    add('palette-counts/crop-empty', 'palette-counts',
        {'png': pal_a, 'viewport': [3, 1, 3, 7], 'exclusions': [], 'materials': pal_mats})
    add('palette-counts/crop-empty-with-exclusion', 'palette-counts',
        {'png': pal_a, 'viewport': [3, 1, 3, 7], 'exclusions': [[3, 2, 5, 4]], 'materials': pal_mats},
        expect='both_error')

    # ---------------- grey-indicator ----------------
    gw, gh = 8, 6
    gpx = [(241, 238, 231)] * (gw * gh)
    want = (47, 127, 209)

    def gset(x, y, c):
        gpx[y * gw + x] = c

    gset(0, 0, want)
    gset(1, 0, (want[0] + 6, want[1] - 6, want[2]))
    gset(2, 0, (want[0] - 6, want[1], want[2] + 6))
    gset(3, 0, (want[0] + 7, want[1], want[2]))          # 7 > 6 -> not counted
    gset(4, 0, (want[0], want[1], want[2] - 7))
    gset(5, 0, (0, 0, 0))
    gset(6, 0, (255, 255, 255))
    gset(7, 0, (1, 2, 3))
    gset(0, 5, (100, 150, 200))
    g_png = os.path.join(fix, 'grey_src.png')
    save_rgb(g_png, gw, gh, gpx)
    add('grey-indicator/basic', 'grey-indicator', {'png': g_png, 'want': list(want), 'grey_out': '{grey_out}'})
    add('grey-indicator/no-grey-out', 'grey-indicator', {'png': g_png, 'want': list(want)})
    add('grey-indicator/tol-0', 'grey-indicator', {'png': g_png, 'want': list(want), 'tol': 0})
    add('grey-indicator/tol-16', 'grey-indicator', {'png': g_png, 'want': list(want), 'tol': 16})

    # ---------------- text-ink ----------------
    tw, th = 10, 8
    tpx = [(241, 238, 231)] * (tw * th)
    bg = (241, 238, 231)
    col = (27, 34, 42)

    def tset(x, y, c):
        tpx[y * tw + x] = c

    tset(2, 2, (0, 0, 0))
    tset(3, 2, (bg[0] - 16, bg[1], bg[2]))       # diff bg == 16 -> not ink
    tset(4, 2, (bg[0] - 17, bg[1], bg[2]))       # diff bg 17, diff col > 16 -> ink
    tset(5, 2, col)                               # diff col 0 -> not ink
    tset(6, 2, (col[0] + 16, col[1], col[2]))    # diff col == 16 -> not ink
    tset(7, 2, (col[0] + 17, col[1], col[2]))    # diff col 17 and diff bg > 16 -> ink
    t_png = os.path.join(fix, 'text_src.png')
    save_rgb(t_png, tw, th, tpx)
    items = [
        {'id': 'row2', 'x0': 2, 'y0': 2, 'x1': 7, 'y1': 3, 'bg': list(bg), 'col': list(col)},
        {'id': 'row2-wide', 'x0': 2, 'y0': 2, 'x1': 8, 'y1': 3, 'bg': list(bg), 'col': list(col)},
        {'id': 'empty', 'x0': 3, 'y0': 2, 'x1': 3, 'y1': 3, 'bg': list(bg), 'col': list(col)},
        {'id': 'inverted', 'x0': 5, 'y0': 2, 'x1': 2, 'y1': 3, 'bg': list(bg), 'col': list(col)},
        {'id': 'pad-left', 'x0': -1, 'y0': 0, 'x1': 2, 'y1': 1, 'bg': list(bg), 'col': list(col)},
        {'id': 'whole', 'x0': 0, 'y0': 0, 'x1': tw, 'y1': th, 'bg': list(bg), 'col': list(col)},
        {'id': 'other-col', 'x0': 2, 'y0': 2, 'x1': 7, 'y1': 3, 'bg': list(bg), 'col': [0, 0, 0]},
    ]
    add('text-ink/basic', 'text-ink', {'png': t_png, 'items': items})

    # ---------------- svg-colour-scan ----------------
    svg1 = os.path.join(fix, 'scan1.svg')
    with open(svg1, 'w', encoding='utf-8', newline='\n') as fh:
        fh.write(
            '<svg xmlns="http://www.w3.org/2000/svg">\n'
            '<rect fill="#1b222a" stroke="#4B5560" stroke-width="1"/>\n'
            '<path d="M 0 0 L 1 1" stroke="#4b5560" fill="none"/>\n'
            '<g data-fill="#AABBCC" fill-colour="#123456" xfill="#00ff88"/>\n'
            '<line stroke="#abcdef" stroke="#ABCDEF"/>\n'
            '<text fill="#ABCDEFDD" stroke="#12345" fill="#1234567" stroke="#123456"/>\n'
            'fill="fill="#112233" <use stroke="#112233" />\n'
            '<rect fill="#aAbBcC"/><rect fill="#AAbbcc"/>\n'
            '<rect fill="#FF00FF"/>\n'
            '</svg>\n')
    svg2 = os.path.join(fix, 'scan2.svg')
    with open(svg2, 'w', encoding='utf-8', newline='\r\n') as fh:
        fh.write('<svg>\r\n<polygon fill="#4E79A7" stroke="#FFFFFF"/>\r\n'
                 '<path stroke="#ffffff" stroke="#FFFFFF"/>\r\n</svg>\r\n')
    add('svg-colour-scan/two-files', 'svg-colour-scan', {'files': [svg1, svg2]})
    add('svg-colour-scan/single', 'svg-colour-scan', {'files': [svg1]})
    add('svg-colour-scan/empty-list', 'svg-colour-scan', {'files': []})
    # invalid UTF-8: Python open(..., encoding='utf-8').read() raises UnicodeDecodeError
    bad = os.path.join(fix, 'bad_utf8.svg')
    save_bytes(bad, b'<svg fill="#AABBCC">\xff\xfe</svg>')
    add('svg-colour-scan/invalid-utf8', 'svg-colour-scan', {'files': [bad]}, expect='both_error')

    return cases


# ---------------------------------------------------------------------------
# real artefacts (committed goldens, or a harness output directory)
# ---------------------------------------------------------------------------

def viewer_overlay_device_rects(layout, dpr):
    """Copied from scripts/design-eval.py viewer_overlay_device_rects."""
    out = []
    if not layout:
        return out
    for reg in layout.get('regions', []):
        if reg['id'] == 'legend':
            rx = reg['rect_px']
            out.append((int(math.floor(rx[0] * dpr)), int(math.floor(rx[1] * dpr)),
                        int(math.ceil((rx[0] + rx[2]) * dpr)), int(math.ceil((rx[1] + rx[3]) * dpr))))
    return out


def layout_viewport_rect(layout):
    for reg in layout['regions']:
        if reg['id'] == 'viewport':
            return reg['rect_px']
    return None


def viewport_overlays(layout):
    """Viewport-relative rects (x, y, w, h) of legend and tooltip."""
    vp = layout_viewport_rect(layout)
    out = []
    for reg in layout['regions']:
        if reg['id'] in ('legend', 'tooltip'):
            rx = reg['rect_px']
            out.append((rx[0] - vp[0], rx[1] - vp[1], rx[2], rx[3]))
    return out


def overlay_rects_phys(layout, dpr):
    """Highlight section's overlay_rects_phys(rec)."""
    out = []
    for reg in layout['regions']:
        if reg['id'] in ('legend', 'tooltip'):
            rx = reg['rect_px']
            out.append((int(math.floor(rx[0] * dpr)) - 1, int(math.floor(rx[1] * dpr)) - 1,
                        int(math.ceil((rx[0] + rx[2]) * dpr)) + 1, int(math.ceil((rx[1] + rx[3]) * dpr)) + 1))
    return out


def expected_colour_for(building, hit):
    """Copied from scripts/design-eval.py expected_colour_for."""
    mid = hit['material_id']
    if mid == 'not claimed' or not mid:
        base = ref.viewer_rgb('#B9C0C7')
    else:
        base = None
        palette = ref.viewer_palette_for([m['id'] for m in building.get('materials', [])])
        for (colour, _slot), m in zip(palette, building.get('materials', [])):
            if m['id'] == mid:
                base = ref.viewer_rgb(colour)
                break
        if base is None:
            return None
    if '/beyond-cut/' in hit['item_id']:
        base = tuple(int(round(c + (255 - c) * 0.55)) for c in base)
    return base


def real_cases(td, project_root, out_dir):
    """Cases on real artefacts. `out_dir` None -> committed goldens and docs."""
    cases = []
    fix = os.path.join(td, 'realfix')
    os.makedirs(fix, exist_ok=True)

    fx_path = os.path.join(project_root, 'examples', 'design-eval', 'viewer', 'manifest.json')
    building_by_state = {}
    dpr_by_state = {}
    if os.path.exists(fx_path):
        with open(fx_path, encoding='utf-8') as fh:
            fx = json.load(fh)
        for st in fx.get('states', []):
            building_by_state[st['id']] = os.path.join(project_root, st['building'].replace('/', os.sep))
            dpr_by_state[st['id']] = st.get('dpr', 1)

    if out_dir:
        viewer_dir = os.path.join(out_dir, 'viewer', 'run1')
        regen_dir = os.path.join(out_dir, 'regen')
        source = 'harness-out:' + out_dir
    else:
        viewer_dir = os.path.join(project_root, 'docs', 'design-eval', 'goldens', 'viewer')
        regen_dir = os.path.join(project_root, 'docs')
        source = 'committed-goldens'

    def add(name, sub, req, expect='equal'):
        cases.append({'name': 'real/' + name, 'sub': sub, 'req': req, 'expect': expect})

    def state_files(sid):
        png = os.path.join(viewer_dir, sid + '.png')
        lay = os.path.join(viewer_dir, sid + '.layout.json')
        man = os.path.join(viewer_dir, sid + '.manifest.json')
        if not (os.path.exists(png) and os.path.exists(lay)):
            return None
        return {'png': png, 'layout': json.load(open(lay, encoding='utf-8')),
                'manifest': json.load(open(man, encoding='utf-8')) if os.path.exists(man) else None,
                'layout_path': lay, 'manifest_path': man}

    available = sorted(f[:-4] for f in os.listdir(viewer_dir) if f.endswith('.png')) if os.path.isdir(viewer_dir) else []
    available = [s for s in available if os.path.exists(os.path.join(viewer_dir, s + '.layout.json'))]

    def have(sid):
        return sid in available

    # ---------------- png-diff on real viewer PNGs ----------------
    pairs = [('S1-idle-ortho-office', 'S1-idle-ortho-office'),
             ('S1-idle-ortho-office', 'S5-hover-office'),
             ('S1-idle-ortho-office', 'S2-idle-persp-house'),
             ('S4-section-clip-house', 'S6-selected-single-office'),
             ('S1-idle-ortho-office', 'S13-dpr2-s1-idle-ortho-office')]
    for a_sid, b_sid in pairs:
        if have(a_sid) and have(b_sid):
            a = state_files(a_sid)
            b = state_files(b_sid)
            add('png-diff/%s-vs-%s' % (a_sid, b_sid), 'png-diff',
                {'a': a['png'], 'b': b['png'], 'diff_out': '{diff_out}'})
    if have('S1-idle-ortho-office') and have('S5-hover-office'):
        s1 = state_files('S1-idle-ortho-office')
        s5 = state_files('S5-hover-office')
        dpr = dpr_by_state.get('S1-idle-ortho-office', 1)
        ex = viewer_overlay_device_rects(s1['layout'], dpr) + viewer_overlay_device_rects(s5['layout'], dpr)
        add('png-diff/S1-vs-S5-exclude-overlays', 'png-diff',
            {'a': s1['png'], 'b': s5['png'], 'exclude': [list(r) for r in ex], 'diff_out': '{diff_out}'})

    # ---------------- highlight-count S1 vs S5 ----------------
    if have('S1-idle-ortho-office') and have('S5-hover-office'):
        s1 = state_files('S1-idle-ortho-office')
        s5 = state_files('S5-hover-office')
        bld_path = building_by_state.get('S5-hover-office')
        pick = (s5['manifest'] or {}).get('pick')
        if bld_path and os.path.exists(bld_path) and pick:
            building = json.load(open(bld_path, encoding='utf-8'))
            want = expected_colour_for(building, pick)
            if want is not None:
                dpr = dpr_by_state.get('S1-idle-ortho-office', 1)
                vp = layout_viewport_rect(s1['layout'])
                vx0 = int(round(vp[0] * dpr)); vy0 = int(round(vp[1] * dpr))
                vx1 = int(round((vp[0] + vp[2]) * dpr)); vy1 = int(round((vp[1] + vp[3]) * dpr))
                excluded = overlay_rects_phys(s1['layout'], dpr) + overlay_rects_phys(s5['layout'], dpr)
                add('highlight-count/S1-S5', 'highlight-count',
                    {'a': s1['png'], 'b': s5['png'], 'want': list(want),
                     'edge_ink': list(ref.viewer_rgb(ref.VIEWER_EDGE_INK)),
                     'viewport': [vx0, vy0, vx1, vy1],
                     'excluded': [list(r) for r in excluded]})

    # ---------------- palette-counts on real captures ----------------
    for sid in ('S1-idle-ortho-office', 'S2-idle-persp-house', 'S4-section-clip-house',
                'S8-legend-open-many-materials'):
        if not have(sid):
            continue
        st = state_files(sid)
        bld_path = building_by_state.get(sid)
        if not bld_path or not os.path.exists(bld_path):
            continue
        building = json.load(open(bld_path, encoding='utf-8'))
        mats = [m['id'] for m in building.get('materials', [])]
        pal = ref.viewer_palette_for(mats)
        materials = [[m, *ref.viewer_rgb(hx)] for m, (hx, _slot) in zip(mats, pal)]
        layout = st['layout']
        dpr = dpr_by_state.get(sid, layout.get('viewport', {}).get('dpr', 1))
        vp = layout_viewport_rect(layout)
        vx0 = int(round(vp[0] * dpr)); vy0 = int(round(vp[1] * dpr))
        vx1 = int(round((vp[0] + vp[2]) * dpr)); vy1 = int(round((vp[1] + vp[3]) * dpr))
        overlays = viewport_overlays(layout)
        ex = [(int(math.floor((vp[0] + x) * dpr)) - 1, int(math.floor((vp[1] + y) * dpr)) - 1,
               int(math.ceil((vp[0] + x + w) * dpr)) + 1, int(math.ceil((vp[1] + y + h) * dpr)) + 1)
              for (x, y, w, h) in overlays]
        add('palette-counts/%s' % sid, 'palette-counts',
            {'png': st['png'], 'viewport': [vx0, vy0, vx1, vy1],
             'exclusions': [list(r) for r in ex], 'materials': materials})

    # ---------------- grey-indicator on real captures ----------------
    for sid, token in (('S4-section-clip-house', ref.VIEWER_CLIP),
                       ('S5-hover-office', ref.VIEWER_HOVER),
                       ('S6-selected-single-office', ref.VIEWER_SELECTED)):
        if not have(sid):
            continue
        st = state_files(sid)
        add('grey-indicator/%s' % sid, 'grey-indicator',
            {'png': st['png'], 'want': list(ref.viewer_rgb(token)), 'grey_out': '{grey_out}'})

    # ---------------- text-ink on real captures ----------------
    for sid in ('S1-idle-ortho-office', 'S5-hover-office', 'S14-long-material-name',
                'S13-dpr2-s1-idle-ortho-office'):
        if not have(sid):
            continue
        st = state_files(sid)
        layout = st['layout']
        dpr = dpr_by_state.get(sid, layout.get('viewport', {}).get('dpr', 1))
        with Image.open(st['png']) as im:
            W, H = im.size
        items = []
        for t in layout['texts']:
            if not t['text'].strip():
                continue
            if t['rect_px'][2] < 0.5 or t['rect_px'][3] < 0.5:
                continue
            x0 = max(0, int(math.floor(t['rect_px'][0] * dpr)) - 1)
            y0 = max(0, int(math.floor(t['rect_px'][1] * dpr)) - 1)
            x1 = min(W, int(math.ceil((t['rect_px'][0] + t['rect_px'][2]) * dpr)) + 1)
            y1 = min(H, int(math.ceil((t['rect_px'][1] + t['rect_px'][3]) * dpr)) + 1)
            bg = ref.viewer_rgb(ref.viewer_text_backing(layout, t['id']))
            col = ref.viewer_rgb(t['colour'])
            items.append({'id': t['id'], 'x0': x0, 'y0': y0, 'x1': x1, 'y1': y1,
                          'bg': list(bg), 'col': list(col)})
        if items:
            add('text-ink/%s' % sid, 'text-ink', {'png': st['png'], 'items': items})

    # ---------------- svg-colour-scan on real SVG files ----------------
    if out_dir:
        svgs = sorted(glob.glob(os.path.join(regen_dir, '**', '*.svg'), recursive=True))
    else:
        svgs = []
        for sub in ('renders', 'schedules'):
            d = os.path.join(project_root, 'docs', sub)
            if os.path.isdir(d):
                svgs += sorted(glob.glob(os.path.join(d, '*.svg')))
        ex_dir = os.path.join(project_root, 'examples')
        svgs += sorted(glob.glob(os.path.join(ex_dir, '**', '*.svg'), recursive=True))
    if svgs:
        add('svg-colour-scan/all', 'svg-colour-scan', {'files': svgs})
        add('svg-colour-scan/first-half', 'svg-colour-scan', {'files': svgs[:max(1, len(svgs) // 2)]})

    return cases, source


# ---------------------------------------------------------------------------
# driver
# ---------------------------------------------------------------------------

def materialise(req, td, side):
    """Replace '{diff_out}' / '{grey_out}' placeholders with per-side paths."""
    out = json.loads(json.dumps(req))
    for key in ('diff_out', 'grey_out'):
        if key in out and out[key] == '{%s}' % key:
            out[key] = os.path.join(td, '%s_%s' % (side, key + '.png'))
    return out


def run_case(case, exe, td):
    name = case['name']
    sub = case['sub']
    expect = case.get('expect', 'equal')
    cdir = tempfile.mkdtemp(prefix='case-', dir=td)
    req_rust = materialise(case['req'], cdir, 'rust')
    req_py = materialise(case['req'], cdir, 'py')
    req_rust_path = os.path.join(cdir, 'request.json')
    resp_rust_path = os.path.join(cdir, 'response.json')
    with open(req_rust_path, 'w', encoding='utf-8') as fh:
        json.dump(req_rust, fh)

    proc = subprocess.run([exe, sub, req_rust_path, resp_rust_path],
                          capture_output=True, text=True, timeout=600)
    rust_ok = proc.returncode == 0
    rust_resp = None
    if rust_ok:
        try:
            rust_resp = json.load(open(resp_rust_path, encoding='utf-8'))
        except Exception as e:
            return False, 'rust response unreadable: %s' % e

    try:
        py_resp = ref.REFERENCE[sub](req_py)
        py_err = None
    except Exception as e:
        py_resp = None
        py_err = '%s: %s' % (type(e).__name__, e)

    if expect == 'rust_error':
        if rust_ok:
            return False, 'expected evalkit error, got success: %s' % json.dumps(rust_resp)[:200]
        return True, 'rust error (expected): %s' % proc.stderr.strip()[:120]

    if expect == 'both_error':
        if py_err is None:
            return False, 'internal: python reference did not raise for a both_error case'
        if rust_ok:
            return False, 'python raised (%s) but rust succeeded: %s' % (py_err, json.dumps(rust_resp)[:200])
        return True, 'both error (python %s; rust %s)' % (py_err[:80], proc.stderr.strip()[:100])

    # expect equal
    if py_err is not None:
        return False, 'python reference raised: %s' % py_err
    if not rust_ok:
        return False, 'rust failed (%d): %s' % (proc.returncode, proc.stderr.strip()[:300])
    ok, msg = deep_equal(py_resp, rust_resp)
    if not ok:
        return False, msg
    # Written PNGs must match pixel for pixel (as Pillow reads them).
    for key in ('diff_out', 'grey_out'):
        py_path = req_py.get(key)
        if not py_path:
            continue
        rust_path = req_rust.get(key)
        py_exists = os.path.exists(py_path)
        rust_exists = os.path.exists(rust_path)
        if py_exists != rust_exists:
            if py_exists and not rust_exists and key == 'diff_out' and py_resp.get('changed', 0) == 0:
                continue  # Python only writes the diff mask when changed > 0
            return False, '%s written by %s only' % (key, 'python' if py_exists else 'rust')
        if py_exists:
            okp, msgp = compare_l_png(py_path, rust_path)
            if not okp:
                return False, '%s PNG: %s' % (key, msgp)
    return True, ''


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--exe', default=os.path.join(ROOT, 'tools', 'evalkit', 'target', 'release', 'evalkit.exe'))
    ap.add_argument('--synthetic', action='store_true', help='run synthetic cases only')
    ap.add_argument('--real', action='store_true', help='run real-artefact cases only')
    ap.add_argument('--out-dir', default=None,
                    help='harness output directory (expects viewer/run1 captures and regen/ SVGs)')
    ap.add_argument('--keep', action='store_true', help='keep the temporary fixture directory')
    args = ap.parse_args(argv)

    if not os.path.exists(args.exe):
        sys.stderr.write('evalkit binary not found: %s\n(build: cargo build --release --offline --manifest-path tools/evalkit/Cargo.toml)\n' % args.exe)
        return 2

    td = tempfile.mkdtemp(prefix='evalkit-compare-')
    try:
        cases = []
        sources = []
        if not args.real:
            cases += synthetic_cases(td)
            sources.append('synthetic')
        if not args.synthetic:
            real, src = real_cases(td, ROOT, args.out_dir)
            cases += real
            sources.append(src)

        rows = []
        failed = 0
        for case in cases:
            ok, detail = run_case(case, args.exe, td)
            rows.append((ok, case['name'], case['sub'], detail))
            if not ok:
                failed += 1

        width = max(len(r[1]) for r in rows) if rows else 10
        print('evalkit vs Python reference  (%s)' % ', '.join(sources))
        print('-' * (width + 20))
        last_sub = None
        per_sub = {}
        for ok, name, sub, detail in rows:
            if sub != last_sub:
                print('[%s]' % sub)
                last_sub = sub
            per_sub.setdefault(sub, [0, 0])
            per_sub[sub][0 if ok else 1] += 1
            status = 'OK  ' if ok else 'FAIL'
            line = '  %s %-*s' % (status, width, name)
            if detail and not ok:
                line += '   ' + detail
            print(line)
        print('-' * (width + 20))
        for sub in per_sub:
            p, f = per_sub[sub]
            print('  %-20s %d passed, %d failed' % (sub, p, f))
        print('TOTAL: %d cases, %d passed, %d failed' % (len(rows), len(rows) - failed, failed))
        if args.keep:
            print('kept:', td)
            return 1 if failed else 0
        return 1 if failed else 0
    finally:
        if not args.keep:
            shutil.rmtree(td, ignore_errors=True)


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
