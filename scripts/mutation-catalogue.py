#!/usr/bin/env python3
"""Scarpa mutation catalogue (RQ-183 testing backpressure).

One mutation = one exact edit of a tracked Blood source file (src/*.blood),
a `blood build -o build\\scarpa-mutated.exe` of the mutated program, and one
probe run through a product path that decides RED with the check's own
predicate. A mutation no probe catches is recorded honestly as SURVIVED with
the gap named in one sentence.

Probe kinds (all run against build\\scarpa-mutated.exe, never a Rust edit):

  scenario    `scarpa view BUILDING VIEW --script SCENARIO --out DIR --size
              640x400 --dpr 1 --adapter cpu`; RED iff exit != 0. The scenario
              file's own `expect` blocks are the frozen oracle P10-15 runs.
  layout      `scarpa view BUILDING --state FIXTURE --capture-layout FILE
              --capture-png PNG --size WxH --dpr 1 --adapter cpu --frames 1`;
              RED iff scripts/design-eval.py's viewer_layout_problems(layout)
              (loaded from that path with importlib) returns a non-empty list.
  golden      a capture compared with the committed viewer golden PNG through
              scripts/design-eval.py's viewer_png_diff(golden, capture, tol=2,
              exclude=legend overlay rects) — the P10-09 golden predicate; RED
              iff the changed share exceeds the P10-09 budget (0.10 %).
  harness-literal
              one capture `scarpa view BUILDING --state FIXTURE --capture-layout
              FILE --capture-png PNG [--capture-manifest MAN] --size WxH
              --dpr 1 --adapter cpu --frames 1`, then the literal assertion the
              harness itself applies to that captured JSON, cited by line from
              scripts/design-eval.py: P10-11's clip.plane text equality (l.4133),
              P10-05/P10-08's 3-decimal status.cursor == CPU pick world_m
              (l.3337-3339, l.3917-3921), P10-15's s01 register line (l.2155,
              and P10-08 l.3897). Used for a mutation whose target is a harness
              check over a captured layout/state literal rather than the
              layout predicate.
  comparator  a temp COPY of the committed report docs/design-eval/phase10/
              report.json with one golden budget loosened 10x, compared with
              the committed copy by scripts/eval-report-compare.py; RED iff it
              exits 1 (non-timing difference). No source file is touched.

Discipline:

  * Preflight refuses a dirty worktree (`git status --porcelain` must be
    empty; build/ is git-ignored so the exe and the DLL never appear).
  * The original bytes are kept in memory and on disk under a temp directory
    outside the worktree before the edit; old_string must occur exactly once.
  * Restore runs in a finally block: original bytes written back, the mutated
    exe deleted (build\\scarpa-phase10.exe is never touched), and
    `git status --porcelain` re-verified empty. A failed restore prints a loud
    error and exits 2.
  * A hard kill (power loss) mid-mutation skips the finally block: the
    original bytes remain backed up in the temp directory outside the
    worktree and the next run's preflight refuses the dirty worktree until
    the file is restored (`git checkout -- <file>` or from the temp backup).
  * Never commits a mutated product file: nothing stays modified.

Usage (from the worktree root):

  python scripts/mutation-catalogue.py --list
  python scripts/mutation-catalogue.py --run M01,M02
  python scripts/mutation-catalogue.py --run all --out docs/design-eval/controls-audit

Writes <out>/mutation-run.json ({schema: "scarpa.mutation-run/1",
base_commit, exe_build_sha256, rows: [...]}) and <out>/mutation-run.md.
"""
import argparse
import atexit
import hashlib
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MUTATED_EXE_REL = os.path.join('build', 'scarpa-mutated.exe')
PRISTINE_EXE_REL = os.path.join('build', 'scarpa-phase10.exe')
EVALKIT_REL = os.path.join('build', 'evalkit.exe')
REPORT_JSON = 'docs/design-eval/phase10/report.json'
REPORT_MD = 'docs/design-eval/phase10/report.md'
GOLDEN_BUDGET_PCT = 0.10   # P10-09: pct <= 0.10 at tol 2

PATH_PREFIXES = [
    r'C:\Program Files\LLVM\bin',
    os.path.join(os.environ.get('LOCALAPPDATA', ''), 'Programs', 'Blood', 'bin'),
    os.path.join(os.environ.get('USERPROFILE', ''), '.cargo', 'bin'),
]

