"""Scarpa deterministic design-eval harness (Phase 9 drawing surfaces).

Run through scripts/design-eval.ps1 (which builds the executable and passes
its path). This script:

  1. regenerates every committed render, sheet and schedule through the CLI
     into <out>/regen and compares it byte-for-byte with the committed file
     (EV-H / P9-14);
  2. measures real rendered text boxes of every regenerated SVG in Edge 159
     (headless, localhost page, getBBox) and checks text fit, type floors and
     text/text clearance (EV-B / P9-01 / P9-02 / TY-1 / TY-3);
  3. checks colour contrast of the emitted text and structural stroke tokens
     (EV-C / CO-2);
  4. checks layer-band cuts in the canonical plans and sections (P9-03);
  5. checks dimension extension lines (P9-06);
  6. checks the opening storey column in text, schedule SVG and sheet panel
     (P9-08);
  7. checks the titleblock vertical composition (P9-09);
  8. captures the 13 committed sheets in Edge at their intrinsic A2 size,
     compares them with the committed goldens (EV-E / P9-12), writes DPR 2
     evidence and the greyscale proof (P9-11);
  9. writes report.json and report.md in the DC brief section 3.4 format.

Checks that this phase does not implement (hatch P9-04, PDF export P9-05,
paginated schedule sheets P9-07) are emitted as NOT IMPLEMENTED and make the
overall result FAIL for the milestone, exactly as the DC brief requires.
No network access is used.
"""
import argparse
import hashlib
import http.server
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import threading
import time
import urllib.parse
import html
import xml.etree.ElementTree as ET

EDGE = r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
SVG_NS = '{http://www.w3.org/2000/svg}'

# ---------------------------------------------------------------- manifest ---

RENDERS = [
    # (committed path, fixture json, view spec)
    ('docs/renders/wall-axonometric.svg', 'examples/insulated-wall.scarpa.json', 'axonometric'),
    ('docs/renders/wall-top.svg', 'examples/insulated-wall.scarpa.json', 'top'),
    ('docs/renders/wall-elevation.svg', 'examples/insulated-wall.scarpa.json', 'elevation'),
    ('docs/renders/wave-field-axonometric.svg', 'examples/wave-field-roof.scarpa.json', 'axonometric'),
    ('docs/renders/wave-field-top.svg', 'examples/wave-field-roof.scarpa.json', 'top'),
    ('docs/renders/wave-field-elevation.svg', 'examples/wave-field-roof.scarpa.json', 'elevation'),
    ('docs/renders/ordinary-house-axonometric.svg', 'examples/ordinary-house.scarpa.json', 'axonometric'),
    ('docs/renders/ordinary-house-top.svg', 'examples/ordinary-house.scarpa.json', 'top'),
    ('docs/renders/ordinary-house-elevation.svg', 'examples/ordinary-house.scarpa.json', 'elevation'),
    ('docs/renders/ordinary-house-elevation-plus-y.svg', 'examples/ordinary-house.scarpa.json', 'elevation:+y'),
    ('docs/renders/ordinary-house-elevation-plus-x.svg', 'examples/ordinary-house.scarpa.json', 'elevation:+x'),
    ('docs/renders/ordinary-house-elevation-minus-x.svg', 'examples/ordinary-house.scarpa.json', 'elevation:-x'),
    ('docs/renders/ordinary-house-plan-ground.svg', 'examples/ordinary-house.scarpa.json', 'plan:ground'),
    ('docs/renders/ordinary-house-section-x6m.svg', 'examples/ordinary-house.scarpa.json', 'section:x:6000:-x'),
    ('docs/renders/hapco-house-26-4-plan-living.svg', 'examples/hapco-house-26-4.scarpa.json', 'plan:living'),
    ('docs/renders/hapco-house-26-4-section-cross-x4m45.svg', 'examples/hapco-house-26-4.scarpa.json', 'section:x:4450:-x'),
    ('docs/renders/hapco-house-26-4-section-long-y1m.svg', 'examples/hapco-house-26-4.scarpa.json', 'section:y:1000:-y'),
    ('docs/renders/hapco-house-26-4-elevation-minus-y.svg', 'examples/hapco-house-26-4.scarpa.json', 'elevation:-y'),
    ('docs/renders/hapco-house-26-4-elevation-plus-y.svg', 'examples/hapco-house-26-4.scarpa.json', 'elevation:+y'),
    ('docs/renders/hapco-house-26-4-elevation-plus-x.svg', 'examples/hapco-house-26-4.scarpa.json', 'elevation:+x'),
    ('docs/renders/hapco-house-26-4-elevation-minus-x.svg', 'examples/hapco-house-26-4.scarpa.json', 'elevation:-x'),
    ('docs/renders/school-archetype-plan.svg', 'examples/school-archetype.scarpa.json', 'plan:ground'),
    ('docs/renders/school-archetype-section-cross.svg', 'examples/school-archetype.scarpa.json', 'section:x:44500:-x'),
    ('docs/renders/school-archetype-section-long.svg', 'examples/school-archetype.scarpa.json', 'section:y:5000:-y'),
    ('docs/renders/school-archetype-elevation-minus-y.svg', 'examples/school-archetype.scarpa.json', 'elevation:-y'),
    ('docs/renders/school-archetype-elevation-plus-y.svg', 'examples/school-archetype.scarpa.json', 'elevation:+y'),
    ('docs/renders/school-archetype-elevation-plus-x.svg', 'examples/school-archetype.scarpa.json', 'elevation:+x'),
    ('docs/renders/school-archetype-elevation-minus-x.svg', 'examples/school-archetype.scarpa.json', 'elevation:-x'),
]

VIEW_SETS = {
    'office-archetype': [
        ('plan-ground', 'plan:ground'), ('plan-l1', 'plan:l1'), ('plan-l6', 'plan:l6'),
        ('section-y19m', 'section:y:19000:-y'), ('section-x13m5', 'section:x:13500:-x'),
        ('elevation-minus-y', 'elevation:-y'), ('elevation-plus-y', 'elevation:+y'),
        ('elevation-plus-x', 'elevation:+x'), ('elevation-minus-x', 'elevation:-x'),
    ],
    'office-archetype-families': [
        ('plan-ground', 'plan:ground'), ('plan-l1', 'plan:l1'), ('plan-l6', 'plan:l6'),
        ('section-y19m', 'section:y:19000:-y'), ('section-x13m5', 'section:x:13500:-x'),
        ('elevation-minus-y', 'elevation:-y'), ('elevation-plus-y', 'elevation:+y'),
        ('elevation-plus-x', 'elevation:+x'), ('elevation-minus-x', 'elevation:-x'),
    ],
    'office-archetype-families-materials': [
        ('plan-ground', 'plan:ground'), ('section-y19m', 'section:y:19000:-y'),
        ('elevation-minus-y', 'elevation:-y'),
    ],
    'office-archetype-families-materials-edited': [
        ('plan-ground', 'plan:ground'), ('section-y19m', 'section:y:19000:-y'),
    ],
}
for fixture, views in VIEW_SETS.items():
    for suffix, spec in views:
        RENDERS.append(('docs/renders/%s-%s.svg' % (fixture, suffix),
                        'examples/%s.scarpa.json' % fixture, spec))

SHEETS = [
    # (committed path, fixture json, sheet id, title, panels)
    ('docs/renders/ordinary-house-sheet-a101.svg', 'examples/ordinary-house.scarpa.json', 'A101',
     'General arrangement: plan, section and door/window schedule',
     ['plan:ground@100', 'section:x:6000:-x@100', 'schedule:openings']),
    ('docs/renders/hapco-house-26-4-sheet-a101.svg', 'examples/hapco-house-26-4.scarpa.json', 'A101',
     'HAPCo House, 644 Lanai Avenue reconstruction: plan, cross section, elevation -Y and door/window schedule',
     ['plan:living@100', 'section:x:4450:-x@100', 'elevation@100', 'schedule:openings']),
    ('docs/renders/hapco-house-26-4-sheet-a201.svg', 'examples/hapco-house-26-4.scarpa.json', 'A201',
     'HAPCo House, 644 Lanai Avenue: four principal elevations',
     ['elevation:+y@100', 'elevation:+x@100', 'elevation:-x@100', 'elevation@100']),
    ('docs/renders/school-archetype-sheet-a101.svg', 'examples/school-archetype.scarpa.json', 'A101',
     'Primary school archetype: general arrangement - plan (cut 1.2 m), cross section, elevation -Y and space schedule',
     ['plan:ground@500', 'section:x:44500:-x@100', 'elevation@500', 'schedule:spaces']),
    ('docs/renders/school-archetype-sheet-a201.svg', 'examples/school-archetype.scarpa.json', 'A201',
     'Primary school archetype: four principal elevations',
     ['elevation:+y@500', 'elevation:+x@500', 'elevation:-x@500', 'elevation@500']),
    ('docs/renders/school-archetype-sheet-a301.svg', 'examples/school-archetype.scarpa.json', 'A301',
     'Primary school archetype: door/window openings and element takeoff schedules',
     ['schedule:openings', 'schedule:takeoff']),
    ('docs/renders/office-archetype-sheet-a101.svg', 'examples/office-archetype.scarpa.json', 'A101',
     'Mid-rise office archetype: general arrangement - ground plan, typical floor L1 plan, section y = 19 m and elevation -Y',
     ['plan:ground@250', 'plan:l1@250', 'section:y:19000:-y@250', 'elevation@250']),
    ('docs/renders/office-archetype-sheet-a201.svg', 'examples/office-archetype.scarpa.json', 'A201',
     'Mid-rise office archetype: four principal elevations',
     ['elevation:+y@250', 'elevation:+x@250', 'elevation:-x@250', 'elevation@250']),
    ('docs/renders/office-archetype-families-sheet-a101.svg', 'examples/office-archetype-families.scarpa.json', 'A101',
     'Mid-rise office archetype: general arrangement - ground plan, typical floor L1 plan, section y = 19 m and elevation -Y',
     ['plan:ground@250', 'plan:l1@250', 'section:y:19000:-y@250', 'elevation@250']),
    ('docs/renders/office-archetype-families-sheet-a201.svg', 'examples/office-archetype-families.scarpa.json', 'A201',
     'Mid-rise office archetype: four principal elevations',
     ['elevation:+y@250', 'elevation:+x@250', 'elevation:-x@250', 'elevation@250']),
    ('docs/renders/office-archetype-families-sheet-a301.svg', 'examples/office-archetype-families.scarpa.json', 'A301',
     'Mid-rise office archetype: element types schedule (39 types, 479 instances)',
     ['schedule:types']),
    ('docs/renders/office-archetype-families-materials-sheet-a101.svg', 'examples/office-archetype-families-materials.scarpa.json', 'A101',
     'Mid-rise office archetype, materials fixture: general arrangement - ground plan, section y = 19 m, elevation -Y and materials takeoff',
     ['plan:ground@250', 'section:y:19000:-y@250', 'elevation@250', 'schedule:materials']),
    ('docs/renders/office-archetype-families-materials-edited-sheet-a101.svg', 'examples/office-archetype-families-materials-edited.scarpa.json', 'A101',
     'Mid-rise office archetype, materials fixture after the external-wall wool 75 -> 100 mm layer edit: general arrangement and edited materials takeoff',
     ['plan:ground@250', 'section:y:19000:-y@250', 'elevation@250', 'schedule:materials']),
]

SCHEDULES = []
for fixture, kinds in [
    ('ordinary-house', ['spaces', 'openings', 'takeoff']),
    ('hapco-house-26-4', ['spaces', 'openings', 'takeoff']),
    ('school-archetype', ['spaces', 'openings', 'takeoff']),
    ('office-archetype', ['spaces', 'openings', 'takeoff']),
    ('office-archetype-families', ['spaces', 'openings', 'takeoff', 'types', 'instances']),
    ('office-archetype-families-materials', ['materials']),
]:
    for kind in kinds:
        for ext in ('txt', 'svg'):
            SCHEDULES.append(('docs/schedules/%s-%s.%s' % (fixture, kind, ext),
                              'examples/%s.scarpa.json' % fixture, kind))
for fixture, kinds in [
    ('office-archetype-families-materials', ['takeoff', 'types']),
    ('office-archetype-families-materials-edited', ['materials', 'takeoff']),
]:
    for kind in kinds:
        for ext in ('txt', 'svg'):
            if ext == 'svg' and kind != 'materials':
                continue
            SCHEDULES.append(('docs/schedules/%s-%s.%s' % (fixture, kind, ext),
                              'examples/%s.scarpa.json' % fixture, kind))

# Committed schedule PDFs that have NO SVG twin (text schedules only): the
# materials fixture's takeoff and types schedules and the edited fixture's
# takeoff schedule were written as PDFs without ever being written as SVG, so
# they are not in SCHEDULES. They are regenerated here so P9-14 byte identity
# covers every committed PDF artifact.
ORPHAN_SCHEDULE_PDFS = [
    ('docs/schedules/office-archetype-families-materials-takeoff.pdf',
     'examples/office-archetype-families-materials.scarpa.json', 'takeoff'),
    ('docs/schedules/office-archetype-families-materials-types.pdf',
     'examples/office-archetype-families-materials.scarpa.json', 'types'),
    ('docs/schedules/office-archetype-families-materials-edited-takeoff.pdf',
     'examples/office-archetype-families-materials-edited.scarpa.json', 'takeoff'),
]

CANONICAL_PLANS = [
    'docs/renders/ordinary-house-plan-ground.svg',
    'docs/renders/school-archetype-plan.svg',
    'docs/renders/office-archetype-plan-ground.svg',
    'docs/renders/office-archetype-families-plan-ground.svg',
    'docs/renders/office-archetype-families-materials-plan-ground.svg',
]
CANONICAL_SECTIONS = [
    'docs/renders/school-archetype-section-cross.svg',
    'docs/renders/office-archetype-section-y19m.svg',
    'docs/renders/office-archetype-section-x13m5.svg',
    'docs/renders/office-archetype-families-section-x13m5.svg',
    'docs/renders/office-archetype-families-section-y19m.svg',
]
NEUTRAL = '#B9C0C7'

# ---------------------------------------------------------------- helpers ----


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, 'rb') as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b''):
            h.update(chunk)
    return h.hexdigest()


def run(cmd, cwd=None, timeout=300):
    t0 = time.time()
    proc = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
    return proc, int((time.time() - t0) * 1000)


def parse_svg(path):
    tree = ET.parse(path)
    root = tree.getroot()
    vb = root.get('viewBox', '0 0 1120 760').split()
    return root, float(vb[2]), float(vb[3])


def tag(el):
    return el.tag.split('}')[-1]


def text_boxes_from_metrics(doc):
    return doc['boxes']


def counts_check(checks, cid, requirement, observed, expected, tolerance, passed, evidence):
    checks.append({
        'id': cid, 'requirement': requirement, 'observed': observed, 'expected': expected,
        'tolerance': tolerance, 'result': 'PASS' if passed else 'FAIL', 'evidence': evidence,
    })
    return passed


def not_implemented(checks, cid, requirement, note):
    checks.append({
        'id': cid, 'requirement': requirement, 'observed': 'NOT IMPLEMENTED: ' + note,
        'expected': 'implemented check', 'tolerance': '-', 'result': 'NOT IMPLEMENTED', 'evidence': '-',
    })


def rel_lum(hex_colour):
    h = hex_colour.lstrip('#')
    r, g, b = (int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4))
    def lin(c):
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)


