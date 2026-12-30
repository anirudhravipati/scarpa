"""Python reference for evalkit kernels.

Each function below is a copy of the matching code in
scripts/design-eval.py at PR #26 head 1147d48 (the harness the evalkit
kernels port), wrapped to take the same request JSON evalkit takes and to
return the same response JSON evalkit returns. Where the harness code is a
fragment inside a larger function, the fragment's exact expressions are kept
verbatim; only the surrounding plumbing (reading the request dict, building
the response dict) is new.

This module is the oracle for tools/evalkit/tests/compare.py and is also
usable by hand:

    python py_reference.py <subcommand> <request.json> <response.json>

Requires Python 3.14 and Pillow 12.3.0 (the harness environment).
"""

import json
import math
import re
import sys

from PIL import Image, ImageChops, ImageDraw

VIEWER_EDGE_INK = '#20262C'
VIEWER_FIELD = '#F1EEE7'
VIEWER_PANEL = '#FFFFFF'
VIEWER_BACKING = {'top-strip': VIEWER_PANEL, 'status-bar': VIEWER_PANEL, 'legend': VIEWER_PANEL,
                  'tooltip': VIEWER_FIELD, 'viewport': VIEWER_FIELD, 'clip-control': VIEWER_PANEL}
VIEWER_PALETTE = ['#4E79A7', '#F28E2B', '#59A14F', '#E15759', '#B07AA1', '#76B7B2', '#D9B41F', '#9C755F',
                  '#7F9F3A', '#D37295', '#5B8FC7', '#C25B2A', '#8E7CC3', '#2F8E8E', '#B6992D', '#A4576E']
VIEWER_HOVER = '#2F7FD1'
VIEWER_SELECTED = '#8E2A1E'
VIEWER_CLIP = '#7C3AED'


def pillow():
    from PIL import Image as _Image
    return _Image


def viewer_rgb(hex_colour):
    h = hex_colour.lstrip('#')
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16))


def viewer_diff_rgb(a, b):
    return max(abs(a[0] - b[0]), abs(a[1] - b[1]), abs(a[2] - b[2]))


def viewer_palette_for(ids):
    """Independent reimplementation of the Scene palette assignment (harness helper
    used by the caller to build the `want` colour and palette materials)."""
    used = set()
    out = []
    for mid in ids:
        h = 2166136261
        for b in mid.encode('utf-8'):
            h = ((h * 31) + b) & 4294967295
        preferred = h % 16
        chosen = preferred
        if preferred in used:
            for step in range(1, 16):
                cand = (preferred + step) % 16
                if cand not in used:
                    used.add(cand)
                    chosen = cand
                    break
        else:
            used.add(preferred)
        out.append((VIEWER_PALETTE[chosen], chosen))
    return out


def viewer_region_of_text(tid):
    for prefix, region in (('top.', 'top-strip'), ('status.', 'status-bar'), ('clip.', 'clip-control'),
                           ('legend.', 'legend'), ('tooltip.', 'tooltip'), ('viewport.', 'viewport')):
        if tid.startswith(prefix):
            return region
    return None


def viewer_text_backing(layout, tid):
    region_id = viewer_region_of_text(tid)
    if region_id == 'clip-control':
        return VIEWER_PANEL
    return VIEWER_BACKING.get(region_id, VIEWER_FIELD)


# ---------------------------------------------------------------------------
# 1. png-diff: viewer_png_diff (lines ~978-1000) + diff_png_pure (~729-748)
# ---------------------------------------------------------------------------

def png_diff(req):
    a = Image.open(req['a']).convert('RGB')
    b = Image.open(req['b']).convert('RGB')
    if a.size != b.size:
        return {'size_mismatch': True, 'size_a': list(a.size), 'size_b': list(b.size),
                'changed': -1, 'total': -1, 'pct': 100.0,
                'boxes': [list(a.size), list(b.size)]}
    tol = req.get('tol', 2)
    diff = ImageChops.difference(a, b)
    r, g, bl = diff.split()
    worst = ImageChops.lighter(ImageChops.lighter(r, g), bl)
    mask = worst.point(lambda v: 255 if v > tol else 0)
    exclude = req.get('exclude') or []
    if exclude:
        draw = ImageDraw.Draw(mask)
        for (x0, y0, x1, y1) in exclude:
            draw.rectangle([max(0, int(x0)), max(0, int(y0)),
                            min(a.size[0] - 1, int(x1) - 1), min(a.size[1] - 1, int(y1) - 1)], fill=0)
    changed = mask.histogram()[255]
    total = a.size[0] * a.size[1]
    bbox = mask.getbbox()
    if changed > 0 and req.get('diff_out'):
        mask.save(req['diff_out'])
    return {'size_mismatch': False, 'size_a': list(a.size), 'size_b': list(b.size),
            'changed': changed, 'total': total, 'pct': 100.0 * changed / total,
            'boxes': [list(bbox)] if bbox else []}