# ------------------------------------------------------------------ catalogue ---
# Every `old` occurs exactly once in `file` at base a4b36fcc (verified before the
# edit). `file` starts with src/ for a Blood source mutation; the comparator
# mutation edits a temp copy of the committed report instead (no build).
MUTATIONS = [
    {
        'id': 'M01',
        'name': 'drop the status-line clip plane text emitted by the layout',
        'file': 'src/viewer_layout.blood',
        'old': '            mut_clip_text = "clip: ${axis_text(clip.axis)} = ${scarpa.viewer_json.metres3(clip.position_m)} m, keep ${keep_text}"',
        'new': '            mut_clip_text = ""',
        'target': 'P10-11 clip.plane text equality on S4-section-clip-house (design-eval.py:4133)',
        'probe': {'kind': 'harness_literal', 'rule': 'clip_plane', 'check': 'P10-11', 'line': 'design-eval.py:4133',
                  'building': 'examples/ordinary-house.scarpa.json',
                  'state': 'examples/design-eval/viewer/S4-section-clip-house.json', 'size': '1600x1000'},
        'gap': 'SURVIVED: neither viewer_layout_problems nor any scenario expect block reads clip.plane text; only the Python-side P10-11 literal equality flags an emptied clip text.',
    },
    {
        'id': 'M02',
        'name': 'world coordinates printed at 2 decimals instead of 3 (status.cursor / clip.plane text)',
        'file': 'src/viewer_json.blood',
        'old': 'pub fn metres3(value: f64) -> str {\n    fixed(value, 3)\n}',
        'new': 'pub fn metres3(value: f64) -> str {\n    fixed(value, 2)\n}',
        'target': 'P10-05 / P10-08 status.cursor 3 dp == CPU pick world_m on S5-hover-office (design-eval.py:3337-3339, 3917-3921)',
        'probe': {'kind': 'harness_literal', 'rule': 'cursor_3dp', 'check': 'P10-05/P10-08', 'line': 'design-eval.py:3337,3917',
                  'building': 'examples/office-archetype.scarpa.json',
                  'state': 'examples/design-eval/viewer/S5-hover-office.json', 'size': '1600x1000',
                  'with_manifest': True},
        'gap': 'SURVIVED: the hover-pick scenario exit is 0 and viewer_layout_problems does not read text; the 3-dp cursor equality is asserted by the Python harness after the capture, never inside a scenario expect block.',
    },
    {
        'id': 'M03',
        'name': 'pitch clamp widened from +/-89 deg to +/-90 deg',
        'file': 'src/viewer_camera.blood',
        'old': 'pub fn pitch_limit_deg() -> f64 {\n    89.0\n}\n\n/// Clamp a pitch to the declared +/-89 deg limit (the viewer never looks\n/// exactly straight down or up; no discontinuity at the limit).\npub fn clamp_pitch(pitch_deg: f64) -> f64 {\n    std.f64.clamp(pitch_deg, -89.0, 89.0)\n}',
        'new': 'pub fn pitch_limit_deg() -> f64 {\n    90.0\n}\n\n/// Clamp a pitch to the declared +/-89 deg limit (the viewer never looks\n/// exactly straight down or up; no discontinuity at the limit).\npub fn clamp_pitch(pitch_deg: f64) -> f64 {\n    std.f64.clamp(pitch_deg, -90.0, 90.0)\n}',
        'target': 'P10-15 focused scenario orbit-drag: expect camera.pitch_deg 89.0 at o11-pitch-clamped',
        'probe': {'kind': 'scenario', 'building': 'examples/office-archetype.scarpa.json', 'view': 'axonometric',
                  'scenario': 'examples/design-eval/viewer/scripts/orbit-drag.scenario.json'},
    },
    {
        'id': 'M04',
        'name': 'wheel zoom step 0.9 per notch changed to 0.8',
        'file': 'src/viewer_camera.blood',
        'old': '    let factor = std.f64.pow(0.9, notches)',
        'new': '    let factor = std.f64.pow(0.8, notches)',
        'target': 'P10-15 focused scenario zoom-at-cursor: expect ortho_height_m 52.495627 at z03-zoomed-in',
        'probe': {'kind': 'scenario', 'building': 'examples/office-archetype.scarpa.json', 'view': 'axonometric',
                  'scenario': 'examples/design-eval/viewer/scripts/zoom-at-cursor.scenario.json'},
    },
    {
        'id': 'M05',
        'name': 'default window width changed from 1600 to 1400 (default_size_w)',
        'file': 'src/viewer.blood',
        'old': 'pub fn default_size_w() -> u64 { 1600 }',
        'new': 'pub fn default_size_w() -> u64 { 1400 }',
        'target': 'P10-16 window smoke / golden captures, which all pass an explicit --size',
        'probe': {'kind': 'golden', 'building': 'examples/office-archetype.scarpa.json',
                  'state': 'examples/design-eval/viewer/S1-idle-ortho-office.json', 'size': '1600x1000',
                  'golden': 'docs/design-eval/goldens/viewer/S1-idle-ortho-office.png'},
        'gap': 'SURVIVED: every check captures with an explicit --size (640x400 window smoke, 1600x1000 goldens, 640x400 scripted runs), so the default window size is never exercised by any artefact.',
        'closes': "the window-size fix PR's P10-16 default-size check closes this gap: today P10-16's --window-smoke passes an explicit `--size 640x400` (and the goldens and scripted runs their own --size), so `default_size_w()` is never exercised.",
    },
    {
        'id': 'M06',
        'name': 'legend overflow row "legend.more" placed 40 px below the legend panel',
        'file': 'src/viewer_layout.blood',
        'old': '            let more_y = rows_y + mut_shown.to_f64() * row_h',
        'new': '            let more_y = rows_y + mut_shown.to_f64() * row_h + 40.0',
        'target': 'P10-01 layout predicate on S8-legend-open-many-materials: text legend.more outside region legend',
        'probe': {'kind': 'layout', 'building': 'examples/design-eval/many-materials.scarpa.json',
                  'state': 'examples/design-eval/viewer/S8-legend-open-many-materials.json', 'size': '640x400'},
    },
    {
        'id': 'M07',
        'name': 'golden budget loosened 10x (0.10 % -> 1.0 %) in a temp copy of the committed report',
        'file': 'docs/design-eval/phase10/report.json (temp copy only)',
        'old': None,
        'new': None,
        'target': 'scripts/eval-report-compare.py: check fields are compared literally',
        'probe': {'kind': 'comparator',
                  'edits': [{'check_id': 'P10-09', 'field': 'tolerance', 'old': '0.10', 'new': '1.0'},
                            {'check_id': 'P10-09', 'field': 'expected', 'old': '0.10', 'new': '1.0'}]},
    },
    {
        'id': 'M08',
        'name': 'async hover pick resolves to nothing (face_pick always returns None)',
        'file': 'src/viewer_window.blood',
        'old': 'fn face_pick(scene: WindowScene, camera: scarpa.viewer_camera.Camera, vp_w: f64, vp_h: f64, x_px: f64, y_px: f64, item_index: u64) -> Option<FacePick> {\n    if item_index == 0 { return .None }',
        'new': 'fn face_pick(scene: WindowScene, camera: scarpa.viewer_camera.Camera, vp_w: f64, vp_h: f64, x_px: f64, y_px: f64, item_index: u64) -> Option<FacePick> {\n    if item_index < 1000000000 { return .None }',
        'target': 'P10-15 focused scenario hover-pick: expect hover_item at h03-resolved',
        'probe': {'kind': 'scenario', 'building': 'examples/office-archetype.scarpa.json', 'view': 'axonometric',
                  'scenario': 'examples/design-eval/viewer/scripts/hover-pick.scenario.json'},
    },
    {
        'id': 'M09',
        'name': 'picker hard-codes face 0 (scene.faces[idx * 0]) instead of the picked face',
        'file': 'src/viewer_window.blood',
        'old': '    let face = scene.faces[idx]',
        'new': '    let face = scene.faces[idx * 0]',
        'target': 'P10-15 focused scenarios hover-pick / click-select: expect hover_item and selected',
        'probe': {'kind': 'scenario', 'building': 'examples/office-archetype.scarpa.json', 'view': 'axonometric',
                  'scenario': 'examples/design-eval/viewer/scripts/hover-pick.scenario.json'},
    },
    {
        'id': 'M10',
        'name': 'register line drops the "a view, not the issued drawing" half',
        'file': 'src/viewer_layout.blood',
        'old': '    let register_text = "${input.register_clause} · a view, not the issued drawing"',
        'new': '    let register_text = "${input.register_clause}"',
        'target': 'P10-15 s01 layout register line / P10-08 register clause (design-eval.py:2155, 3897)',
        'probe': {'kind': 'harness_literal', 'rule': 'register_line', 'check': 'P10-15/P10-08', 'line': 'design-eval.py:2155,3897',
                  'building': 'examples/office-archetype.scarpa.json',
                  'state': 'examples/design-eval/viewer/S1-idle-ortho-office.json', 'size': '640x400'},
        'gap': 'SURVIVED: viewer_layout_problems does not check text content and the scenario expect blocks do not carry the register line; P10-08 and P10-15\'s s01 layout assertion run in Python after the capture.',
    },
    {
        'id': 'M11',
        'name': 'BeyondCut clip fade dropped (fade_colour returns the full-strength colour)',
        'file': 'src/scene.blood',
        'old': '    let fr = std.f64.round(r.to_f64() * 0.45 + 140.25).to_i64()\n    let fg = std.f64.round(g.to_f64() * 0.45 + 140.25).to_i64()\n    let fb = std.f64.round(b.to_f64() * 0.45 + 140.25).to_i64()',
        'new': '    let fr = std.f64.round(r.to_f64() * 1.0 + 0.0).to_i64()\n    let fg = std.f64.round(g.to_f64() * 1.0 + 0.0).to_i64()\n    let fb = std.f64.round(b.to_f64() * 1.0 + 0.0).to_i64()',
        'target': 'P10-09 golden compare of S4-section-clip-house (0.10 % budget at tol 2, legend overlay excluded)',
        'probe': {'kind': 'golden', 'building': 'examples/ordinary-house.scarpa.json',
                  'state': 'examples/design-eval/viewer/S4-section-clip-house.json', 'size': '1600x1000',
                  'golden': 'docs/design-eval/goldens/viewer/S4-section-clip-house.png'},
    },
    {
        'id': 'M12',
        'name': 'material palette hash changed (FNV offset basis 2166136261 -> 2166136262)',
        'file': 'src/scene.blood',
        'old': '    let h: u64 = 2166136261',
        'new': '    let h: u64 = 2166136262',
        'target': 'P10-09 golden compare of S1-idle-ortho-office (0.10 % budget at tol 2, legend overlay excluded)',
        'probe': {'kind': 'golden', 'building': 'examples/office-archetype.scarpa.json',
                  'state': 'examples/design-eval/viewer/S1-idle-ortho-office.json', 'size': '1600x1000',
                  'golden': 'docs/design-eval/goldens/viewer/S1-idle-ortho-office.png'},
    },
]


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, 'rb') as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b''):
            h.update(chunk)
    return h.hexdigest()