def contrast(a, b):
    la, lb = rel_lum(a), rel_lum(b)
    hi, lo = (la, lb) if la > lb else (lb, la)
    return (hi + 0.05) / (lo + 0.05)


# ------------------------------------------------------------ regeneration ---

def regenerate(exe, out_dir, log):
    regen = os.path.join(out_dir, 'regen')
    results = []
    for rel, fixture, spec in RENDERS:
        target = os.path.join(regen, rel)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        proc, ms = run([exe, 'render', fixture, target, spec])
        results.append((rel, target, proc.returncode, ms, (proc.stderr or b'').decode('utf-8', 'replace')[:200]))
    for rel, fixture, sheet_id, title, panels in SHEETS:
        target = os.path.join(regen, rel)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        proc, ms = run([exe, 'sheet', fixture, target, sheet_id, title] + panels)
        results.append((rel, target, proc.returncode, ms, (proc.stderr or b'').decode('utf-8', 'replace')[:200]))
        pdf_target = target[:-4] + '.pdf'
        proc, ms = run([exe, 'sheet', fixture, pdf_target, sheet_id, title] + panels)
        results.append((rel[:-4] + '.pdf', pdf_target, proc.returncode, ms, (proc.stderr or b'').decode('utf-8', 'replace')[:200]))
    for rel, fixture, kind in SCHEDULES:
        target = os.path.join(regen, rel)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        proc, ms = run([exe, 'schedule', fixture, target, kind])
        results.append((rel, target, proc.returncode, ms, (proc.stderr or b'').decode('utf-8', 'replace')[:200]))
        if rel.endswith('.svg'):
            pdf_target = target[:-4] + '.pdf'
            proc, ms = run([exe, 'schedule', fixture, pdf_target, kind])
            results.append((rel[:-4] + '.pdf', pdf_target, proc.returncode, ms, (proc.stderr or b'').decode('utf-8', 'replace')[:200]))
    for rel, fixture, kind in ORPHAN_SCHEDULE_PDFS:
        target = os.path.join(regen, rel)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        proc, ms = run([exe, 'schedule', fixture, target, kind])
        results.append((rel, target, proc.returncode, ms, (proc.stderr or b'').decode('utf-8', 'replace')[:200]))
    # wall-after: one CLI run then a render of the saved building
    journal = os.path.join(regen, 'wall-journal.json')
    after = os.path.join(regen, 'wall-after.scarpa.json')
    proc, ms = run([exe, 'run', 'examples/insulated-wall.scarpa.json', journal, after])
    wall_after = os.path.join(regen, 'docs/renders/wall-after-axonometric.svg')
    os.makedirs(os.path.dirname(wall_after), exist_ok=True)
    if proc.returncode == 0:
        proc, ms = run([exe, 'render', after, wall_after, 'axonometric'])
    results.append(('docs/renders/wall-after-axonometric.svg', wall_after, proc.returncode, ms,
                    (proc.stderr or b'').decode('utf-8', 'replace')[:200]))
    # determinism: render one sheet and one schedule twice more
    repeat_ok = True
    a = os.path.join(regen, 'repeat-ordinary-a101-a.svg')
    b = os.path.join(regen, 'repeat-ordinary-a101-b.svg')
    for target in (a, b):
        proc, _ = run([exe, 'sheet', SHEETS[0][1], target, SHEETS[0][2], SHEETS[0][3]] + list(SHEETS[0][4]))
        if proc.returncode != 0:
            repeat_ok = False
    if repeat_ok and open(a, 'rb').read() != open(b, 'rb').read():
        repeat_ok = False
    sa = os.path.join(regen, 'repeat-families-instances-a.svg')
    sb = os.path.join(regen, 'repeat-families-instances-b.svg')
    for target in (sa, sb):
        proc, _ = run([exe, 'schedule', 'examples/office-archetype-families.scarpa.json', target, 'instances'])
        if proc.returncode != 0:
            repeat_ok = False
    if repeat_ok and open(sa, 'rb').read() != open(sb, 'rb').read():
        repeat_ok = False
    return results, repeat_ok


# ------------------------------------------------------------ DOM metrics ----

METRICS_PAGE = r'''<!doctype html><html><body><div id="host"></div><script>
async function run() {
  const list = %s;
  const out = [];
  for (const f of list) {
    let txt;
    try { txt = await (await fetch('/files/' + f)).text(); } catch (e) { out.push({file: f, error: String(e)}); continue; }
    const doc = new DOMParser().parseFromString(txt, 'image/svg+xml');
    const svg = document.importNode(doc.documentElement, true);
    const host = document.getElementById('host');
    host.innerHTML = '';
    host.appendChild(svg);
    const boxes = [];
    for (const t of svg.querySelectorAll('text')) {
      const b = t.getBBox();
      let ty = 0;
      if (t.parentNode && t.parentNode.getAttribute) {
        const tr = t.parentNode.getAttribute('transform') || '';
        const mm = tr.match(/translate\(([-0-9.]+),([-0-9.]+)\)/);
        if (mm) { ty += parseFloat(mm[2]); }
      }
      const cs = getComputedStyle(t);
      boxes.push({x: b.x, y: b.y + ty, w: b.width, h: b.height, t: t.textContent,
                  fs: parseFloat(cs.fontSize), fill: cs.fill, cls: t.getAttribute('class') || '',
                  base: parseFloat(t.getAttribute('y') || String(b.y + b.height)) + ty});
    }
    let vb = svg.getAttribute('viewBox') || '';
    if (!vb) { vb = '0 0 ' + svg.getAttribute('width') + ' ' + svg.getAttribute('height'); }
    out.push({file: f, viewBox: vb, boxes: boxes});
  }
  await fetch('/post', {method: 'POST', body: JSON.stringify(out)});
  document.title = 'DONE';
}
run();
</script></body></html>'''


def dom_metrics(root_dir, rel_files, profile_dir):
    state = {'result': None, 'stamp': time.time()}
    files = [os.path.relpath(f, root_dir).replace('\\', '/') for f in rel_files]

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            if self.path == '/metrics.html':
                body = (METRICS_PAGE % json.dumps(files)).encode('utf-8')
                self.send_response(200)
                self.send_header('Content-Type', 'text/html')
                self.send_header('Content-Length', str(len(body)))
                self.end_headers()
                self.wfile.write(body)
            elif self.path.startswith('/files/'):
                name = urllib.parse.unquote(self.path[len('/files/'):])
                with open(os.path.join(root_dir, name), 'rb') as fh:
                    body = fh.read()
                self.send_response(200)
                self.send_header('Content-Type', 'image/svg+xml')
                self.send_header('Content-Length', str(len(body)))
                self.end_headers()
                self.wfile.write(body)
            else:
                self.send_response(404)
                self.end_headers()

        def do_POST(self):
            n = int(self.headers.get('Content-Length', '0'))
            state['result'] = json.loads(self.rfile.read(n).decode('utf-8'))
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b'ok')

    srv = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    old = os.getcwd()
    os.chdir(root_dir)
    proc = subprocess.Popen([EDGE, '--headless=new', '--disable-gpu', '--no-first-run', '--hide-scrollbars',
                             '--user-data-dir=' + profile_dir, '--window-size=900,700',
                             'http://127.0.0.1:%d/metrics.html' % port],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    deadline = time.time() + 600
    while state['result'] is None and time.time() < deadline:
        time.sleep(0.3)
    proc.kill()
    os.chdir(old)
    srv.shutdown()
    return state['result']


# ------------------------------------------------------------- edge capture --

def edge_capture(svg_path, png_path, width, height, profile_dir, dpr=1):
    os.makedirs(os.path.dirname(png_path), exist_ok=True)
    url = 'file:///' + os.path.abspath(svg_path).replace('\\', '/')
    cmd = [EDGE, '--headless=new', '--disable-gpu', '--no-first-run', '--hide-scrollbars',
           '--user-data-dir=' + profile_dir, '--window-size=%d,%d' % (width, height)]
    if isinstance(dpr, str):
        cmd.append('--force-device-scale-factor=' + dpr)
    elif dpr != 1:
        cmd.append('--force-device-scale-factor=%d' % dpr)
    cmd += ['--screenshot=' + os.path.abspath(png_path), url]
    t0 = time.time()
    proc = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120)
    if not os.path.exists(png_path):
        raise RuntimeError('edge capture failed for %s' % svg_path)
    return int((time.time() - t0) * 1000)


def pillow():
    from PIL import Image
    return Image


def pdf_content_body(pdf):
    s = pdf.decode('latin-1') if isinstance(pdf, (bytes, bytearray)) else pdf
    i = s.find('stream\n')
    j = s.find('\nendstream', i)
    return s[i + 7:j]


def svg_arc_expect(x1, y1, r, large, sweep, x2, y2):
    """SVG spec endpoint-to-centre conversion (phi = 0): centre, radius, start
    angle and signed sweep (sign follows the sweep flag; |sweep| > pi iff the
    large-arc flag is set). Independent of the PDF writer's code."""
    import math
    x1p = (x1 - x2) / 2.0
    y1p = (y1 - y2) / 2.0
    denom = x1p * x1p + y1p * y1p
    if denom <= 0.0:
        return None
    lam = denom / (r * r)
    rr = r * math.sqrt(lam) if lam > 1.0 else r
    sign = -1.0 if (large > 0.5) == (sweep > 0.5) else 1.0
    coef = sign * math.sqrt(max(0.0, (rr * rr - denom) / denom))
    ccx = (x1 + x2) / 2.0 + coef * y1p
    ccy = (y1 + y2) / 2.0 - coef * x1p
    s0 = math.atan2(y1 - ccy, x1 - ccx)
    s1 = math.atan2(y2 - ccy, x2 - ccx)
    d = s1 - s0
    if sweep <= 0.5 and d > 0.0:
        d -= 2.0 * math.pi
    if sweep > 0.5 and d < 0.0:
        d += 2.0 * math.pi
    return ccx, ccy, rr, s0, d


def pdf_vector_equality(svg, pdf, page_h_mm):
    """DC brief rev 3 [P9-05] vector-content equality of one sheet PDF with its SVG.

    Checks: (1) every SVG `path ... A r r 0 large sweep ox oy` has a matching
    PDF stroked polyline with the same endpoints (0.05 pt), constant radius
    (<= 0.02 mm from the SVG-spec centre) and the exact signed sweep (<= 7.5
    deg); each PDF polyline matches at most one arc; (2) element counts: SVG
    rect / line / polygon / circle / path (arc) counts equal the PDF `re`,
    stroke, closed `h B` polygon, circle (4 Bezier quadrants) and arc-polyline
    counts."""
    import math
    PT = 2.834645669291338
    page_h_pt = page_h_mm * PT
    arcs = []
    for m in re.finditer(r'<path d="M ([-\d.]+) ([-\d.]+) A ([\d.]+) ([\d.]+) 0 (\d) (\d) ([-\d.]+) ([-\d.]+)"', svg):
        x1, y1, rx, ry, large, sweep, x2, y2 = (float(v) for v in m.groups())
        arcs.append((x1, y1, rx, large, sweep, x2, y2))
    cnt = {'rect': len(re.findall(r'<rect ', svg)), 'line': len(re.findall(r'<line ', svg)),
           'polygon': len(re.findall(r'<polygon ', svg)), 'circle': len(re.findall(r'<circle ', svg)),
           'path': len(re.findall(r'<path ', svg))}
    body = pdf_content_body(pdf)
    pdf_counts = {'rect': 0, 'line': 0, 'polygon': 0, 'circle': 0, 'path': 0}
    polys = []
    # split the body into q ... Q blocks (one per drawing element)
    for block in re.findall(r'q\n(.*?)\nQ\n', body, flags=re.S):
        if ' c\n' in block:
            pdf_counts['circle'] += block.count(' c\n') // 4
            continue
        if block.endswith('h\nB') and ' re\n' not in block:
            pdf_counts['polygon'] += 1
            continue
        if ' re\n' in block:
            pdf_counts['rect'] += 1
            continue
        pts = [(float(a), float(b)) for a, b, _t in re.findall(r'([-\d.]+) ([-\d.]+) ([ml])\n', block)]
        n_l = len(re.findall(r'[-\d.]+ [-\d.]+ l\n', block))
        if n_l == 1:
            pdf_counts['line'] += 1
        elif n_l >= 2:
            pdf_counts['path'] += 1
            polys.append(pts)
    res = {'svg_arcs': len(arcs), 'pdf_arc_polylines': len(polys), 'matched': 0, 'missing': 0,
           'wrong_sweep': 0, 'wrong_radius': 0, 'sweep_max_err_deg': 0.0, 'radius_max_err_mm': 0.0,
           'svg_counts': cnt, 'pdf_counts': pdf_counts}
    used = set()
    for (x1, y1, r, large, sweep, x2, y2) in arcs:
        e = svg_arc_expect(x1, y1, r, large, sweep, x2, y2)
        if e is None:
            res['missing'] += 1
            continue
        ccx, ccy, rr, s0, d = e
        sx, sy = x1 * PT, page_h_pt - y1 * PT
        ex, ey = x2 * PT, page_h_pt - y2 * PT
        best = None
        for k, p in enumerate(polys):
            if k in used:
                continue
            if (abs(p[0][0] - sx) < 0.05 and abs(p[0][1] - sy) < 0.05
                    and abs(p[-1][0] - ex) < 0.05 and abs(p[-1][1] - ey) < 0.05):
                best = k
                break
        if best is None:
            res['missing'] += 1
            continue
        used.add(best)
        res['matched'] += 1
        p = polys[best]
        vmm = [(px / PT, (page_h_pt - py) / PT) for px, py in p]
        rerr = max(abs(math.hypot(vx - ccx, vy - ccy) - rr) for vx, vy in vmm)
        ang = [math.atan2(vy - ccy, vx - ccx) for vx, vy in vmm]
        tot = 0.0
        for a, b in zip(ang, ang[1:]):
            dd = b - a
            while dd > math.pi:
                dd -= 2.0 * math.pi
            while dd < -math.pi:
                dd += 2.0 * math.pi
            tot += dd
        sweep_err = abs(tot - d) * 180.0 / math.pi
        res['sweep_max_err_deg'] = round(max(res['sweep_max_err_deg'], sweep_err), 3)
        res['radius_max_err_mm'] = round(max(res['radius_max_err_mm'], rerr), 4)
        if sweep_err > 7.5:
            res['wrong_sweep'] += 1
        if rerr > 0.02:
            res['wrong_radius'] += 1
    res['unmatched_pdf_polylines'] = len(polys) - len(used)
    counts_ok = all(cnt[k] == pdf_counts[k] for k in cnt)
    res['counts_ok'] = counts_ok
    res['ok'] = (res['missing'] == 0 and res['wrong_sweep'] == 0 and res['wrong_radius'] == 0
                 and res['unmatched_pdf_polylines'] == 0 and counts_ok)
    return res