# ---------------------------------------------------------------------------
# 2. highlight-count: P10-05 highlight pixel section (lines ~2257-2360)
# ---------------------------------------------------------------------------

def highlight_count(req):
    a = Image.open(req['a']).convert('RGB')
    b = Image.open(req['b']).convert('RGB')
    if a.size != b.size:
        return {'mask_px': 0, 'differing': 0, 'inside_colour_mask_plus1': 0,
                'outside_mask_plus2': 0, 'inside_share': 0.0, 'size_mismatch': True}
    want = tuple(req['want'])
    edge_ink = tuple(req['edge_ink'])
    vx0, vy0, vx1, vy1 = req['viewport']
    excluded = req.get('excluded')
    if excluded is None:
        excluded = req.get('excluded_rects') or []
    excluded = [tuple(r) for r in excluded]
    pa = a.load()
    pb = b.load()
    W, H = a.size

    def excluded_px(xx, yy):
        if not (vx0 <= xx < vx1 and vy0 <= yy < vy1):
            return True
        for (x0, y0, x1, y1) in excluded:
            if x0 <= xx < x1 and y0 <= yy < y1:
                return True
        return False

    # Same loop as the harness. Pixels outside the viewport are excluded_px ==
    # True and the harness skips rows outside the viewport before the inner
    # loop, so iterating only the clipped viewport rectangle visits exactly the
    # non-excluded candidates (an equivalent, faster traversal of the same
    # predicate).
    mask = [[False] * W for _ in range(H)]
    mask_px = 0
    for yy in range(max(0, vy0), min(H, vy1)):
        for xx in range(max(0, vx0), min(W, vx1)):
            if excluded_px(xx, yy):
                continue
            c = pa[xx, yy]
            hit_mask = (c == want)
            if not hit_mask and viewer_diff_rgb(c, want) > 2:
                span = [want[k] - edge_ink[k] for k in range(3)]
                denom = sum(s * s for s in span)
                if denom > 0:
                    cov = sum((want[k] - c[k]) * span[k] for k in range(3)) / denom
                    if 0.15 <= cov <= 1.04 and all(abs(c[k] - (want[k] * (1.0 - cov) + edge_ink[k] * cov)) <= 4 for k in range(3)):
                        hit_mask = True
            if hit_mask:
                mask[yy][xx] = True
                mask_px += 1

    def near_mask(xx, yy, radius):
        for dy in range(-radius, radius + 1):
            ny = yy + dy
            if ny < 0 or ny >= H:
                continue
            for dx in range(-radius, radius + 1):
                nx = xx + dx
                if nx < 0 or nx >= W:
                    continue
                if mask[ny][nx]:
                    return True
        return False

    diff_count = 0
    inside = 0
    outside = 0
    for yy in range(max(0, vy0), min(H, vy1)):
        for xx in range(max(0, vx0), min(W, vx1)):
            if excluded_px(xx, yy):
                continue
            if pa[xx, yy] != pb[xx, yy]:
                diff_count += 1
                if near_mask(xx, yy, 1):
                    inside += 1
                elif not near_mask(xx, yy, 2):
                    outside += 1
    return {'mask_px': mask_px, 'differing': diff_count, 'inside_colour_mask_plus1': inside,
            'outside_mask_plus2': outside,
            'inside_share': (100.0 * inside / diff_count) if diff_count else 0.0,
            'size_mismatch': False}


# ---------------------------------------------------------------------------
# 3. palette-counts: P10-04 palette interior pixel loop (lines ~2023-2058)
# ---------------------------------------------------------------------------