def build_env():
    env = dict(os.environ)
    env['PATH'] = ';'.join(PATH_PREFIXES) + ';' + env.get('PATH', '')
    return env


def run(cmd, cwd=None, timeout=1800, env=None):
    t0 = time.time()
    p = subprocess.run(cmd, cwd=cwd or ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                       timeout=timeout, env=env)
    return p, int((time.time() - t0) * 1000)


def git_status_porcelain():
    p = subprocess.run(['git', 'status', '--porcelain'], cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return p.stdout.decode('utf-8', 'replace').strip()


def first_line(text, prefer=''):
    lines = [ln.strip() for ln in (text or '').splitlines() if ln.strip()]
    if prefer:
        for ln in lines:
            if prefer in ln:
                return ln
    return lines[0] if lines else ''


# --------------------------------------------------------------- harness load ---
_DE = None


def harness():
    """scripts/design-eval.py loaded as a module from its path (its own
    predicates are called, never a copy)."""
    global _DE
    if _DE is None:
        path = os.path.join(ROOT, 'scripts', 'design-eval.py')
        spec = importlib.util.spec_from_file_location('scarpa_design_eval', path)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        mod.EVALKIT['exe'] = os.path.join(ROOT, EVALKIT_REL) if os.path.exists(os.path.join(ROOT, EVALKIT_REL)) else ''
        if mod.EVALKIT['exe']:
            # evalkit_call writes request/response files under EVALKIT['tmp']; keep
            # them outside the worktree so git status stays clean and the native
            # kernels (not a Python fallback) answer the golden/layout predicates.
            mod.EVALKIT['tmp'] = tempfile.mkdtemp(prefix='scarpa-mutation-evalkit-')
            atexit.register(shutil.rmtree, mod.EVALKIT['tmp'], True)
        _DE = mod
    return _DE


# ------------------------------------------------------------------- probes ---
def probe_layout(exe, probe, workdir):
    de = harness()
    lay = os.path.join(workdir, 'probe.layout.json')
    png = os.path.join(workdir, 'probe.png')
    for f in (lay, png):
        if os.path.exists(f):
            os.remove(f)
    argv = [exe, 'view', probe['building'], '--state', probe['state'], '--capture-layout', lay,
            '--capture-png', png, '--size', probe.get('size', '640x400'), '--dpr', '1',
            '--adapter', 'cpu', '--frames', '1']
    p, ms = run(argv)
    desc = 'layout: %s %s viewer_layout_problems' % (probe['state'].split('/')[-1].replace('.json', ''), probe.get('size', '640x400'))
    if p.returncode != 0 or not os.path.exists(lay):
        err = p.stderr.decode('utf-8', 'replace')
        return True, ms, desc, 'capture failed (exit %d): %s' % (p.returncode, first_line(err)[:220])
    layout = json.load(open(lay, encoding='utf-8'))
    problems = de.viewer_layout_problems(layout)
    if problems:
        return True, ms, desc, problems[0]
    return False, ms, desc, 'viewer_layout_problems(layout) returned [] (%d texts, %d regions)' % (
        len(layout.get('texts', [])), len(layout.get('regions', [])))


def probe_scenario(exe, probe, workdir):
    out = os.path.join(workdir, 'scenario-out')
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out, exist_ok=True)
    argv = [exe, 'view', probe['building'], probe['view'], '--script', probe['scenario'], '--out', out,
            '--size', '640x400', '--dpr', '1', '--adapter', 'cpu']
    p, ms = run(argv)
    err = p.stderr.decode('utf-8', 'replace')
    desc = 'scenario: %s exit code' % probe['scenario'].split('/')[-1].replace('.scenario.json', '')
    if p.returncode != 0:
        return True, ms, desc, first_line(err, prefer='script step')[:260]
    return False, ms, desc, 'exit 0: the scenario expect blocks pass'