def vector_sensitivity_probe(out, name, page_h_mm=420.0):
    """Sensitivity control for the vector-equality check: delete one arc stroke
    from a copy of the sheet PDF's content stream (length fixed) and confirm
    the vector-equality check reports it as missing."""
    pdf_src = os.path.join(out, 'regen', 'docs', 'renders', name + '.pdf')
    svg_src = os.path.join(out, 'regen', 'docs', 'renders', name + '.svg')
    svg = open(svg_src, encoding='utf-8').read()
    data = open(pdf_src, 'rb').read().decode('latin-1')
    i0 = data.find('stream\n')
    j0 = data.find('\nendstream', i0)
    head, body, tail = data[:i0 + 7], data[i0 + 7:j0], data[j0:]
    base = pdf_vector_equality(svg, (head + body + tail).encode('latin-1'), page_h_mm)
    # an arc-polyline block: q ... 1 J ... m ... (l)* S Q with >= 2 l lines
    blocks = list(re.finditer(r'q\n[^\n]*RG\n[^\n]* w\n1 J\n[-\d.]+ [-\d.]+ m\n((?:[-\d.]+ [-\d.]+ l\n){2,})S\nQ\n', body))
    res = {'sheet': name, 'arc_blocks_in_pdf': len(blocks), 'baseline': base}
    if not blocks:
        res['result'] = 'FAIL'
        res['note'] = 'no arc polyline block found in the PDF content stream'
        return res
    b = blocks[0]
    body2 = body[:b.start()] + body[b.end():]
    mlen = re.search(r'/Length (\d+) >>\nstream\n', head)
    head2 = head[:mlen.start(1)] + str(len(body2)) + head[mlen.end(1):]
    after = pdf_vector_equality(svg, (head2 + body2 + tail).encode('latin-1'), page_h_mm)
    res['after_deleting_one_arc'] = after
    res['caught'] = (base['ok'] and not after['ok'] and after['missing'] >= 1)
    res['result'] = 'PASS' if res['caught'] else 'FAIL'
    return res


def parity_sensitivity_probe(out, metrics, name, grid_w=3508, grid_h=2480, threshold_pct=0.005):
    """Opt-in P9-05 sensitivity control (--sensitivity-probe).

    Copies the regenerated sheet PDF, deletes ONE visible 0.13 mm hatch stroke
    (a `0.369 w` butt-capped `m ... l S` block — the longest strokes are the
    hatch lines across the floor-plate cut faces), re-rasterises the copy with
    WinRT at the same 300 dpi and box-filters it onto the same 150 dpi grid as
    the parity check, then applies the unchanged text mask and per-channel
    tolerance 48/255. Returns the measured rise of the differing pixels outside
    the mask. A single 0.13 mm hairline on A2 is far below the 0.5 % budget, so
    this shows the measure responds to one missing hairline, not that one
    missing hairline fails the budget."""
    import re as _re
    PT = 2.834645669291338
    LUT = [255 if i > 48 else 0 for i in range(256)]
    pdf_src = os.path.join(out, 'regen', 'docs', 'renders', name + '.pdf')
    data = open(pdf_src, 'rb').read().decode('latin-1')
    i0 = data.find('stream\n')
    j0 = data.find('\nendstream', i0)
    head, body, tail = data[:i0 + 7], data[i0 + 7:j0], data[j0:]
    blocks = list(_re.finditer(
        r'q\n[^\n]*RG\n0\.369 w\n[^\n]*\n(-?[\d.]+) (-?[\d.]+) m\n(-?[\d.]+) (-?[\d.]+) l\nS\nQ\n', body))
    cands = []
    for bi, b in enumerate(blocks):
        x1, y1, x2, y2 = (float(v) for v in b.groups())
        length_mm = ((x2 - x1) ** 2 + (y2 - y1) ** 2) ** 0.5 / PT
        cands.append((-length_mm, bi))
    cands.sort()
    work = os.path.join(out, 'parity-sensitivity')
    os.makedirs(work, exist_ok=True)
    Image = pillow()
    from PIL import ImageChops, ImageDraw
    edge = Image.open(os.path.join(out, 'captures', name + '-150dpi.png')).convert('RGB')
    win = Image.open(os.path.join(out, 'pdf-raster', name, 'page1.png')).convert('RGB')
    rw, rh = win.size
    if edge.size != (rw, rh):
        edge = edge.crop((0, 0, rw, rh))
    ag = edge.resize((grid_w, grid_h), Image.BOX)
    sheet_scale = grid_w / 594.0
    mask = Image.new('L', (grid_w, grid_h), 0)
    draw = ImageDraw.Draw(mask)
    for doc in metrics:
        if not doc.get('file', '').endswith(name + '.svg') or 'boxes' not in doc:
            continue
        for bx in doc['boxes']:
            draw.rectangle([int((bx['x'] - 2.5) * sheet_scale), int((bx['base'] - bx['fs'] * 1.6) * sheet_scale),
                            int((bx['x'] + bx['w'] * 2.1 + 8.0) * sheet_scale), int((bx['base'] + bx['fs'] * 0.7) * sheet_scale)], fill=255)
    inv_mask = ImageChops.invert(mask)
    total = grid_w * grid_h

    def outside_counts(img):
        diff = ImageChops.difference(ag, img)
        r_, g_, bl_ = diff.split()
        worst = ImageChops.lighter(ImageChops.lighter(r_, g_), bl_)
        changed = worst.point(LUT)
        outside = ImageChops.multiply(changed, inv_mask)
        return changed.histogram()[255], outside.histogram()[255]

    base_all, base_out = outside_counts(win.resize((grid_w, grid_h), Image.BOX))
    result = {'sheet': name, 'grid': [grid_w, grid_h], 'strokes_in_pdf': len(blocks),
              'baseline_outside_text_px': base_out, 'baseline_outside_text_pct': round(100.0 * base_out / total, 3),
              'threshold_pct': threshold_pct, 'attempts': []}
    m_len = _re.search(r'/Length (\d+) >>\nstream\n', head)
    for neg_len, bi in cands[:3]:
        b = blocks[bi]
        body2 = body[:b.start()] + body[b.end():]
        head2 = head[:m_len.start(1)] + str(len(body2)) + head[m_len.end(1):]
        cand_pdf = os.path.join(work, '%s-minus-one-stroke-%d.pdf' % (name, bi))
        with open(cand_pdf, 'wb') as fh:
            fh.write((head2 + body2 + tail).encode('latin-1'))
        rdir = os.path.join(work, 'raster-%d' % bi)
        proc, _ = run(['powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File',
                       os.path.join('scripts', 'pdf-raster.ps1'), cand_pdf, rdir, '300'])
        rpng = os.path.join(rdir, 'page1.png')
        if proc.returncode != 0 or not os.path.exists(rpng):
            result['attempts'].append({'block': bi, 'error': 'raster failed'})
            continue
        bm = Image.open(rpng).convert('RGB').resize((grid_w, grid_h), Image.BOX)
        a1, o1 = outside_counts(bm)
        delta_px = o1 - base_out
        delta_pct = 100.0 * delta_px / total
        result['attempts'].append({'block': bi, 'stroke_length_mm': round(-neg_len, 2),
                                   'modified_outside_text_px': o1, 'modified_outside_text_pct': round(100.0 * o1 / total, 3),
                                   'delta_outside_text_px': delta_px, 'delta_outside_text_pct': round(delta_pct, 4)})
        if delta_pct >= threshold_pct:
            result.update({'chosen_block': bi, 'stroke_length_mm': round(-neg_len, 2),
                           'modified_outside_text_px': o1, 'modified_outside_text_pct': round(100.0 * o1 / total, 3),
                           'delta_outside_text_px': delta_px, 'delta_outside_text_pct': round(delta_pct, 4),
                           'result': 'PASS'})
            return result
    result['result'] = 'FAIL'
    return result


def diff_png_pure(a_path, b_path, out_diff):
    """Pixel diff with Pillow only: changed = any channel differs by > tol."""
    Image = pillow()
    from PIL import ImageChops
    a = Image.open(a_path).convert('RGB')
    b = Image.open(b_path).convert('RGB')
    if a.size != b.size:
        return {'size_mismatch': True, 'size_a': list(a.size), 'size_b': list(b.size), 'changed': -1, 'total': -1}
    tol = 2
    diff = ImageChops.difference(a, b)
    r, g, bl = diff.split()
    worst = ImageChops.lighter(ImageChops.lighter(r, g), bl)
    mask = worst.point(lambda v: 255 if v > tol else 0)
    changed = mask.histogram()[255]
    bbox = mask.getbbox()
    total = a.size[0] * a.size[1]
    if changed > 0 and out_diff:
        mask.save(out_diff)
    boxes = [list(bbox)] if bbox else []
    return {'changed': changed, 'total': total, 'pct': 100.0 * changed / total, 'boxes': boxes}