def palette_counts(req):
    im = Image.open(req['png']).convert('RGB')
    vx0, vy0, vx1, vy1 = req['viewport']
    materials = req['materials']
    mats = [m[0] for m in materials]
    want_by_mat = {}
    for m in materials:
        want_by_mat[m[0]] = (int(m[1]), int(m[2]), int(m[3]))
    crop = im.crop((vx0, vy0, vx1, vy1))
    draw = ImageDraw.Draw(crop)
    for (x0, y0, x1, y1) in (req.get('exclusions') or []):
        draw.rectangle([max(0, x0 - vx0), max(0, y0 - vy0),
                        min(crop.size[0] - 1, x1 - 1 - vx0), min(crop.size[1] - 1, y1 - 1 - vy0)],
                       fill=(255, 0, 255))
    counts = {m: 0 for m in mats}
    colours = crop.getcolors(1 << 24)
    if colours is None:
        raise TypeError("'NoneType' object is not iterable (getcolors returned None: > 2**24 colours)")
    for (n, c) in colours:
        for m, want in want_by_mat.items():
            if abs(c[0] - want[0]) <= 2 and abs(c[1] - want[1]) <= 2 and abs(c[2] - want[2]) <= 2:
                counts[m] += n
    return {'counts': counts}


# ---------------------------------------------------------------------------
# 4. grey-indicator: P10-10 indicator-pixel loop (lines ~2925-2955)
# ---------------------------------------------------------------------------

def grey_indicator(req):
    im = Image.open(req['png']).convert('RGB')
    want = tuple(req['want'])
    tol = req.get('tol', 6)
    px = im.load()
    W, H = im.size
    count = 0
    for yy in range(H):
        for xx in range(W):
            c = px[xx, yy]
            if viewer_diff_rgb(c, want) <= tol:
                count += 1
    written = False
    grey_out = req.get('grey_out')
    if grey_out:
        grey = im.convert('L')
        grey.save(grey_out)
        written = True
    return {'count': count, 'grey_written': written}


# ---------------------------------------------------------------------------
# 5. text-ink: text_ink_problems pixel counting (lines ~1645-1670)
# ---------------------------------------------------------------------------

def text_ink(req):
    im = Image.open(req['png']).convert('RGB')
    out = {}
    for it in req['items']:
        bg = tuple(it['bg'])
        col = tuple(it['col'])
        x0, y0, x1, y1 = it['x0'], it['y0'], it['x1'], it['y1']
        ink = 0
        if x1 > x0 and y1 > y0:
            crop = im.crop((x0, y0, x1, y1))
            for px in (crop.get_flattened_data() if hasattr(crop, 'get_flattened_data') else crop.getdata()):
                if max(abs(px[0] - bg[0]), abs(px[1] - bg[1]), abs(px[2] - bg[2])) > 16 and max(abs(px[0] - col[0]), abs(px[1] - col[1]), abs(px[2] - col[2])) > 16:
                    ink += 1
        out[it['id']] = ink
    return {'ink': out}


# ---------------------------------------------------------------------------
# 6. svg-colour-scan: EV-C contrast scan (lines ~3645-3653)
# ---------------------------------------------------------------------------

def svg_colour_scan(req):
    stroke_colours = {}
    fill_colours = set()
    for path in req['files']:
        s = open(path, encoding='utf-8').read()
        for m in re.finditer(r'(?:fill)="(#[0-9A-Fa-f]{6})"', s):
            fill_colours.add(m.group(1).upper())
        for m in re.finditer(r'stroke="(#[0-9A-Fa-f]{6})"', s):
            c = m.group(1).upper()
            stroke_colours[c] = stroke_colours.get(c, 0) + 1
    return {'fill_colours': sorted(fill_colours), 'stroke_counts': stroke_colours}


REFERENCE = {
    'png-diff': png_diff,
    'highlight-count': highlight_count,
    'palette-counts': palette_counts,
    'grey-indicator': grey_indicator,
    'text-ink': text_ink,
    'svg-colour-scan': svg_colour_scan,
}


def main(argv):
    if len(argv) != 4 or argv[1] not in REFERENCE:
        sys.stderr.write('usage: py_reference.py <%s> <request.json> <response.json>\n'
                         % '|'.join(sorted(REFERENCE)))
        return 2
    sub, req_path, resp_path = argv[1], argv[2], argv[3]
    with open(req_path, encoding='utf-8') as fh:
        req = json.load(fh)
    resp = REFERENCE[sub](req)
    with open(resp_path, 'w', encoding='utf-8') as fh:
        json.dump(resp, fh)
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))