def probe_golden(exe, probe, workdir):
    de = harness()
    png = os.path.join(workdir, 'probe.png')
    lay = os.path.join(workdir, 'probe.layout.json')
    for f in (png, lay):
        if os.path.exists(f):
            os.remove(f)
    argv = [exe, 'view', probe['building'], '--state', probe['state'], '--capture-png', png,
            '--capture-layout', lay, '--size', probe['size'], '--dpr', '1', '--adapter', 'cpu', '--frames', '1']
    p, ms = run(argv)
    desc = 'golden: %s at %s vs %s (P10-09 budget 0.10%% tol 2)' % (
        probe['state'].split('/')[-1].replace('.json', ''), probe['size'], probe['golden'].split('/')[-1])
    if p.returncode != 0 or not os.path.exists(png):
        return True, ms, desc, 'capture failed (exit %d): %s' % (p.returncode, first_line(p.stderr.decode('utf-8', 'replace'))[:220])
    exclude = []
    if os.path.exists(lay):
        layout = json.load(open(lay, encoding='utf-8'))
        exclude = de.viewer_overlay_device_rects(layout, 1)
    golden = os.path.join(ROOT, probe['golden'])
    if not os.path.exists(golden):
        return True, ms, desc, 'golden missing: %s' % probe['golden']
    changed, total, pct, boxes = de.viewer_png_diff(golden, png, tol=2, exclude=exclude)
    if changed < 0:
        return True, ms, desc, 'size mismatch: golden %r vs capture %r' % (boxes[0] if boxes else None, boxes[1] if len(boxes) > 1 else None)
    if pct > GOLDEN_BUDGET_PCT:
        return True, ms, desc, 'golden diff changed %d of %d px (%.4f %%) > 0.10 %% budget at tol 2' % (changed, total, pct)
    return False, ms, desc, 'golden diff changed %d of %d px (%.4f %%) within the 0.10 %% budget at tol 2' % (changed, total, pct)