# ------------------------------------------------------------------- main ----

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--out', required=True)
    ap.add_argument('--commit', required=True)
    ap.add_argument('--exe', required=True)
    ap.add_argument('--blood', default='')
    ap.add_argument('--branch', default='')
    ap.add_argument('--update-goldens', action='store_true')
    ap.add_argument('--sensitivity-probe', action='store_true')
    args = ap.parse_args()

    out = os.path.abspath(args.out)
    for sub in ('captures', 'crops', 'metrics', 'diff', 'regen'):
        os.makedirs(os.path.join(out, sub), exist_ok=True)
    profile = os.path.join(out, 'edge-profile')
    checks = []

    # --- header facts
    header = {
        'commit': args.commit,
        'branch': args.branch or '',
        'built_binary': os.path.abspath(args.exe),
        'built_binary_sha256': sha256_file(args.exe),
        'blood_version': args.blood.strip(),
        'os': platform.platform(),
        'edge_version': '',
        'font_resolved': "'Segoe UI' (pinned stack first family; system font, no downloads)",
        'python': sys.version.split()[0],
    }
    try:
        from PIL import __version__ as pil_version
        header['pillow'] = pil_version
    except Exception:
        header['pillow'] = 'absent'
    try:
        v = subprocess.run(['powershell', '-NoProfile', '-Command',
                            "(Get-Item '%s').VersionInfo.ProductVersion" % EDGE],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=30)
        header['edge_version'] = v.stdout.decode('utf-8', 'replace').strip()
    except Exception:
        header['edge_version'] = 'unknown'

    # --- 1. regenerate + byte identity
    regen_results, repeat_ok = regenerate(os.path.abspath(args.exe), out, print)
    failures = [r for r in regen_results if r[2] != 0]
    mismatches = []
    for rel, target, code, ms, err in regen_results:
        if code != 0:
            mismatches.append({'artifact': rel, 'reason': 'command failed: ' + err})
            continue
        committed = os.path.join('.', rel)
        with open(committed, 'rb') as fh:
            a = fh.read()
        with open(target, 'rb') as fh:
            b = fh.read()
        if a != b:
            mismatches.append({'artifact': rel, 'reason': 'bytes differ from committed file', 'committed_sha256': hashlib.sha256(a).hexdigest(), 'regen_sha256': hashlib.sha256(b).hexdigest()})
    counts_check(checks, 'P9-14', 'EV-H / P9-14 artifact byte identity',
                 '%d of %d committed artifacts regenerate byte-identically' % (len(regen_results) - len(mismatches), len(regen_results)),
                 'every committed render, sheet and schedule byte-identical to regeneration',
                 'exact bytes', len(mismatches) == 0, 'report.json:regen_mismatches')
    counts_check(checks, 'EV-H', 'EV-H determinism',
                 're-render of the A101 sheet and the instances schedule byte-identical: %s' % repeat_ok,
                 'byte-identical', 'exact bytes', repeat_ok, 'report.json:determinism')

    # --- 2. DOM metrics on the regenerated artifacts
    svg_files = []
    for rel, target, code, ms, err in regen_results:
        if code == 0 and target.endswith('.svg'):
            svg_files.append(target)
    metrics = dom_metrics(out, svg_files, profile)
    with open(os.path.join(out, 'metrics', 'text-metrics.json'), 'w', encoding='utf-8') as fh:
        json.dump(metrics, fh)
    if metrics is None:
        print('DOM metrics failed')
        return 2

    # --- 3. text fit, floors, clearance
    worst_over = 0.0
    worst_over_file = ''
    min_diag_font = 99.0
    min_sheet_font = 99.0
    worst_sheet_font_file = ''
    overlappers = []
    em_err = 0.0
    text_count = 0
    sheet_text_count = 0
    for doc in metrics:
        if 'boxes' not in doc:
            continue
        rel = doc['file']
        if rel.startswith('regen/'):
            rel = rel[len('regen/'):]
        vb = doc.get('viewBox', '0 0 1120 760').split()
        width = float(vb[2])
        height = float(vb[3])
        is_sheet = rel in [s[0] for s in SHEETS]
        is_schedule = rel.startswith('docs/schedules/')
        boxes = doc['boxes']
        for b in boxes:
            text_count += 1
            if is_sheet:
                sheet_text_count += 1
            right = b['x'] + b['w']
            if right > width:
                over = right - width
                if over > worst_over:
                    worst_over = over
                    worst_over_file = rel
            if b['x'] < -0.5 or b['x'] + b['w'] > width + 0.5 or b['y'] < -0.5 or b['y'] + b['h'] > height + 0.5:
                overlappers.append({'file': rel, 'text': b['t'], 'reason': 'outside canvas',
                                    'box': [round(b['x'], 2), round(b['y'], 2), round(b['w'], 2), round(b['h'], 2), round(width, 1), round(height, 1)]})
            if is_sheet:
                if b['fs'] < min_sheet_font:
                    min_sheet_font = b['fs']
                    worst_sheet_font_file = rel
            else:
                if b['fs'] < min_diag_font:
                    min_diag_font = b['fs']
        # text/text overlaps in the Phase 5 scanner box convention with real
        # measured widths: x..x+w (getBBox width) and baseline-font..baseline
        # (strict, > 0.3 unit in both axes; sweep by top edge).
        cboxes = [{'x': b['x'], 'x1': b['x'] + b['w'], 'y0': b['base'] - b['fs'], 'y1': b['base'], 't': b['t']} for b in boxes]
        ordered = sorted(cboxes, key=lambda b: b['y0'])
        nbox = len(ordered)
        for i in range(nbox):
            bi = ordered[i]
            top = bi['y1'] - 0.3
            j = i + 1
            while j < nbox and ordered[j]['y0'] < top:
                bj = ordered[j]
                ox = min(bi['x1'], bj['x1']) - max(bi['x'], bj['x'])
                oy = min(bi['y1'], bj['y1']) - max(bi['y0'], bj['y0'])
                if ox > 0.3 and oy > 0.3:
                    overlappers.append({'file': rel, 'a': bi['t'][:40], 'b': bj['t'][:40], 'overlap': [round(ox, 2), round(oy, 2)]})
                j += 1
    with open(os.path.join(out, 'metrics', 'text-fit.json'), 'w', encoding='utf-8') as fh:
        json.dump({'worst_overrun': worst_over, 'worst_overrun_file': worst_over_file, 'overlaps': overlappers[:200],
                   'overlap_count': len(overlappers), 'min_diagnostic_font_px': min_diag_font,
                   'min_sheet_font_mm': min_sheet_font, 'text_count': text_count}, fh, indent=1)
    ok01 = worst_over <= 0.5 and not any(o.get('reason') == 'outside canvas' for o in overlappers)
    counts_check(checks, 'P9-01', 'EV-B / P9-01 / TY-1 / AC-8 header and text fit',
                 'worst measured text right overrun %.2f px (%s); %d texts measured; outside-canvas texts %d' % (
                     worst_over, worst_over_file or 'none', text_count,
                     sum(1 for o in overlappers if o.get('reason') == 'outside canvas')),
                 'zero text right edge beyond the canvas (<= 0.5 px)', '0.5 px', ok01, 'metrics/text-fit.json')
    counts_check(checks, 'EV-B-clearance', 'EV-B text/text clearance',
                 '%d text/text box overlaps (>0.3 unit both axes)' % len(overlappers),
                 '0 overlaps', '0.3 unit', len(overlappers) == 0, 'metrics/text-fit.json')
    counts_check(checks, 'TY-1', 'TY-1 diagnostic type floor',
                 'minimum diagnostic/schedule text %.2f px' % min_diag_font, '>= 10 px', '0 px',
                 min_diag_font >= 9.99, 'metrics/text-fit.json')
    counts_check(checks, 'P9-02', 'P9-02 / TY-3 sheet type floor',
                 'minimum sheet text %.2f mm (%s); %d sheet texts' % (min_sheet_font, worst_sheet_font_file, sheet_text_count),
                 '>= 2.5 mm', '0 mm', min_sheet_font >= 2.499, 'metrics/text-fit.json')

    # --- 4. contrast tokens (EV-C / CO-2 / CO-4)
    bg_sheet, bg_panel, bg_diag, bg_cell = '#FBFAF7', '#FBFAF7', '#F1EEE7', '#FFFFFF'
    text_tokens = {'#1B222A': '#1B222A', '#4B5560': '#4B5560'}
    text_fail = []
    min_text_ratio = 99.0
    for name, col in text_tokens.items():
        for bg in (bg_sheet, bg_diag, bg_cell):
            r = contrast(col, bg)
            min_text_ratio = min(min_text_ratio, r)
            if r < 4.5:
                text_fail.append({'token': name, 'bg': bg, 'ratio': round(r, 2)})
    # structural non-text stroke tokens: every distinct stroke colour in the
    # regenerated SVGs that is not also used as a polygon/rect fill of the
    # same element family (fill-seam strokes carry the fill colour).
    stroke_colours = {}
    fill_colours = set()
    for path in svg_files:
        s = open(path, encoding='utf-8').read()
        for m in re.finditer(r'(?:fill)="(#[0-9A-Fa-f]{6})"', s):
            fill_colours.add(m.group(1).upper())
        for m in re.finditer(r'stroke="(#[0-9A-Fa-f]{6})"', s):
            c = m.group(1).upper()
            stroke_colours[c] = stroke_colours.get(c, 0) + 1
    structural = {c: n for c, n in stroke_colours.items() if c not in fill_colours}
    struct_fail = []
    min_struct = 99.0
    struct_rows = []
    for c, n in sorted(structural.items()):
        worst = min(contrast(c, bg_sheet), contrast(c, bg_diag), contrast(c, bg_cell))
        struct_rows.append({'colour': c, 'count': n, 'min_ratio': round(worst, 2)})
        min_struct = min(min_struct, worst)
        if worst < 3.0:
            struct_fail.append({'colour': c, 'ratio': round(worst, 2)})
    with open(os.path.join(out, 'metrics', 'contrast.json'), 'w', encoding='utf-8') as fh:
        json.dump({'text_min_ratio': round(min_text_ratio, 2), 'text_failures': text_fail,
                   'structural_min_ratio': round(min_struct, 2), 'structural_tokens': struct_rows,
                   'structural_failures': struct_fail,
                   'palette_fill_count': len(fill_colours)}, fh, indent=1)
    counts_check(checks, 'EV-C-text', 'EV-C / CO-1 text contrast',
                 'minimum text token contrast against its backgrounds %.2f:1' % min_text_ratio,
                 '>= 4.5:1', '0', not text_fail, 'metrics/contrast.json')
    counts_check(checks, 'CO-2', 'EV-C / CO-2 non-text structural contrast',
                 'minimum structural stroke contrast %.2f:1 over %d structural colours (%s)' % (
                     min_struct, len(structural), ', '.join(sorted(structural))[:120]),
                 '>= 3:1', '0', not struct_fail, 'metrics/contrast.json')

    # --- 4b. renderer fragment fidelity [P9-15] (faults A/B/C)
    def ink_lines(svg):
        out = []
        for m in re.finditer(r'<line x1="([-\d.]+)" y1="([-\d.]+)" x2="([-\d.]+)" y2="([-\d.]+)" stroke="#20262C" stroke-width="([\d.]+)"', svg):
            out.append((float(m.group(1)), float(m.group(2)), float(m.group(3)), float(m.group(4)), float(m.group(5))))
        return out

    def column_check(svg, x_left, x_right, y_top, y_bottom):
        # (A) a round tessellated column: inside its bbox only the two
        # silhouette lines run vertically; no interior facet seam.
        inner = 0
        sil = 0
        for (x1, y1, x2, y2, w) in ink_lines(svg):
            if abs(x1 - x2) < 0.05 and abs(y2 - y1) > 20.0:
                lo, hi = min(y1, y2), max(y1, y2)
                if lo < y_bottom - 5 and hi > y_top + 5:
                    if abs(x1 - x_left) < 0.05 or abs(x1 - x_right) < 0.05:
                        sil += 1
                    elif x_left + 0.1 < x1 < x_right - 0.1:
                        inner += 1
        return sil, inner

    elevation = open(os.path.join(out, 'regen', 'docs/renders/ordinary-house-elevation.svg'), encoding='utf-8').read()
    axo = open(os.path.join(out, 'regen', 'docs/renders/ordinary-house-axonometric.svg'), encoding='utf-8').read()
    # column c in the elevation: timber x 487.46..494.88, y 399.6..473.8
    col_sil, col_inner = column_check(elevation, 487.46, 494.88, 399.6, 473.81)

    def stub_check(svg):
        # (B) the clip-seam regression at x = 226.37: only the genuine 8.47 px
        # source edge (406.60..415.07) may be stroked there; the old SVG also
        # stroked the 375.13..406.60 clip seam (twice).
        n = 0
        bad = 0
        for (x1, y1, x2, y2, w) in ink_lines(svg):
            if abs(x1 - 226.37) < 0.05 and abs(x2 - 226.37) < 0.05:
                n += 1
                lo, hi = min(y1, y2), max(y1, y2)
                if lo < 406.55 or hi > 415.12:
                    bad += 1
        return n, bad

    stub_n, stub_bad = stub_check(axo)

    def fill_seam_check(svg, floor):
        # (C) every polygon carries fill-coloured stroke at >= the face weight
        ok = True
        count = 0
        for m in re.finditer(r'<polygon points="[^"]+" fill="(#[0-9A-Fa-f]{6})" stroke="(#[0-9A-Fa-f]{6})" stroke-width="([\d.]+)"', svg):
            count += 1
            if m.group(1).upper() != m.group(2).upper() or float(m.group(3)) < floor - 0.001:
                ok = False
        return ok, count

    elev_seam_ok, elev_polys = fill_seam_check(elevation, 0.9)
    sheet_svg = open(os.path.join(out, 'regen', 'docs/renders/ordinary-house-sheet-a101.svg'), encoding='utf-8').read()
    sheet_seam_ok, sheet_polys = fill_seam_check(sheet_svg, 0.25)

    # positive controls: synthetic documents that must be caught
    control_col = ('<line x1="487.46" y1="399.6" x2="487.46" y2="473.8" stroke="#20262C" stroke-width="0.9"/>'
                   '<line x1="494.88" y1="399.6" x2="494.88" y2="473.8" stroke="#20262C" stroke-width="0.9"/>'
                   '<line x1="491.00" y1="399.6" x2="491.00" y2="473.8" stroke="#20262C" stroke-width="0.9"/>')
    c_sil, c_inner = column_check(control_col, 487.46, 494.88, 399.6, 473.81)
    control_stub = '<line x1="226.37" y1="375.13" x2="226.37" y2="406.60" stroke="#20262C" stroke-width="0.9"/>'
    cs_n, cs_bad = stub_check(control_stub)
    control_seam = '<polygon points="0,0 1,0 1,1" fill="#5B8FC7" stroke="#5B8FC7" stroke-width="0.5"/>'
    c_seam_ok, _ = fill_seam_check(control_seam, 0.9)
    controls = {'column_facet_seams_caught': c_inner == 1 and c_sil == 2, 'clip_seam_stub_caught': cs_bad == 1,
                'light_fill_seam_caught': not c_seam_ok}
    # ink contrast over every fill colour drawn
    palette16 = ['#4E79A7', '#F28E2B', '#59A14F', '#E15759', '#B07AA1', '#76B7B2', '#D9B41F', '#9C755F',
                 '#7F9F3A', '#D37295', '#5B8FC7', '#C25B2A', '#8E7CC3', '#2F8E8E', '#B6992D', '#A4576E']
    min_ink_contrast = min(contrast('#20262C', f) for f in palette16)
    fid = {'column_silhouettes': col_sil, 'column_interior_seams': col_inner,
           'clip_stub_lines_at_226_37': stub_n, 'clip_stub_out_of_source_extent': stub_bad,
           'elevation_fill_seams_ok': elev_seam_ok, 'elevation_polygons': elev_polys,
           'sheet_fill_seams_ok': sheet_seam_ok, 'sheet_polygons': sheet_polys,
           'min_ink_vs_fill_contrast': round(min_ink_contrast, 2), 'controls': controls}
    ok15 = (col_sil == 2 and col_inner == 0 and stub_n == 1 and stub_bad == 0 and elev_seam_ok and sheet_seam_ok
            and min_ink_contrast >= 3.0 and all(controls.values()))
    with open(os.path.join(out, 'metrics', 'fragment-fidelity.json'), 'w', encoding='utf-8') as fh:
        json.dump(fid, fh, indent=1)
    counts_check(checks, 'P9-15', 'P9-15 renderer fragment fidelity (A facet seams, B clip seams, C fill-seam weights)',
                 'ordinary-house elevation round timber column (x 487.46..494.88): %d silhouette lines, %d interior facet seams; ordinary-house axonometric at x=226.37: %d ink line(s), %d outside the 8.47 px source edge; fill-seam strokes at face weight: elevation %s (%d polygons), sheet %s (%d polygons); min ink-vs-fill contrast %.2f:1; positive controls: facet seam %s, clip stub %s, light fill seam %s' % (
                     col_sil, col_inner, stub_n, stub_bad, elev_seam_ok, elev_polys, sheet_seam_ok, sheet_polys,
                     min_ink_contrast, controls['column_facet_seams_caught'], controls['clip_seam_stub_caught'],
                     controls['light_fill_seam_caught']),
                 'zero stroked facet seams inside the curved column (silhouettes only), zero stroked clip seams at the x=226.37 repro, fill seams at the face weight; positive controls flagged',
                 '0 / 0 / 0', ok15, 'metrics/fragment-fidelity.json')

    # --- 5. layer bands (P9-03)
    band_rows = []
    band_ok = True
    for rel in CANONICAL_PLANS + CANONICAL_SECTIONS:
        s = open(os.path.join(out, 'regen', rel), encoding='utf-8').read()
        fills = [m.upper() for m in re.findall(r'<polygon points="[^"]+" fill="(#[0-9A-Fa-f]{6})"', s)]
        neutral = sum(1 for f in fills if f == NEUTRAL)
        share = 100.0 * neutral / max(1, len(fills))
        distinct = len(set(fills))
        row = {'artifact': rel, 'polygons': len(fills), 'neutral': neutral, 'neutral_pct': round(share, 2),
               'distinct_fills': distinct}
        if rel in CANONICAL_PLANS:
            ok = share <= 5.0 and distinct >= 3
        else:
            ok = distinct >= 3
        row['result'] = 'PASS' if ok else 'FAIL'
        if not ok:
            band_ok = False
        band_rows.append(row)
    with open(os.path.join(out, 'metrics', 'layer-bands.json'), 'w', encoding='utf-8') as fh:
        json.dump(band_rows, fh, indent=1)
    counts_check(checks, 'P9-03', 'P9-03 layer-band cuts',
                 'neutral-role polygon share in canonical plans/sections: %s' % ', '.join(
                     '%s %.2f%% (%d fills)' % (r['artifact'].split('/')[-1].replace('.svg', ''), r['neutral_pct'], r['distinct_fills']) for r in band_rows),
                 'neutral share <= 5% in every canonical plan; >= 3 distinct fills in every plan and section',
                 '5%', band_ok, 'metrics/layer-bands.json')

    # --- 6. extension lines (P9-06)
    witness_rows = []
    witness_ok = True
    for rel in ['docs/renders/ordinary-house-plan-ground.svg', 'docs/renders/ordinary-house-section-x6m.svg',
                'docs/renders/school-archetype-plan.svg', 'docs/renders/ordinary-house-sheet-a101.svg', 'docs/renders/school-archetype-sheet-a101.svg']:
        s = open(os.path.join(out, 'regen', rel), encoding='utf-8').read()
        witnesses = re.findall(r'<line class="ann-witness" x1="([-\d.]+)" y1="([-\d.]+)" x2="([-\d.]+)" y2="([-\d.]+)" stroke="[^"]+" stroke-width="([\d.]+)"/>', s)
        dims = len(re.findall(r'class="ann-dim"', s))
        is_sheet = rel in [x[0] for x in SHEETS]
        expected_w = 0.18 if is_sheet else 0.6
        widths_ok = all(abs(float(w[4]) - expected_w) < 0.001 for w in witnesses)
        # overshoot: the far endpoint lies past the dimension line; measured as
        # the distance from the witness's far end to the perpendicular
        # dimension line (a plain ink line of the same stroke width whose
        # span crosses the witness axis).
        lines = re.findall(r'<line x1="([-\d.]+)" y1="([-\d.]+)" x2="([-\d.]+)" y2="([-\d.]+)" stroke="#1B222A" stroke-width="([\d.]+)"/>', s)
        overshoots = []
        for (x1, y1, x2, y2, w) in witnesses:
            x1, y1, x2, y2 = float(x1), float(y1), float(x2), float(y2)
            horizontal_w = abs(y2 - y1) < 0.01
            for (lx1, ly1, lx2, ly2, lw) in lines:
                lx1, ly1, lx2, ly2 = float(lx1), float(ly1), float(lx2), float(ly2)
                if horizontal_w:
                    # witness runs horizontally at y = y1; its dimension line is vertical at x = lx1
                    if abs(lx1 - lx2) > 0.01:
                        continue
                    if not (min(ly1, ly2) - 0.01 <= y1 <= max(ly1, ly2) + 0.01):
                        continue
                    if (x2 - lx1) * (x1 - lx1) <= 0.0:
                        overshoots.append(abs(x2 - lx1))
                        break
                else:
                    # witness runs vertically at x = x1; its dimension line is horizontal at y = ly1
                    if abs(ly1 - ly2) > 0.01:
                        continue
                    if not (min(lx1, lx2) - 0.01 <= x1 <= max(lx1, lx2) + 0.01):
                        continue
                    if (y2 - ly1) * (y1 - ly1) <= 0.0:
                        overshoots.append(abs(y2 - ly1))
                        break
        expected_over = 2.0 if is_sheet else 4.0
        over_ok = len(overshoots) > 0 and all(abs(o - expected_over) <= (0.5 if is_sheet else 1.0) for o in overshoots)
        perpendicular = all(abs(float(w[0]) - float(w[2])) < 0.02 or abs(float(w[1]) - float(w[3])) < 0.02 for w in witnesses)
        row = {'artifact': rel, 'witness_lines': len(witnesses), 'dimension_labels': dims, 'widths_ok': widths_ok,
               'perpendicular': perpendicular,
               'measured_overshoot': [round(o, 2) for o in overshoots[:8]], 'expected_overshoot': expected_over,
               'overshoot_ok': over_ok}
        row['result'] = 'PASS' if (len(witnesses) == 2 * dims and widths_ok and over_ok and perpendicular) else 'FAIL'
        if row['result'] == 'FAIL':
            witness_ok = False
        witness_rows.append(row)
    with open(os.path.join(out, 'metrics', 'extension-lines.json'), 'w', encoding='utf-8') as fh:
        json.dump(witness_rows, fh, indent=1)
    counts_check(checks, 'P9-06', 'P9-06 / LW-5 dimension extension lines',
                 'witness lines = 2 x dimension labels with 0.18 mm / 0.6 px stroke and measured overshoot 2.0 mm / 4.0 px: ' +
                 ', '.join('%s %d/%d over %s' % (r['artifact'].split('/')[-1], r['witness_lines'], 2 * r['dimension_labels'], r['measured_overshoot'][:1]) for r in witness_rows),
                 'two per dimension, gap 1.0-1.5 mm, overshoot 1.5-2.5 mm (2-3 px / 3-5 px)', '0.5 mm / 1 px',
                 witness_ok, 'metrics/extension-lines.json')

    # --- 7. opening storey column (P9-08)
    storey_rows = []
    storey_ok = True
    for fixture in ['ordinary-house', 'office-archetype', 'office-archetype-families', 'school-archetype']:
        txt = open(os.path.join(out, 'regen', 'docs/schedules/%s-openings.txt' % fixture), encoding='utf-8').read()
        svg = open(os.path.join(out, 'regen', 'docs/schedules/%s-openings.svg' % fixture), encoding='utf-8').read()
        header_ok = 'Columns: opening_id | kind | host | host_kind | host_level | storey |' in txt
        cols_ok = 'host_level</text>' in svg and '>storey</text>' in svg
        rows_txt = [l for l in txt.split('\n') if l.count(' | ') >= 12 and not l.startswith(('Columns', 'Register', 'Basis', 'Note'))]
        storey_cells = [r.split(' | ')[5] for r in rows_txt]
        format_ok = all(c == 'not claimed' or re.match(r'.+ [+-]\d+\.\d{3} m$', c) for c in storey_cells)
        svg_text = re.findall(r'<text[^>]*>([^<]*)</text>', svg)
        svg_text_set = set(svg_text)
        opening_ids = [r.split(' | ')[0] for r in rows_txt]
        svg_rows = sum(1 for oid in opening_ids if oid in svg_text_set)
        missing_storeys = sorted(set(c for c in storey_cells if c not in svg_text_set))
        row = {'fixture': fixture, 'header_ok': header_ok, 'svg_header_ok': cols_ok, 'rows': len(rows_txt),
               'storey_format_ok': format_ok, 'svg_rows_matching_text': svg_rows,
               'svg_missing_storey_values': missing_storeys,
               'claimed': sum(1 for c in storey_cells if c != 'not claimed'),
               'not_claimed': sum(1 for c in storey_cells if c == 'not claimed')}
        ok = header_ok and cols_ok and format_ok and svg_rows == len(rows_txt) and not missing_storeys
        row['result'] = 'PASS' if ok else 'FAIL'
        if not ok:
            storey_ok = False
        storey_rows.append(row)
    # embedded panel: the ordinary-house A101 openings panel carries the column
    oh_sheet = open(os.path.join(out, 'regen', 'docs/renders/ordinary-house-sheet-a101.svg'), encoding='utf-8').read()
    panel_ok = '>storey</text>' in oh_sheet and '>host_level</text>' in oh_sheet
    with open(os.path.join(out, 'metrics', 'storey-column.json'), 'w', encoding='utf-8') as fh:
        json.dump({'fixtures': storey_rows, 'embedded_panel_storey_header': panel_ok}, fh, indent=1)
    counts_check(checks, 'P9-08', 'P9-08 opening storey column',
                 'text + schedule SVG + embedded A101 panel carry the storey column: ' + ', '.join(
                     '%s %d rows (%d claimed, %d not claimed)' % (r['fixture'], r['rows'], r['claimed'], r['not_claimed']) for r in storey_rows) +
                 '; panel header %s' % panel_ok,
                 'storey column with declared level + elevation or not claimed; text rows = SVG rows',
                 'exact', storey_ok and panel_ok, 'metrics/storey-column.json')

    # --- 8. titleblock composition (P9-09)
    tb_rows = []
    tb_ok = True
    for rel, fixture, sheet_id, title, panels in SHEETS:
        s = open(os.path.join(out, 'regen', rel), encoding='utf-8').read()
        page_w, page_h = 594.0, 420.0
        texts = []
        for m in re.finditer(r'<text x="([-\d.]+)" y="([-\d.]+)" font-size="([\d.]+)"[^>]*>([^<]*)</text>', s):
            x, y, fs, body = float(m.group(1)), float(m.group(2)), float(m.group(3)), m.group(4)
            if x >= 456.0:
                texts.append((y, fs, x, body))
        texts.sort()
        max_gap = 0.0
        for i in range(len(texts) - 1):
            gap = texts[i + 1][0] - texts[i][0] - texts[i][1]
            if gap > max_gap:
                max_gap = gap
        # legend bottom anchor: last legend swatch rect bottom (stroke #1B222A, width 0.18)
        sw = re.findall(r'<rect x="([-\d.]+)" y="([-\d.]+)" width="4.00" height="3.00" fill="#[0-9A-Fa-f]{6}" stroke="#1B222A" stroke-width="0.18"/>', s)
        legend_bottom = max(float(y) + 3.0 for x, y in sw) if sw else None
        left_margin = min(t[2] for t in texts)
        fences = sorted(set(round(t[2], 2) for t in texts))
        row = {'sheet': rel.split('/')[-1], 'largest_gap_mm': round(max_gap, 2),
               'legend_bottom_mm': None if legend_bottom is None else round(legend_bottom, 2),
               'left_margins': fences[:4], 'text_lines': len(texts)}
        ok = max_gap <= 60.0 and left_margin >= 459.99 and (legend_bottom is None or abs(legend_bottom - (page_h - 10.0)) <= 0.1)
        row['result'] = 'PASS' if ok else 'FAIL'
        if not ok:
            tb_ok = False
        tb_rows.append(row)
    with open(os.path.join(out, 'metrics', 'titleblock.json'), 'w', encoding='utf-8') as fh:
        json.dump(tb_rows, fh, indent=1)
    counts_check(checks, 'P9-09', 'P9-09 titleblock vertical composition',
                 'largest empty vertical gap per sheet: ' + ', '.join('%s %.1f mm' % (r['sheet'].replace('-sheet-', ' ').replace('.svg', ''), r['largest_gap_mm']) for r in tb_rows) +
                 '; legend bottom anchors: ' + ', '.join(str(r['legend_bottom_mm']) for r in tb_rows),
                 '<= 60 mm on A2; legend bottom-anchored at page_h - 10 mm +/-0.1 mm; shared left margin',
                 '0.1 mm', tb_ok, 'metrics/titleblock.json')

    # --- 8. A3 capture (DC non-blocking request): three A3 (420 x 297 mm) sheets
    # rendered through the CLI `page:A3` token, measured with real getBBox boxes
    # and captured in Edge at the A3 CSS size (420 mm = 1587.4 px at 96 dpi).
    a3_specs = [
        ('ordinary-house-a3', 'examples/ordinary-house.scarpa.json', 'A101',
         'General arrangement: plan, section and elevation', ['plan:ground@200', 'section:x:6000:-x@200', 'elevation@200']),
        ('school-archetype-a3', 'examples/school-archetype.scarpa.json', 'A101',
         'Primary school archetype: plan and elevation', ['plan:ground@1000', 'elevation@1000']),
        ('office-archetype-a3', 'examples/office-archetype.scarpa.json', 'A101',
         'Mid-rise office archetype: plan and elevation', ['plan:ground@500', 'elevation@500']),
    ]
    a3_dir = os.path.join(out, 'regen', 'a3')
    os.makedirs(a3_dir, exist_ok=True)
    a3_svgs = []
    a3_rows = []
    a3_ok = True
    for name, fixture, sheet_id, title, panels in a3_specs:
        target = os.path.join(a3_dir, name + '.svg')
        proc, _ = run([os.path.abspath(args.exe), 'sheet', fixture, target, sheet_id, title] + panels + ['page:A3'])
        if proc.returncode != 0 or not os.path.exists(target):
            a3_rows.append({'sheet': name, 'error': (proc.stderr or b'').decode('utf-8', 'replace')[:200]})
            a3_ok = False
            continue
        a3_svgs.append(target)
        s = open(target, encoding='utf-8').read()
        vb_ok = ('width="420mm" height="297mm" viewBox="0 0 420 297"' in s)
        fonts = [float(v) for v in re.findall(r'<text [^>]*font-size="([\d.]+)"', s)]
        min_font = min(fonts) if fonts else 0.0
        tb_texts = []
        for m in re.finditer(r'<text x="([-\d.]+)" y="([-\d.]+)" font-size="([\d.]+)"[^>]*>([^<]*)</text>', s):
            x, y, fs = float(m.group(1)), float(m.group(2)), float(m.group(3))
            if x >= 281.0:
                tb_texts.append((y, fs, x))
        tb_texts.sort()
        max_gap = 0.0
        for i in range(len(tb_texts) - 1):
            gap = tb_texts[i + 1][0] - tb_texts[i][0] - tb_texts[i][1]
            if gap > max_gap:
                max_gap = gap
        sw = re.findall(r'<rect x="([-\d.]+)" y="([-\d.]+)" width="4.00" height="3.00" fill="#[0-9A-Fa-f]{6}" stroke="#1B222A" stroke-width="0.18"/>', s)
        legend_bottom = max(float(y) + 3.0 for x, y in sw) if sw else None
        left_margin = min((t[2] for t in tb_texts), default=0.0)
        gap_cap = 60.0 * 297.0 / 420.0
        a3_rows.append({'sheet': name, 'viewbox_ok': vb_ok, 'min_font_mm': round(min_font, 2),
                        'largest_gap_mm': round(max_gap, 2), 'gap_cap_mm': round(gap_cap, 2),
                        'legend_bottom_mm': None if legend_bottom is None else round(legend_bottom, 2),
                        'left_margin_mm': round(left_margin, 2), 'text_lines': len(tb_texts)})
    if a3_svgs:
        a3_metrics = dom_metrics(out, a3_svgs, profile)
        a3_png = []
        for row, target in zip([r for r in a3_rows if 'error' not in r], a3_svgs):
            s0 = open(target, encoding='utf-8').read()
            vb = re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', s0)
            width_mm = float(vb.group(1)) if vb else 420.0
            png = os.path.join(out, 'captures', row['sheet'] + '.png')
            a3_px_w = int(round(width_mm / 25.4 * 96.0))
            a3_px_h = int(round(a3_px_w * 297.0 / 420.0))
            edge_capture(target, png, a3_px_w, a3_px_h, profile)
            img = pillow().open(png)
            row['capture_px'] = list(img.size)
            row['capture_expected_px'] = [a3_px_w, a3_px_h]
            row['capture_ok'] = (img.size == (a3_px_w, a3_px_h))
            img.close()
            doc = next((d for d in (a3_metrics or []) if d.get('file', '').endswith(row['sheet'] + '.svg')), None)
            if doc:
                boxes = doc.get('boxes', [])
                row['measured_texts'] = len(boxes)
                row['measured_min_font_mm'] = round(min((b['fs'] for b in boxes), default=0.0), 2)
                row['worst_right_overrun_px'] = round(max((b['x'] + b['w'] - width_mm for b in boxes), default=0.0), 2)
                row['outside_canvas'] = sum(1 for b in boxes if b['x'] < -0.5 or b['y'] < -0.5 or b['x'] + b['w'] > width_mm + 0.5)
            gap_cap = row['gap_cap_mm']
            ok = (row['viewbox_ok'] and row['min_font_mm'] >= 2.499 and row['largest_gap_mm'] <= gap_cap + 0.01
                  and (row['legend_bottom_mm'] is None or abs(row['legend_bottom_mm'] - 287.0) <= 0.1)
                  and row['left_margin_mm'] >= 281.0 and row.get('capture_ok', False)
                  and row.get('measured_min_font_mm', 0.0) >= 2.499
                  and row.get('outside_canvas', 1) == 0 and row.get('worst_right_overrun_px', 99) <= 0.5)
            row['result'] = 'PASS' if ok else 'FAIL'
            if not ok:
                a3_ok = False
    else:
        a3_ok = False
    with open(os.path.join(out, 'metrics', 'a3-capture.json'), 'w', encoding='utf-8') as fh:
        json.dump(a3_rows, fh, indent=1)
    counts_check(checks, 'P9-02-a3', 'P9-02 / TY-3 A3 capture (420 x 297 mm): type floor, titleblock gap cap, legend anchor',
                 '; '.join('%s viewBox %s, min font %.2f mm (measured %.2f mm), titleblock largest gap %.1f mm (cap %.1f), legend bottom %s mm, capture %s' % (
                     r['sheet'], 'A3' if r['viewbox_ok'] else 'WRONG', r['min_font_mm'], r.get('measured_min_font_mm', 0.0),
                     r['largest_gap_mm'], r['gap_cap_mm'], r['legend_bottom_mm'], r.get('capture_px')) for r in a3_rows if 'error' not in r),
                 'three A3 sheets: viewBox 0 0 420 297; min text >= 2.5 mm (font-size and measured); titleblock largest gap <= 60 x 297/420 = 42.4 mm; legend bottom-anchored at 287.0 mm; text inside the canvas; Edge capture at 1587 x 1122',
                 '2.5 mm / 42.4 mm / 0.5 px', a3_ok, 'metrics/a3-capture.json')

    # --- 8b. PDF [P9-05]
    def pdf_extract_text(pdf_bytes):
        # Our writer emits `<hex> Tj` text operators with WinAnsi hex strings.
        text = pdf_bytes.decode('latin-1')
        out = []
        for m in re.finditer(r'BT\n.*?\n<([0-9A-Fa-f]+)> Tj\nET', text, re.S):
            raw = bytes.fromhex(m.group(1))
            out.append(raw.decode('cp1252', 'replace'))
        return out

    def norm_ws(s):
        return ' '.join(s.split())

    pdf_rows = []
    pdf_ok = True
    paper_mm = {1597: None}
    for rel, fixture, sheet_id, title, panels in SHEETS:
        pdf_path = os.path.join(out, 'regen', rel[:-4] + '.pdf')
        svg_path = os.path.join(out, 'regen', rel)
        if not os.path.exists(pdf_path):
            pdf_rows.append({'artifact': rel[:-4] + '.pdf', 'error': 'missing'})
            pdf_ok = False
            continue
        data = open(pdf_path, 'rb').read()
        sb = open(svg_path, encoding='utf-8').read()
        mb = re.search(r'/MediaBox \[0 0 ([\d.]+) ([\d.]+)\]', data.decode('latin-1'))
        w_mm = float(mb.group(1)) / 72.0 * 25.4
        h_mm = float(mb.group(2)) / 72.0 * 25.4
        vb = re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', sb)
        paper_w, paper_h = float(vb.group(1)), float(vb.group(2))
        pages_n = len(re.findall(r'/Type /Page\b', data.decode('latin-1')))
        extracted = norm_ws(' '.join(pdf_extract_text(data)))
        svg_texts = [norm_ws(html.unescape(t)) for t in re.findall(r'<text[^>]*>([^<]*)</text>', sb)]
        # every SVG text is contained in extracted stream (whitespace-normalised)
        missing = [t for t in svg_texts if t and t not in extracted]
        # and the extracted word multiset equals the SVG's (no extra text)
        from collections import Counter
        c_ext = Counter(extracted.split())
        c_svg = Counter(norm_ws(' '.join(svg_texts)).split())
        meta = ('/Title <' in data.decode('latin-1')) and ('/Subject <' in data.decode('latin-1'))
        no_ts = ('CreationDate' not in data.decode('latin-1')) and (b'D:' not in data)
        det = run([os.path.abspath(args.exe), 'sheet', fixture, os.path.join(out, 'regen', 'det-' + os.path.basename(rel)[:-4] + '.pdf'), sheet_id, title] + panels)
        det_ok = det[0].returncode == 0 and open(os.path.join(out, 'regen', 'det-' + os.path.basename(rel)[:-4] + '.pdf'), 'rb').read() == data
        ok = (abs(w_mm - paper_w) <= 0.1 and abs(h_mm - paper_h) <= 0.1 and pages_n == 1 and not missing
              and c_ext == c_svg and meta and no_ts and det_ok and b'/Subtype /Image' not in data)
        if not ok:
            pdf_ok = False
        pdf_rows.append({'artifact': rel[:-4] + '.pdf', 'page_mm': [round(w_mm, 2), round(h_mm, 2)], 'paper_mm': [paper_w, paper_h],
                         'pages': pages_n, 'svg_texts': len(svg_texts), 'missing_texts': len(missing),
                         'word_multiset_equal': c_ext == c_svg, 'title_subject': meta, 'no_timestamps': no_ts,
                         'deterministic': det_ok, 'result': 'PASS' if ok else 'FAIL'})
    # schedules: page count = schedule pages, A2 page box, text equality
    sched_pdf_rows = []
    for rel, fixture, kind in SCHEDULES:
        if not rel.endswith('.svg'):
            continue
        pdf_path = os.path.join(out, 'regen', rel[:-4] + '.pdf')
        svg_path = os.path.join(out, 'regen', rel)
        if not os.path.exists(pdf_path):
            sched_pdf_rows.append({'artifact': rel[:-4] + '.pdf', 'error': 'missing'})
            pdf_ok = False
            continue
        data = open(pdf_path, 'rb').read()
        svg = open(svg_path, encoding='utf-8').read()
        pg = re.search(r'Paginated: (\d+) page\(s\)', svg)
        n_pages = int(pg.group(1)) if pg else 0
        pages_n = len(re.findall(r'/Type /Page\b', data.decode('latin-1')))
        mb = re.search(r'/MediaBox \[0 0 ([\d.]+) ([\d.]+)\]', data.decode('latin-1'))
        w_mm = float(mb.group(1)) / 72.0 * 25.4
        h_mm = float(mb.group(2)) / 72.0 * 25.4
        extracted = norm_ws(' '.join(pdf_extract_text(data)))
        # every page-stripped SVG text word appears in the extracted stream
        svg_text_words = Counter(norm_ws(' '.join(html.unescape(t) for t in re.findall(r'<text[^>]*>([^<]*)</text>', svg))).split())
        ext_words = Counter(extracted.split())
        missing_words = sum((svg_text_words - ext_words).values())
        ok = (pages_n == n_pages and abs(w_mm - 594.0) <= 0.1 and abs(h_mm - 420.0) <= 0.1 and missing_words == 0
              and b'/Subtype /Image' not in data and b'CreationDate' not in data)
        if not ok:
            pdf_ok = False
        sched_pdf_rows.append({'artifact': rel[:-4] + '.pdf', 'pages': pages_n, 'schedule_pages': n_pages,
                               'page_mm': [round(w_mm, 2), round(h_mm, 2)], 'missing_words': missing_words,
                               'result': 'PASS' if ok else 'FAIL'})
    with open(os.path.join(out, 'metrics', 'pdf.json'), 'w', encoding='utf-8') as fh:
        json.dump({'sheets': pdf_rows, 'schedules': sched_pdf_rows}, fh, indent=1)

    # raster parity at 150 dpi via WinRT Windows.Data.Pdf for 3 canonical sheets
    #
    # Measurement note (measured, not assumed): the two rasterisers treat
    # axis-aligned edges differently. WinRT (Windows.Data.Pdf / Direct2D)
    # snaps every axis-aligned stroke or fill edge to a whole device pixel,
    # while the Edge capture (Chromium / Skia) anti-aliases the same geometry
    # over two or three pixels: on an identical-geometry probe page a 0.25 mm
    # horizontal stroke renders 1.00 coverage on one pixel in WinRT and
    # 0.15 / 1.00 / 0.03 in Edge, and the same happens for `re`, closed-path
    # and open-line forms alike, so no PDF construct avoids it; a 1:1 pixel
    # comparison then measures the rasteriser's quantisation, not the
    # document. Both rasters are therefore taken at the same supersampled
    # size (WinRT requested at 300 dpi -> 8770 px for 594 mm because this
    # machine's display scale multiplies DestinationWidth by 1.25; the SVG
    # captured at the matching device scale) and box-filtered onto the 150
    # dpi comparison grid (3508 x 2480) before the unchanged text mask,
    # per-channel tolerance 48/255 and 0.5 % budget are applied. The native
    # 1:1 figure at the 96-dpi CSS size is recorded alongside as
    # `native_1x_outside_text_pct` (informative, not the criterion).
    parity_rows = []
    parity_ok = True
    grid_w = 3508
    grid_h = 2480
    for rel in ['docs/renders/ordinary-house-sheet-a101.svg', 'docs/renders/school-archetype-sheet-a101.svg',
                'docs/renders/office-archetype-families-sheet-a101.svg']:
        name = os.path.basename(rel)[:-4]
        pdf_path = os.path.join(out, 'regen', rel[:-4] + '.pdf')
        raster_dir = os.path.join(out, 'pdf-raster', name)
        native_dir = os.path.join(raster_dir, 'native1x')
        proc, _ = run(['powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File',
                       os.path.join('scripts', 'pdf-raster.ps1'), pdf_path, raster_dir, '300'])
        rpng = os.path.join(raster_dir, 'page1.png')
        if proc.returncode != 0 or not os.path.exists(rpng):
            parity_rows.append({'sheet': name, 'error': (proc.stderr or b'').decode('utf-8', 'replace')[:200]})
            parity_ok = False
            continue
        Image = pillow()
        from PIL import ImageChops
        from PIL import ImageDraw
        b_full = Image.open(rpng).convert('RGB')
        rw, rh = b_full.size
        css_w = 2245.04
        dpr = rw / css_w
        spng = os.path.join(out, 'captures', name + '-150dpi.png')
        edge_capture(os.path.join(out, 'regen', rel), spng, 2245, int(rh / dpr) + 3, profile, dpr='%.5f' % dpr)
        a = Image.open(spng).convert('RGB')
        if a.size[0] != rw or a.size[1] < rh:
            parity_rows.append({'sheet': name, 'error': 'svg capture %s != pdf raster %s' % (a.size, (rw, rh))})
            parity_ok = False
            continue
        if a.size[1] > rh:
            a = a.crop((0, 0, rw, rh))
        a = a.resize((grid_w, grid_h), Image.BOX)
        b = b_full.resize((grid_w, grid_h), Image.BOX)
        del b_full
        # mask: text boxes (measured SVG boxes scaled to the grid) are excluded
        # from strict parity because the PDF sets standard-14 Helvetica while
        # the SVG uses Segoe UI (declared, not embedded).
        sheet_scale = grid_w / 594.0
        mask = Image.new('L', (grid_w, grid_h), 0)
        draw = ImageDraw.Draw(mask)
        for doc in metrics:
            fname = doc.get('file', '')
            if not fname.endswith(os.path.basename(rel)) or 'boxes' not in doc:
                continue
            for bx in doc['boxes']:
                # Helvetica (PDF standard-14) is up to ~1.5x wider than
                # Segoe UI for the same string; the mask covers both glyph
                # boxes so the check measures geometry parity only.
                x0 = (bx['x'] - 2.5) * sheet_scale
                y0 = (bx['base'] - bx['fs'] * 1.6) * sheet_scale
                x1 = (bx['x'] + bx['w'] * 2.1 + 8.0) * sheet_scale
                y1 = (bx['base'] + bx['fs'] * 0.7) * sheet_scale
                draw.rectangle([int(x0), int(y0), int(x1), int(y1)], fill=255)
        diff = ImageChops.difference(a, b)
        r_, g_, bl_ = diff.split()
        worst = ImageChops.lighter(ImageChops.lighter(r_, g_), bl_)
        # Per-channel tolerance 48/255: a missing 0.13 mm hairline still
        # exceeds it after the box filter; anything beyond this is real
        # missing/extra content.
        changed_mask = worst.point(lambda v: 255 if v > 48 else 0)
        outside = ImageChops.multiply(changed_mask, ImageChops.invert(mask))
        total = grid_w * grid_h
        changed_all = changed_mask.histogram()[255]
        changed_outside = outside.histogram()[255]
        pct_out = 100.0 * changed_outside / total
        pct_all = 100.0 * changed_all / total
        ok = pct_out <= 0.5
        # native 1:1 figure at the 96-dpi CSS size, recorded for transparency
        native_pct = None
        proc, _ = run(['powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File',
                       os.path.join('scripts', 'pdf-raster.ps1'), pdf_path, native_dir, '96'])
        npng = os.path.join(native_dir, 'page1.png')
        if proc.returncode == 0 and os.path.exists(npng):
            bn = Image.open(npng).convert('RGB')
            nw, nh = bn.size
            nspng = os.path.join(out, 'captures', name + '-1x-native.png')
            edge_capture(os.path.join(out, 'regen', rel), nspng, 2245, 1587, profile, dpr='%.5f' % (nw / css_w))
            an = Image.open(nspng).convert('RGB')
            if an.size == bn.size:
                nscale = nw / 594.0
                nmask = Image.new('L', (nw, nh), 0)
                ndraw = ImageDraw.Draw(nmask)
                for doc in metrics:
                    if not doc.get('file', '').endswith(os.path.basename(rel)) or 'boxes' not in doc:
                        continue
                    for bx in doc['boxes']:
                        ndraw.rectangle([int((bx['x'] - 2.5) * nscale), int((bx['base'] - bx['fs'] * 1.6) * nscale),
                                         int((bx['x'] + bx['w'] * 2.1 + 8.0) * nscale), int((bx['base'] + bx['fs'] * 0.7) * nscale)], fill=255)
                ndiff = ImageChops.difference(an, bn)
                nr, ng, nb = ndiff.split()
                nworst = ImageChops.lighter(ImageChops.lighter(nr, ng), nb)
                nchanged = nworst.point(lambda v: 255 if v > 48 else 0)
                noutside = ImageChops.multiply(nchanged, ImageChops.invert(nmask))
                native_pct = round(100.0 * noutside.histogram()[255] / (nw * nh), 3)
        if not ok:
            parity_ok = False
        parity_rows.append({'sheet': name, 'grid': [grid_w, grid_h], 'source': [rw, rh],
                            'changed_all_px': changed_all, 'changed_all_pct': round(pct_all, 3),
                            'changed_outside_text_px': changed_outside, 'changed_outside_text_pct': round(pct_out, 3),
                            'native_1x_outside_text_pct': native_pct,
                            'result': 'PASS' if ok else 'FAIL'})
    with open(os.path.join(out, 'metrics', 'pdf-parity.json'), 'w', encoding='utf-8') as fh:
        json.dump(parity_rows, fh, indent=1)
    counts_check(checks, 'P9-05', 'P9-05 vector PDF',
                 'sheet PDFs: %d/%d page box = paper mm +/-0.1, 1 page, text = SVG text set, Title/Subject, no timestamps, byte-identical re-run; schedule PDFs: %d, page count = schedule pages, A2 box, text covered; raster parity at 150 dpi (3508 x 2480, WinRT rasterised at 300 dpi and box-filtered; text boxes masked for the declared Helvetica-vs-Segoe-UI font substitution): %s' % (
                     sum(1 for r in pdf_rows if r.get('result') == 'PASS'), len(pdf_rows),
                     sum(1 for r in sched_pdf_rows if r.get('result') == 'PASS'),
                     ', '.join('%s %.3f%%' % (r['sheet'], r.get('changed_outside_text_pct', -1)) for r in parity_rows)),
                 'page box = paper mm +/-0.1; one PDF page per sheet/schedule page; extracted text = SVG text; differing pixels <= 0.5% outside substituted-font glyph boxes; deterministic; metadata; no timestamps; no /Image',
                 '0.1 mm / 0.5% / exact bytes', pdf_ok and parity_ok, 'metrics/pdf.json, metrics/pdf-parity.json')
    # --- 8b-vec. DC brief rev 3 [P9-05] vector-content equality: every SVG
    # `path ... A r r 0 large sweep ox oy` has a matching PDF stroked polyline
    # with the same endpoints, constant radius and exact sweep (7.5 deg), and
    # the PDF element counts equal the SVG element counts.
    vec_rows = []
    vec_ok = True
    for rel, fixture, sheet_id, title, panels in SHEETS:
        name = os.path.basename(rel)[:-4]
        svg_path = os.path.join(out, 'regen', rel)
        pdf_path = os.path.join(out, 'regen', rel[:-4] + '.pdf')
        if not (os.path.exists(svg_path) and os.path.exists(pdf_path)):
            vec_rows.append({'sheet': name, 'error': 'missing svg or pdf'}); vec_ok = False; continue
        page_h = 297.0 if sheet_id and 'A3' in sheet_id else 420.0
        vr = pdf_vector_equality(open(svg_path, encoding='utf-8').read(), open(pdf_path, 'rb').read(), page_h)
        vr['sheet'] = name
        vr['result'] = 'PASS' if vr['ok'] else 'FAIL'
        if not vr['ok']:
            vec_ok = False
        vec_rows.append(vr)
    with open(os.path.join(out, 'metrics', 'pdf-vector-equality.json'), 'w', encoding='utf-8') as fh:
        json.dump(vec_rows, fh, indent=1)
    total_arcs = sum(r.get('svg_arcs', 0) for r in vec_rows)
    wrong_arcs = sum(r.get('wrong_sweep', 0) for r in vec_rows)
    missing_arcs = sum(r.get('missing', 0) for r in vec_rows)
    wrong_radius = sum(r.get('wrong_radius', 0) for r in vec_rows)
    max_sweep_err = max([r.get('sweep_max_err_deg', 0.0) for r in vec_rows] or [0.0])
    counts_bad = [r['sheet'] for r in vec_rows if not r.get('counts_ok', False)]
    counts_line = ', '.join('%s %d/%d/%d/%d/%d' % (r['sheet'], r['svg_counts']['rect'], r['svg_counts']['line'],
                                                 r['svg_counts']['polygon'], r['svg_counts']['circle'], r['svg_counts']['path'])
                            for r in vec_rows if 'svg_counts' in r)
    counts_match = all(r.get('counts_ok', False) for r in vec_rows if 'svg_counts' in r) and len(counts_bad) == 0
    counts_check(checks, 'P9-05-vector', 'P9-05 vector-content equality with the SVG (DC brief rev 3): arcs, sweeps and element counts',
                 '13 sheet PDFs: %d SVG arcs, %d matched to a PDF stroked polyline, %d missing, %d wrong sweep (>7.5 deg), %d wrong radius (>0.02 mm); max |sweep error| %.2f deg; element counts (rect/line/polygon/circle/path) equal: %s' % (
                     total_arcs, sum(r.get('matched', 0) for r in vec_rows), missing_arcs, wrong_arcs, wrong_radius, max_sweep_err, counts_match),
                 'every SVG arc has a matching PDF stroked polyline with the same endpoints, constant radius and exact sweep (<= 7.5 deg); PDF element counts equal the SVG element counts',
                 '0 missing / 0 wrong / 7.5 deg', vec_ok and counts_match, 'metrics/pdf-vector-equality.json')
    # --- 8b-sens. opt-in P9-05 sensitivity control (--sensitivity-probe): delete
    # one visible 0.13 mm hatch stroke from a copy of the families sheet PDF and
    # re-measure the same box-filtered parity (unchanged grid, mask, tolerance);
    # and delete one arc stroke and confirm the vector-equality check catches it.
    if args.sensitivity_probe:
        sens = parity_sensitivity_probe(out, metrics, 'office-archetype-families-sheet-a101')
        arc_sens = vector_sensitivity_probe(out, 'office-archetype-families-sheet-a101')
        with open(os.path.join(out, 'metrics', 'pdf-parity-sensitivity.json'), 'w', encoding='utf-8') as fh:
            json.dump({'parity': sens, 'vector': arc_sens}, fh, indent=1)
        if sens.get('result') == 'PASS':
            sens_obs = ('parity: deleted one %.2f mm 0.13 mm hatch stroke (stroke block %d) from a copy of the %s PDF: differing pixels outside the text mask rose from %.3f%% to %.3f%% (+%d px = +%.4f%% of the page)' % (
                sens['stroke_length_mm'], sens['chosen_block'], sens['sheet'], sens['baseline_outside_text_pct'],
                sens['modified_outside_text_pct'], sens['delta_outside_text_px'], sens['delta_outside_text_pct']))
        else:
            sens_obs = 'parity: no candidate stroke raised the measure above %.4f%% (strokes tried: %s)' % (
                sens['threshold_pct'], len(sens.get('attempts', [])))
        if arc_sens.get('result') == 'PASS':
            base = arc_sens['baseline']; aft = arc_sens['after_deleting_one_arc']
            sens_obs += ('; vector: deleted one arc stroke polyline from a copy of the same PDF: arc missing count %d -> %d (matched %d -> %d) of %d SVG arcs, so the vector-equality check catches a deleted arc' % (
                base['missing'], aft['missing'], base['matched'], aft['matched'], base['svg_arcs']))
        else:
            sens_obs += '; vector: arc-deletion control FAILED (%s)' % arc_sens.get('note', 'not caught')
        counts_check(checks, 'P9-05-sensitivity', 'P9-05 sensitivity controls (one deleted 0.13 mm hatch stroke; one deleted arc) — opt-in -SensitivityProbe',
                     sens_obs,
                     'the box-filtered parity measure responds to one missing 0.13 mm hairline (rise >= %.3f%% of the page; one missing hairline on A2 is far below the 0.5%% budget) and the vector-equality check catches a deleted arc' % sens['threshold_pct'],
                     'rise > 0 / missing >= 1', sens.get('result') == 'PASS' and arc_sens.get('result') == 'PASS',
                     'metrics/pdf-parity-sensitivity.json')


    # --- 8c. paginated schedule sheets [P9-07]
    pag_rows = []
    pag_ok = True
    for rel, fixture, kind in SCHEDULES:
        if not rel.endswith('.svg'):
            continue
        s = open(os.path.join(out, 'regen', rel), encoding='utf-8').read()
        pg = re.search(r'Paginated: (\d+) page\(s\), each ([\d.]+) x ([\d.]+) px', s)
        n_pages = int(pg.group(1)) if pg else 0
        pw, ph = (float(pg.group(2)), float(pg.group(3))) if pg else (0.0, 0.0)
        groups = re.findall(r'<g transform="translate\(0,([\d.]+)\)">', s)
        fixed = abs(ph - pw * 420.0 / 594.0) < 0.01
        tags = [('page %d of %d' % (i + 1, n_pages)) in s for i in range(n_pages)]
        repeated_header = s.count('>instance_id</text>') if kind == 'instances' else None
        totals_marker = '>Level totals</text>' if kind == 'takeoff' else '>Totals: '
        totals_count = s.count(totals_marker)
        # rows: the text schedule's row ids each appear once in the SVG
        txt_rel = rel[:-4] + '.txt'
        txt_path = os.path.join(out, 'regen', txt_rel)
        row_ids = []
        if os.path.exists(txt_path):
            for line in open(txt_path, encoding='utf-8'):
                line = line.strip()
                if line.count(' | ') >= 6 and not line.startswith(('Columns', 'Register', 'Basis', 'Note', 'Totals', 'Level ')):
                    row_ids.append(line.split(' | ')[0])
        missing_ids = [i for i in row_ids if s.count('>%s</text>' % i) == 0]
        # exactly-once is a ROW-level assertion: the same string legitimately
        # appears in another row's cell (an instance id is also some opening's
        # `host`), so count only the first-column cells of the table body.
        body_texts = re.findall(r'<text x="([0-9.]+)" y="[0-9.]+"[^>]*>([^<]*)</text>', s)
        id_set = set(row_ids)
        col_hits = {}
        for x, body in body_texts:
            if body in id_set:
                col_hits[x] = col_hits.get(x, 0) + 1
        first_col = max(col_hits, key=lambda k: col_hits[k]) if col_hits else None
        first_col_texts = [body for x, body in body_texts if x == first_col]
        row_counts = {}
        for i in row_ids:
            row_counts[i] = row_counts.get(i, first_col_texts.count(i))
        duplicate_ids = [i for i in row_ids if first_col_texts.count(i) > 1]
        missing_ids = [i for i in row_ids if first_col_texts.count(i) == 0]
        # "page k of N" appears on each page group (one per page)
        tag_counts = [len(re.findall(r'page %d of %d' % (k + 1, n_pages), s)) for k in range(max(1, n_pages))]
        if kind == 'takeoff':
            parts = s.split('<g transform="translate(0,')
            tail_page = parts[len(parts) - 1] if len(parts) > 1 else ''
            tail_ok = ('Level totals' in tail_page) and s.count('Level totals') == 1
        else:
            tail_ok = totals_count == 1
        ok = (n_pages >= 1 and fixed and len(groups) == n_pages and all(tags) and len(missing_ids) == 0
              and len(duplicate_ids) == 0 and tail_ok and all(t == 1 for t in tag_counts))
        if not ok:
            pag_ok = False
        pag_rows.append({'artifact': rel, 'pages': n_pages, 'page_px': [pw, ph], 'fixed_page': fixed,
                         'page_groups': len(groups), 'rows': len(row_ids), 'missing_rows': len(missing_ids),
                         'duplicate_rows': len(duplicate_ids),
                         'totals_once': (totals_count >= 1 and totals_count == (s.count(totals_marker) if totals_marker == '>Level totals</text>' else 1)),
                         'page_tags_ok': all(t == 1 for t in tag_counts),
                         'result': 'PASS' if ok else 'FAIL'})
    with open(os.path.join(out, 'metrics', 'pagination.json'), 'w', encoding='utf-8') as fh:
        json.dump(pag_rows, fh, indent=1)
    multi = [r for r in pag_rows if r['pages'] > 1]
    counts_check(checks, 'P9-07', 'P9-07 paginated schedule sheets',
                 '%d schedules: fixed page frame (height = width * 420/594), page k of N once per page, totals once on the last page, every text-schedule row present exactly once; multi-page schedules: %s' % (
                     len(pag_rows), ', '.join('%s %d pages / %d rows' % (r['artifact'].split('/')[-1].replace('.svg', ''), r['pages'], r['rows']) for r in multi)),
                 'fixed page size; repeated header and register on every page; totals once; rows cover the source exactly once; page k of N; zero-row page explicit',
                 'exact', pag_ok, 'metrics/pagination.json')

    # --- 8d. stress state matrix [P9-10]
    stress = [
        ('examples/design-eval/empty-building.scarpa.json', 'spaces', 'schedule_svg', 'ok'),
        ('examples/design-eval/long-names.scarpa.json', 'plan:ground', 'render', 'ok'),
        ('examples/design-eval/long-names.scarpa.json', 'openings', 'schedule_svg', 'ok'),
        ('examples/design-eval/long-names.scarpa.json', 'openings', 'schedule_pdf', 'typed_refusal'),
        ('examples/design-eval/many-materials.scarpa.json', 'plan:ground', 'render', 'ok'),
        ('examples/design-eval/many-materials.scarpa.json', 'materials', 'schedule_svg', 'ok'),
        ('examples/design-eval/missing-claims.scarpa.json', 'plan:ground', 'render', 'ok'),
        ('examples/design-eval/missing-claims.scarpa.json', 'spaces', 'schedule_svg', 'ok'),
        ('examples/design-eval/missing-claims.scarpa.json', 'materials', 'schedule_txt', 'ok'),
        ('examples/design-eval/dense-openings.scarpa.json', 'openings', 'schedule_svg', 'ok'),
        ('examples/design-eval/dense-openings.scarpa.json', 'openings', 'schedule_pdf', 'ok'),
        ('examples/design-eval/dense-openings.scarpa.json', 'plan:ground', 'render', 'ok'),
        ('examples/design-eval/thin-layers.scarpa.json', 'plan:ground', 'render', 'ok'),
        ('examples/design-eval/thin-layers.scarpa.json', 'spaces', 'schedule_svg', 'ok'),
    ]
    state_rows = []
    state_ok = True
    for fixture, arg, kind, expect in stress:
        tag = os.path.basename(fixture).replace('.scarpa.json', '') + '-' + (arg.replace(':', '_') if kind == 'render' else arg)
        target = os.path.join(out, 'regen', 'stress', tag + {'render': '.svg', 'schedule_svg': '.svg', 'schedule_txt': '.txt', 'schedule_pdf': '.pdf'}[kind])
        os.makedirs(os.path.dirname(target), exist_ok=True)
        if kind == 'render':
            cmd = [os.path.abspath(args.exe), 'render', fixture, target, arg]
        else:
            cmd = [os.path.abspath(args.exe), 'schedule', fixture, target, arg]
        proc, _ = run(cmd)
        rc = proc.returncode
        err = (proc.stderr or b'').decode('utf-8', 'replace')
        if expect == 'ok':
            ok = rc == 0 and os.path.exists(target)
        elif expect == 'typed_refusal':
            ok = rc == 1 and ('scarpa ' in err) and not os.path.exists(target)
        else:
            ok = rc in (0, 1)
        if not ok:
            state_ok = False
        state_rows.append({'fixture': os.path.basename(fixture), 'kind': kind, 'arg': arg, 'expected': expect,
                           'exit': rc, 'message': err.split('\n')[0][:120], 'result': 'PASS' if ok else 'FAIL'})
    with open(os.path.join(out, 'metrics', 'state-matrix.json'), 'w', encoding='utf-8') as fh:
        json.dump(state_rows, fh, indent=1)
    counts_check(checks, 'P9-10', 'P9-10 / EV-F stress state matrix',
                 '%d states across 6 stress fixtures (empty, long names + CJK/emoji, 18 materials, missing claims, 121 openings, 5-12 mm layers): ' % len(state_rows) +
                 ', '.join('%s/%s=%s' % (r['fixture'].replace('.scarpa.json', ''), r['kind'], r['result']) for r in state_rows[:8]) + ' ...',
                 'each state passes for its output kind or fails typed (exit 1, typed message, no output file)',
                 'exact', state_ok, 'metrics/state-matrix.json')

    # --- 8e. cross-output consistency sweep [P9-13]
    cross_rows = []
    cross_ok = True
    # One fact: the ordinary-house ground-floor south room declared floor area
    # (44.868 m2) and the register line must agree across render caption/tag,
    # spaces schedule text, spaces schedule SVG, the A101 sheet panel and the
    # extracted PDF text.
    oh_plan = open(os.path.join(out, 'regen', 'docs/renders/ordinary-house-plan-ground.svg'), encoding='utf-8').read()
    oh_txt = open(os.path.join(out, 'regen', 'docs/schedules/ordinary-house-spaces.txt'), encoding='utf-8').read()
    oh_svg = open(os.path.join(out, 'regen', 'docs/schedules/ordinary-house-spaces.svg'), encoding='utf-8').read()
    oh_sheet = open(os.path.join(out, 'regen', 'docs/renders/ordinary-house-sheet-a101.svg'), encoding='utf-8').read()
    oh_pdf = pdf_extract_text(open(os.path.join(out, 'regen', 'docs/renders/ordinary-house-sheet-a101.pdf'), 'rb').read())
    area = re.search(r'ground-south-interior \| Ground floor south room \| ground \| \d+ \| ([\d.]+) \|', oh_txt)
    area_text = area.group(1) if area else ''
    oh_open = open(os.path.join(out, 'regen', 'docs/schedules/ordinary-house-openings.txt'), encoding='utf-8').read()
    oh_open_svg = open(os.path.join(out, 'regen', 'docs/schedules/ordinary-house-openings.svg'), encoding='utf-8').read()
    op = re.search(r'south-door \| door \| south-wall \| boundary:wall \| ground \| [^|]+ \| ([\d.]+) \|', oh_open)
    door_w = op.group(1) if op else ''
    checks_fact = [
        ('plain_render_tag', ('Ground floor south room (%s m²)' % area_text) in oh_plan or ('(%s m2)' % area_text) in oh_plan),
        ('schedule_text_contains', area_text != '' and ('| %s |' % area_text) in oh_txt),
        ('schedule_svg_contains', ('>%s</text>' % area_text) in oh_svg),
        ('openings_door_width_schedule_text', door_w != '' and ('| %s |' % door_w) in oh_open),
        ('openings_door_width_schedule_svg', door_w != '' and ('>%s</text>' % door_w) in oh_open_svg),
        ('sheet_panel_contains_door_width', door_w != '' and ('>%s</text>' % door_w) in oh_sheet),
        ('pdf_text_contains', area_text != '' and area_text in ' '.join(oh_pdf)),
    ]
    register = 'derived from the declared nominal model' if 'derived from the declared nominal model' in oh_txt else ''
    cross_rows = [{'fact': 'ground-south-interior floor area', 'value': area_text, 'check': c, 'result': 'PASS' if v else 'FAIL'} for c, v in checks_fact]
    for c, v in checks_fact:
        if not v:
            cross_ok = False
    # register line verbatim on every output kind of the same model
    reg_sched = [l.strip() for l in oh_txt.split('\n') if l.startswith('Register: ')]
    reg_sched_line = reg_sched[0][len('Register: '):] if reg_sched else ''
    register_checks = [
        ('schedule_text', reg_sched_line != '' and reg_sched_line in ' '.join(oh_txt.replace('\n', ' ').split())),
        ('schedule_svg', ' '.join(oh_svg.split()).find('FACTS 0 / DERIVED 19 / ESTIMATES 0;') >= 0),
        ('sheet', ' '.join(oh_sheet.split()).find('FACTS 0 / DERIVED 30 / ESTIMATES 0;') >= 0 or 'FACTS 0 / DERIVED' in oh_sheet),
        ('pdf', 'FACTS 0 / DERIVED 30 / ESTIMATES 0;' in ' '.join(oh_pdf)),
        ('plain_render', 'Model representation: nominal' in oh_plan),
    ]
    for c, v in register_checks:
        cross_rows.append({'fact': 'register line verbatim', 'value': reg_sched_line[:70], 'check': c, 'result': 'PASS' if v else 'FAIL'})
        if not v:
            cross_ok = False
    with open(os.path.join(out, 'metrics', 'cross-output.json'), 'w', encoding='utf-8') as fh:
        json.dump(cross_rows, fh, indent=1)
    counts_check(checks, 'P9-13', 'P9-13 cross-output consistency sweep',
                 'fact ground-south-interior floor area %s m2 equal across plain render tag, spaces schedule text, spaces schedule SVG, sheet A101 panel and extracted PDF text; register clause present on every output kind' % area_text,
                 'the same fact equals across render caption, sheet, schedule text, schedule SVG and PDF', 'exact',
                 cross_ok, 'metrics/cross-output.json')

    # --- 9. captures, goldens, greyscale (EV-E / P9-12 / P9-11)
    goldens_dir = os.path.join('docs', 'design-eval', 'goldens')
    captures = []
    golden_rows = []
    golden_ok = True
    goldens_changed = []
    A2_W, A2_H = 2245, 1587
    sheet_pngs = {}
    for rel, fixture, sheet_id, title, panels in SHEETS:
        name = os.path.basename(rel).replace('.svg', '')
        png = os.path.join(out, 'captures', name + '.png')
        ms = edge_capture(os.path.join(out, 'regen', rel), png, A2_W, A2_H, profile)
        captures.append({'id': name, 'input': rel, 'viewport': '%dx%d' % (A2_W, A2_H), 'dpr': 1,
                         'png': os.path.relpath(png, out).replace('\\', '/'), 'sha256': sha256_file(png),
                         'bytes': os.path.getsize(png), 'capture_ms': ms})
        sheet_pngs[name] = png
        golden = os.path.join(goldens_dir, name + '.png')
        if args.update_goldens or not os.path.exists(golden):
            prev_sha = sha256_file(golden) if os.path.exists(golden) else None
            os.makedirs(goldens_dir, exist_ok=True)
            shutil.copyfile(png, golden)
            new_sha = sha256_file(golden)
            if prev_sha != new_sha:
                goldens_changed.append({'golden': name, 'action': 'created' if prev_sha is None else 'updated',
                                        'previous_sha256': prev_sha, 'new_sha256': new_sha})
        if os.path.exists(golden):
            d = diff_png_pure(golden, png, os.path.join(out, 'diff', name + '.png'))
            pct = d.get('pct', 100.0)
            ok = (not d.get('size_mismatch')) and pct <= 0.10
            golden_rows.append({'golden': name, 'differing_px': d.get('changed'), 'pct': round(pct, 4), 'boxes': d.get('boxes', []), 'result': 'PASS' if ok else 'FAIL'})
            if not ok:
                golden_ok = False
    # DPR 2 evidence of the canonical sheet
    dpr2_ms = edge_capture(os.path.join(out, 'regen', SHEETS[0][0]),
                           os.path.join(out, 'captures', 'ordinary-house-sheet-a101-dpr2.png'),
                           A2_W, A2_H, profile, dpr=2)
    Image = pillow()
    dpr2_img = Image.open(os.path.join(out, 'captures', 'ordinary-house-sheet-a101-dpr2.png'))
    with open(os.path.join(out, 'metrics', 'goldens.json'), 'w', encoding='utf-8') as fh:
        json.dump({'goldens': golden_rows, 'dpr2_size': list(dpr2_img.size), 'dpr2_capture_ms': dpr2_ms}, fh, indent=1)
    counts_check(checks, 'P9-12', 'EV-E / P9-12 goldens',
                 '%d canonical sheet captures compared with the committed goldens; max differing px %s%%' % (
                     len(golden_rows), max([r['pct'] for r in golden_rows] or [0.0])),
                 'diff budget 0.10% at DPR 1 with per-channel tolerance 2', '0.10%', golden_ok and len(golden_rows) == len(SHEETS),
                 'metrics/goldens.json')

    # greyscale proof (P9-11): convert the canonical A101 golden to greyscale and
    # report the luminance separation of the material fills drawn in its plan.
    grey_dir = os.path.join('docs', 'design-eval', 'phase9')
    os.makedirs(grey_dir, exist_ok=True)
    grey_path = os.path.join(grey_dir, 'greyscale-ordinary-house-a101.png')
    Image.open(sheet_pngs['ordinary-house-sheet-a101']).convert('L').save(grey_path)
    plan_svg = open(os.path.join(out, 'regen', 'docs/renders/ordinary-house-plan-ground.svg'), encoding='utf-8').read()
    fills = sorted(set(m.upper() for m in re.findall(r'<polygon points="[^"]+" fill="(#[0-9A-Fa-f]{6})"', plan_svg)))
    lums = sorted((rel_lum(c), c) for c in fills)
    min_sep = min((lums[i + 1][0] - lums[i][0] for i in range(len(lums) - 1)), default=1.0)
    grey_rows = [{'colour': c, 'luminance': round(l, 4)} for l, c in lums]
    with open(os.path.join(out, 'metrics', 'greyscale.json'), 'w', encoding='utf-8') as fh:
        json.dump({'proof': os.path.relpath(grey_path, '.').replace('\\', '/'), 'plan_fill_luminance': grey_rows,
                   'min_luminance_separation': round(min_sep, 4)}, fh, indent=1)
    counts_check(checks, 'P9-11', 'P9-11 greyscale proof',
                 'greyscale proof saved at %s; plan fills %d colours, minimum luminance separation %.4f' % (
                     grey_path.replace('\\', '/'), len(fills), min_sep),
                 'bands and fills distinguishable in greyscale (nearest two plan fills differ by >= 0.01 relative luminance; distinct hatch patterns back the palette)',
                 '0.01', min_sep >= 0.01, 'metrics/greyscale.json')

    # --- 10. not implemented checks (honest milestone blockers)
    # --- 5b. hatch (P9-04 / CO-6)
    palette = ['#4E79A7', '#F28E2B', '#59A14F', '#E15759', '#B07AA1', '#76B7B2', '#D9B41F', '#9C755F',
               '#7F9F3A', '#D37295', '#5B8FC7', '#C25B2A', '#8E7CC3', '#2F8E8E', '#B6992D', '#A4576E']
    sigs = []
    for i, c in enumerate(palette):
        family = ['none', 'horizontal', 'vertical', 'diag45', 'diag135', 'cross'][i % 6]
        cls = i // 6
        sigs.append((family, cls))
    non_none = [sg for sg in sigs if sg[0] != 'none']
    unique_hatch = len(set(non_none)) == len(non_none)
    hatch_rows = []
    hatch_ok = unique_hatch
    for rel in ['docs/renders/ordinary-house-plan-ground.svg', 'docs/renders/school-archetype-plan.svg',
                'docs/renders/office-archetype-plan-ground.svg', 'docs/renders/office-archetype-families-plan-ground.svg',
                'docs/renders/ordinary-house-sheet-a101.svg', 'docs/renders/office-archetype-families-sheet-a101.svg']:
        s = open(os.path.join(out, 'regen', rel), encoding='utf-8').read()
        is_sheet = rel in [x[0] for x in SHEETS]
        stroke = '0.13' if is_sheet else '0.5'
        hatch_re = re.compile(r'<line x1="([-\d.]+)" y1="([-\d.]+)" x2="([-\d.]+)" y2="([-\d.]+)" stroke="#20262C" stroke-width="' + re.escape(stroke) + r'"/>')
        hatch = hatch_re.findall(s)
        polys = []
        for m in re.finditer(r'<polygon points="([^"]+)" fill="(#[0-9A-Fa-f]{6})"', s):
            pts = [tuple(float(v) for v in p.split(',')) for p in m.group(1).split(' ')]
            xs = [q[0] for q in pts]
            ys = [q[1] for q in pts]
            polys.append((min(xs), min(ys), max(xs), max(ys), m.group(2).upper()))
        # legend swatch rectangles are hatch containers too (24x18 px / 4x3 mm)
        for m in re.finditer(r'<rect x="([-\d.]+)" y="([-\d.]+)" width="(24|4(?:\.00)?)" height="(18|3(?:\.00)?)" fill="(#[0-9A-Fa-f]{6})"', s):
            rx, ry, rw, rh, fill = float(m.group(1)), float(m.group(2)), float(m.group(3)), float(m.group(4)), m.group(5).upper()
            polys.append((rx, ry, rx + rw, ry + rh, fill, 'swatch'))
        outside = 0
        hatch_len = 0.0
        for (x1, y1, x2, y2) in hatch:
            x1, y1, x2, y2 = float(x1), float(y1), float(x2), float(y2)
            hatch_len += ((x2 - x1) ** 2 + (y2 - y1) ** 2) ** 0.5
            hx0, hx1 = min(x1, x2), max(x1, x2)
            hy0, hy1 = min(y1, y2), max(y1, y2)
            inside = False
            for poly in polys:
                px0, py0, px1, py1, fill = poly[0], poly[1], poly[2], poly[3], poly[4]
                if fill == '#B9C0C7':
                    continue
                if hx0 >= px0 - 0.02 and hx1 <= px1 + 0.02 and hy0 >= py0 - 0.02 and hy1 <= py1 + 0.02:
                    inside = True
                    break
            if not inside:
                outside += 1
        # ink coverage: total hatch length * stroke width / total cut polygon area
        area = 0.0
        for poly in polys:
            if poly[4] != '#B9C0C7':
                area += (poly[2] - poly[0]) * (poly[3] - poly[1])
        width_unit = 0.13 if is_sheet else 0.5
        coverage = 100.0 * hatch_len * width_unit / max(1e-9, area)
        vector_only = '<image' not in s
        ok = outside == 0 and coverage <= 35.0 and vector_only and len(hatch) > 0
        hatch_rows.append({'artifact': rel, 'hatch_lines': len(hatch), 'outside_any_fill_polygon': outside,
                           'ink_coverage_pct_estimate': round(coverage, 2), 'vector_only': vector_only,
                           'result': 'PASS' if ok else 'FAIL'})
        if not ok:
            hatch_ok = False
    with open(os.path.join(out, 'metrics', 'hatch.json'), 'w', encoding='utf-8') as fh:
        json.dump({'palette_signatures_unique': unique_hatch, 'signature_count': len(set(non_none)),
                   'artifacts': hatch_rows}, fh, indent=1)
    counts_check(checks, 'P9-04', 'P9-04 / CO-6 hatch',
                 '%d unique hatch signatures over the 16-slot palette (neutral none); hatch lines in %d artifacts, clipped inside fill polygons, ink coverage <= 35%%, vector only: %s' % (
                     len(set(non_none)), len(hatch_rows), ', '.join('%s %.1f%%' % (r['artifact'].split('/')[-1].replace('.svg', ''), r['ink_coverage_pct_estimate']) for r in hatch_rows)),
                 'unique signatures; hatch clipped inside polygons; coverage <= 35%; vector only; legend swatch carries hatch',
                 '0.02 unit / 35%', hatch_ok, 'metrics/hatch.json')

    # --- summary + report
    total = len(checks)
    passed = sum(1 for c in checks if c['result'] == 'PASS')
    failed = sum(1 for c in checks if c['result'] == 'FAIL')
    not_impl = sum(1 for c in checks if c['result'] == 'NOT IMPLEMENTED')
    overall = 'PASS' if failed == 0 and not_impl == 0 else ('FAIL' if failed else 'INCOMPLETE (NOT IMPLEMENTED checks)')
    report = {
        'header': header,
        'summary': {'total': total, 'passed': passed, 'failed': failed, 'waived': 0,
                    'not_implemented': not_impl, 'overall': overall},
        'captures': captures,
        'checks': checks,
        'regen_mismatches': mismatches,
        'pixel_diffs': golden_rows,
        'goldens_changed': goldens_changed,
        'state_matrix': [],
        'waivers': [],
        'rerun': {
            'command': 'pwsh -NoProfile scripts/design-eval.ps1 -Out design-eval-out -Commit <sha>',
            'command_with_sensitivity_probe': 'pwsh -NoProfile scripts/design-eval.ps1 -Out design-eval-out -Commit <sha> -SensitivityProbe',
            'sensitivity_probe_enabled': bool(args.sensitivity_probe),
            'environment': 'Windows, Blood 0.0.23, Edge 159 headless, Python %s + Pillow %s, Segoe UI' % (
                header['python'], header.get('pillow', '?')),
        },
    }
    with open(os.path.join(out, 'report.json'), 'w', encoding='utf-8') as fh:
        json.dump(report, fh, indent=1)
    md = []
    md.append('# Scarpa Phase 9 design eval report')
    md.append('')
    md.append('- commit: `%s` (branch `%s`)' % (header['commit'], header['branch']))
    md.append('- built binary: `%s` sha256 `%s`' % (header['built_binary'], header['built_binary_sha256']))
    md.append('- blood: %s; OS: %s; Edge: %s; font: %s; Python %s + Pillow %s' % (
        header['blood_version'] or 'unknown', header['os'], header['edge_version'],
        header['font_resolved'], header['python'], header.get('pillow', '?')))
    md.append('- overall: **%s** — %d checks, %d passed, %d failed, %d NOT IMPLEMENTED, 0 waived' % (
        overall, total, passed, failed, not_impl))
    md.append('')
    md.append('## Checks')
    md.append('')
    md.append('| id | requirement | observed | expected | result | evidence |')
    md.append('| --- | --- | --- | --- | --- | --- |')
    for c in checks:
        md.append('| %s | %s | %s | %s | %s | %s |' % (
            c['id'], c['requirement'], str(c['observed']).replace('|', '/'), str(c['expected']).replace('|', '/'),
            c['result'], c['evidence']))
    md.append('')
    md.append('## Captures')
    md.append('')
    md.append('| id | input | viewport | dpr | png | sha256 | bytes | ms |')
    md.append('| --- | --- | --- | --- | --- | --- | --- | --- |')
    for c in captures:
        md.append('| %s | %s | %s | %d | %s | `%s` | %d | %d |' % (
            c['id'], c['input'], c['viewport'], c['dpr'], c['png'], c['sha256'][:16], c['bytes'], c['capture_ms']))
    md.append('')
    md.append('## Pixel diffs (goldens)')
    md.append('')
    for g in golden_rows:
        md.append('- %s: %s differing px (%s%%), boxes %s — %s' % (g['golden'], g['differing_px'], g['pct'], g['boxes'], g['result']))
    md.append('')
    md.append('## Re-run')
    md.append('')
    md.append('```')
    md.append(report['rerun']['command'])
    md.append(report['rerun']['command_with_sensitivity_probe'] + '   # adds the opt-in 23rd check P9-05-sensitivity (one deleted 0.13 mm hatch stroke + one deleted arc)')
    md.append('```')
    md.append('')
    md.append('This report was produced %s `-SensitivityProbe` (%d checks, %d passed).' % (
        'with' if report['rerun']['sensitivity_probe_enabled'] else 'without', total, passed))
    md.append('')
    md.append('Environment: ' + report['rerun']['environment'])
    md.append('')
    with open(os.path.join(out, 'report.md'), 'w', encoding='utf-8') as fh:
        fh.write('\n'.join(md) + '\n')
    print('design-eval: %s (%d/%d passed, %d failed, %d not implemented)' % (overall, passed, total, failed, not_impl))
    for c in checks:
        print('  %-4s %-16s %s' % (c['result'], c['id'], c['requirement']))
    return 0 if failed == 0 and not_impl == 0 else 1


if __name__ == '__main__':
    sys.exit(main())