def probe_harness_literal(exe, probe, workdir):
    """Run one capture with the mutated exe, then apply the literal assertion the
    harness itself applies to the captured JSON (scripts/design-eval.py, the
    line cited in the catalogue entry)."""
    import re
    lay = os.path.join(workdir, 'probe.layout.json')
    png = os.path.join(workdir, 'probe.png')
    man = os.path.join(workdir, 'probe.manifest.json')
    for f in (lay, png, man):
        if os.path.exists(f):
            os.remove(f)
    argv = [exe, 'view', probe['building'], '--state', probe['state'], '--capture-layout', lay,
            '--capture-png', png, '--size', probe.get('size', '1600x1000'), '--dpr', '1',
            '--adapter', 'cpu', '--frames', '1']
    if probe.get('with_manifest'):
        argv += ['--capture-manifest', man]
    p, ms = run(argv)
    desc = 'harness-literal: %s literal on %s at %s (%s, %s)' % (
        probe['check'], probe['state'].split('/')[-1].replace('.json', ''), probe.get('size', '1600x1000'), probe['line'], probe['rule'])
    if p.returncode != 0 or not os.path.exists(lay):
        return True, ms, desc, 'capture failed (exit %d): %s' % (p.returncode, first_line(p.stderr.decode('utf-8', 'replace'))[:220])
    layout = json.load(open(lay, encoding='utf-8'))
    texts = layout.get('texts', [])
    by_id = {t['id']: t for t in texts}
    rule = probe['rule']
    if rule == 'clip_plane':
        cp = by_id.get('clip.plane')
        want = 'clip: x = 6.000 m, keep negative'
        if not cp or cp['text'] != want:
            return True, ms, desc, "P10-11 (design-eval.py:4133): clip.plane text %r != %r" % (cp['text'] if cp else None, want)
        return False, ms, desc, "clip.plane text == 'clip: x = 6.000 m, keep negative'"
    if rule == 'cursor_3dp':
        cur = by_id.get('status.cursor')
        if cur is None:
            return True, ms, desc, 'P10-05 (design-eval.py:3334): status.cursor text missing'
        if not os.path.exists(man):
            return True, ms, desc, 'manifest not written by the capture (needed for the pick world_m)'
        manifest = json.load(open(man, encoding='utf-8'))
        pick = manifest.get('pick')
        if not pick:
            return True, ms, desc, 'P10-05 (design-eval.py:3324): manifest pick is null'
        w = pick['world_m']
        nums = re.findall(r'-?\d+\.\d{3}', cur['text'])
        if len(nums) != 3 or any(abs(float(nums[i]) - w[i]) > 0.001 for i in range(3)):
            return True, ms, desc, 'P10-05 (design-eval.py:3337-3339): status.cursor %r does not match the pick world_m %r at 3 dp' % (cur['text'], w)
        if any(len(n.split('.')[1]) != 3 for n in nums):
            return True, ms, desc, 'P10-08 (design-eval.py:3920): status.cursor coords are not at 3 dp: %r' % cur['text']
        return False, ms, desc, 'status.cursor %r == pick world_m %r at 3 dp' % (cur['text'], w)
    if rule == 'register_line':
        if not any('a view, not the issued drawing' in t.get('text', '') for t in texts):
            reg = [t['text'] for t in texts if t['id'].startswith('top.register')]
            return True, ms, desc, "P10-15 (design-eval.py:2155): no layout text contains 'a view, not the issued drawing' (top.register texts: %r)" % (reg,)
        return False, ms, desc, "a layout text contains 'a view, not the issued drawing'"
    return True, ms, desc, 'unknown harness-literal rule %r' % rule


def probe_comparator(_exe, probe, workdir, tmpdir):
    a_dir = os.path.join(tmpdir, 'compare-a')
    b_dir = os.path.join(tmpdir, 'compare-b')
    for d in (a_dir, b_dir):
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d, exist_ok=True)
    for name in ('report.json', 'report.md'):
        src = os.path.join(ROOT, os.path.dirname(REPORT_JSON), name)
        shutil.copyfile(src, os.path.join(a_dir, name))
        shutil.copyfile(src, os.path.join(b_dir, name))
    rep = json.load(open(os.path.join(b_dir, 'report.json'), encoding='utf-8'))
    applied = []
    for e in probe['edits']:
        row = next((c for c in rep.get('checks', []) if c.get('id') == e['check_id']), None)
        if row is None:
            return True, 0, 'comparator', 'edit target check %s missing' % e['check_id']
        val = str(row.get(e['field'], ''))
        if e['old'] not in val:
            return True, 0, 'comparator', 'edit target %s.%s does not contain %r' % (e['check_id'], e['field'], e['old'])
        row[e['field']] = val.replace(e['old'], e['new'], 1)
        applied.append('%s.%s %s -> %s' % (e['check_id'], e['field'], e['old'], e['new']))
    with open(os.path.join(b_dir, 'report.json'), 'w', encoding='utf-8') as fh:
        json.dump(rep, fh, indent=1)
    argv = [sys.executable, os.path.join('scripts', 'eval-report-compare.py'),
            os.path.join(a_dir, 'report.json'), os.path.join(b_dir, 'report.json')]
    t0 = time.time()
    p = subprocess.run(argv, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=600)
    ms = int((time.time() - t0) * 1000)
    out = p.stdout.decode('utf-8', 'replace')
    err = p.stderr.decode('utf-8', 'replace')
    desc = 'comparator: eval-report-compare.py committed copy vs copy with ' + '; '.join(applied)
    if p.returncode == 1:
        ev = ''
        for ln in out.splitlines():
            if 'DIFF' in ln and any(e['check_id'] in ln for e in probe['edits']):
                ev = ln.strip()
                break
        if not ev:
            ev = first_line(out, prefer='DIFF')
        return True, ms, desc, ev[:260]
    if p.returncode == 0:
        return False, ms, desc, 'comparator exit 0: reports compared EQUAL'
    return True, ms, desc, 'comparator exit %d: %s' % (p.returncode, first_line(err or out)[:220])


# ------------------------------------------------------------------ one mutation ---
def run_mutation(mut, workdir):
    mid = mut['id']
    kind = mut['probe']['kind']
    result = {'id': mid, 'name': mut['name'], 'file': mut['file'], 'target': mut['target'],
              'probe': kind, 'red': False, 'ms_build': 0, 'ms_probe': 0, 'evidence_line': ''}
    mutated_exe = os.path.join(ROOT, MUTATED_EXE_REL)
    if kind == 'comparator':
        red, ms, desc, evidence = probe_comparator(None, mut['probe'], workdir, workdir)
        result['probe'] = desc
        result['red'] = red
        result['ms_probe'] = ms
        result['evidence_line'] = evidence if red else ('%s [%s]' % (mut.get('gap', 'SURVIVED'), evidence))
        if not red and not mut.get('gap'):
            result['evidence_line'] = 'SURVIVED: ' + evidence
        return result

    path = os.path.join(ROOT, mut['file'])
    if not os.path.exists(path):
        result['evidence_line'] = 'mutation target file missing: %s' % mut['file']
        return result
    with open(path, 'rb') as fh:
        original = fh.read()
    backup = os.path.join(workdir, 'backup-' + mid + '-' + os.path.basename(mut['file']))
    with open(backup, 'wb') as fh:
        fh.write(original)
    old_b = mut['old'].encode('utf-8')
    new_b = mut['new'].encode('utf-8')
    count = original.count(old_b)
    if count != 1:
        result['evidence_line'] = 'mutation refused: old_string occurs %d times in %s (must be exactly 1)' % (count, mut['file'])
        return result
    if os.path.exists(mutated_exe):
        os.remove(mutated_exe)
    try:
        mutated = original.replace(old_b, new_b, 1)
        with open(path, 'wb') as fh:
            fh.write(mutated)
        p, ms_build = run(['blood', 'build', '-o', MUTATED_EXE_REL], env=build_env())
        result['ms_build'] = ms_build
        if p.returncode != 0 or not os.path.exists(mutated_exe):
            out = (p.stdout + p.stderr).decode('utf-8', 'replace')
            result['evidence_line'] = 'MUTANT DID NOT BUILD (blood build exit %d): %s' % (p.returncode, first_line(out, prefer='error')[:260])
            return result
        exe = os.path.join(ROOT, MUTATED_EXE_REL)
        if kind == 'layout':
            red, ms_probe, desc, evidence = probe_layout(exe, mut['probe'], workdir)
        elif kind == 'harness_literal':
            red, ms_probe, desc, evidence = probe_harness_literal(exe, mut['probe'], workdir)
        elif kind == 'scenario':
            red, ms_probe, desc, evidence = probe_scenario(exe, mut['probe'], workdir)
        elif kind == 'golden':
            red, ms_probe, desc, evidence = probe_golden(exe, mut['probe'], workdir)
        else:
            red, ms_probe, desc, evidence = True, 0, kind, 'unknown probe kind %r' % kind
        result['probe'] = desc
        result['red'] = red
        result['ms_probe'] = ms_probe
        if red:
            result['evidence_line'] = evidence
        else:
            result['evidence_line'] = '%s [%s]' % (mut.get('gap') or 'SURVIVED: no check caught this mutation.', evidence)
    finally:
        restore_error = None
        try:
            with open(path, 'wb') as fh:
                fh.write(original)
            with open(path, 'rb') as fh:
                if fh.read() != original:
                    restore_error = 'restored bytes differ from the saved original: %s' % mut['file']
        except Exception as exc:  # noqa: BLE001 — loud restore failure
            restore_error = 'could not restore %s: %s' % (mut['file'], exc)
        try:
            if os.path.exists(mutated_exe):
                os.remove(mutated_exe)
        except Exception as exc:  # noqa: BLE001
            restore_error = (restore_error + '; ' if restore_error else '') + 'could not delete %s: %s' % (MUTATED_EXE_REL, exc)
        if restore_error:
            sys.stderr.write('\n*** MUTATION CATALOGUE RESTORE FAILED (loud error) ***\n%s\n' % restore_error)
            raise RestoreError(restore_error)
    return result


class RestoreError(RuntimeError):
    pass


def verify_clean(where):
    status = git_status_porcelain()
    if status:
        sys.stderr.write('\n*** MUTATION CATALOGUE: worktree is NOT clean %s ***\n%s\n' % (where, status))
        return False
    return True


def write_outputs(out_dir, rows, base_commit, exe_sha):
    os.makedirs(out_dir, exist_ok=True)
    doc = {
        'schema': 'scarpa.mutation-run/1',
        'base_commit': base_commit,
        'exe_build_sha256': exe_sha,
        'rows': rows,
    }
    with open(os.path.join(out_dir, 'mutation-run.json'), 'w', encoding='utf-8', newline='\n') as fh:
        json.dump(doc, fh, indent=1)
        fh.write('\n')
    red = [r for r in rows if r['red']]
    survived = [r for r in rows if not r['red']]
    md = []
    md.append('# Mutation catalogue run (RQ-183 testing backpressure)')
    md.append('')
    md.append('- schema: `scarpa.mutation-run/1`')
    md.append('- base commit: `%s`' % base_commit)
    md.append('- exe built from the clean base sources (`build/scarpa-phase10.exe`): sha256 `%s`' % exe_sha)
    md.append('- mutations run: %d — %d RED (caught), %d SURVIVED (found gap)' % (len(rows), len(red), len(survived)))
    md.append('- total measured build time: %d ms; total measured probe time: %d ms' % (
        sum(r['ms_build'] for r in rows), sum(r['ms_probe'] for r in rows)))
    md.append('')
    md.append('Every RED row is proved by the probe named in the probe column through the check\'s own predicate: a scenario probe needs exit != 0 (the scenario\'s frozen `expect` blocks), a layout probe needs a non-empty `viewer_layout_problems(layout)` from scripts/design-eval.py, a golden probe needs the P10-09 golden budget (0.10 % pixels at tol 2, legend overlay excluded) exceeded, a comparator probe needs eval-report-compare.py exit 1. The three harness-literal probes (M01, M02, M10) reproduce the harness\'s literal assertion at the cited design-eval.py line rather than calling a function from the harness: those assertions are inline literals inside the harness check loop (for example `cp[\'text\'] != \'clip: x = 6.000 m, keep negative\'` at l.4133), not called predicates, so the probe applies the same literal to the captured layout/manifest JSON. A SURVIVED row is an honest finding: no probe in this set caught the mutation and the gap is named.')
    md.append('')
    md.append('| id | mutation | file | target | probe | result | ms build | ms probe | evidence line |')
    md.append('| --- | --- | --- | --- | --- | --- | ---: | ---: | --- |')
    for r in rows:
        md.append('| %s | %s | `%s` | %s | %s | %s | %d | %d | %s |' % (
            r['id'], r['name'].replace('|', '/'), r['file'], r['target'].replace('|', '/'), r['probe'].replace('|', '/'),
            'RED' if r['red'] else 'SURVIVED', r['ms_build'], r['ms_probe'], r['evidence_line'].replace('|', '/').replace('\n', ' ')))
    md.append('')
    md.append('## Survived mutations (found gaps)')
    md.append('')
    if not survived:
        md.append('None.')
    closes = {m['id']: m['closes'] for m in MUTATIONS if m.get('closes')}
    for r in survived:
        md.append('- **%s** (%s): %s' % (r['id'], r['name'], r['evidence_line']))
        if closes.get(r['id']):
            md.append('- **%s** gap closure: %s' % (r['id'], closes[r['id']]))
    md.append('')
    with open(os.path.join(out_dir, 'mutation-run.md'), 'w', encoding='utf-8', newline='\n') as fh:
        fh.write('\n'.join(md))
    return doc


def main():
    ap = argparse.ArgumentParser(description='Scarpa mutation catalogue (RQ-183)')
    ap.add_argument('--list', action='store_true', help='list the catalogue and exit')
    ap.add_argument('--run', default='', help='comma-separated mutation ids (M01,M02) or all')
    ap.add_argument('--out', default=os.path.join('docs', 'design-eval', 'controls-audit'),
                    help='output directory for mutation-run.json and mutation-run.md')
    args = ap.parse_args()
    if args.list:
        for m in MUTATIONS:
            print('%s  %-12s %-32s %s' % (m['id'], m['probe']['kind'], m['file'], m['name']))
        return 0
    if not args.run:
        ap.error('--run IDS or --run all is required (or --list)')
    if args.run.strip().lower() == 'all':
        selected = list(MUTATIONS)
    else:
        wanted = [s.strip().upper() for s in args.run.split(',') if s.strip()]
        known = {m['id']: m for m in MUTATIONS}
        unknown = [w for w in wanted if w not in known]
        if unknown:
            ap.error('unknown mutation id(s): %s' % ', '.join(unknown))
        selected = [known[w] for w in wanted]

    os.chdir(ROOT)
    status = git_status_porcelain()
    if status:
        sys.stderr.write('mutation-catalogue: refusing to run on a dirty worktree (git status --porcelain):\n%s\n' % status)
        return 2

    p, _ms = run(['git', 'rev-parse', 'HEAD'])
    base_commit = p.stdout.decode('utf-8', 'replace').strip()
    pristine = os.path.join(ROOT, PRISTINE_EXE_REL)
    exe_sha = sha256_file(pristine) if os.path.exists(pristine) else ''
    if not exe_sha:
        sys.stderr.write('mutation-catalogue: note: %s not found; exe_build_sha256 left empty\n' % PRISTINE_EXE_REL)

    tmpdir = tempfile.mkdtemp(prefix='scarpa-mutation-catalogue-')
    if os.path.abspath(tmpdir).lower().startswith(os.path.abspath(ROOT).lower()):
        sys.stderr.write('mutation-catalogue: temp dir %s is inside the worktree; refusing\n' % tmpdir)
        return 2
    print('mutation-catalogue: base %s, backup/temp dir %s' % (base_commit[:12], tmpdir))
    rows = []
    rc = 0
    try:
        for mut in selected:
            workdir = os.path.join(tmpdir, mut['id'])
            os.makedirs(workdir, exist_ok=True)
            print('--- %s %s (%s)' % (mut['id'], mut['name'], mut['file']), flush=True)
            try:
                row = run_mutation(mut, workdir)
            except RestoreError as exc:
                sys.stderr.write('mutation-catalogue: aborting after restore failure: %s\n' % exc)
                return 2
            rows.append(row)
            print('    %s  build %d ms  probe %d ms  %s' % ('RED' if row['red'] else 'SURVIVED', row['ms_build'], row['ms_probe'], row['evidence_line']), flush=True)
            if not verify_clean('after %s' % mut['id']):
                return 2
    finally:
        mutated_exe = os.path.join(ROOT, MUTATED_EXE_REL)
        if os.path.exists(mutated_exe):
            try:
                os.remove(mutated_exe)
            except OSError:
                pass
        shutil.rmtree(tmpdir, ignore_errors=True)

    if not verify_clean('at the end of the run'):
        return 2
    out_dir = os.path.join(ROOT, args.out) if not os.path.isabs(args.out) else args.out
    write_outputs(out_dir, rows, base_commit, exe_sha)
    print('mutation-catalogue: wrote %s and %s' % (os.path.join(args.out, 'mutation-run.json'), os.path.join(args.out, 'mutation-run.md')))
    return rc


if __name__ == '__main__':
    sys.exit(main())
