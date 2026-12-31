//! Plan document -> flat display list of pixel-space strokes and fills.
//!
//! Coordinates: paper µm (origin bottom-left, +Y up) are mapped to device
//! pixels (origin top-left, +Y down) at a chosen DPI / pixels-per-mm. All
//! geometry the rasteriser sees is already in device px; lineweights and
//! dash patterns are paper-mm properties and are scaled once here.

use crate::coverage::StripParams;
use crate::plan::{parse_hex_color, Entity, Layer, Plan, DEFAULT_COLOR, PROPOSED_COLOR};

/// Proposed / non-confirmed ghost styling fixed by the contract.
pub const DASH_ON_MM: f64 = 2.0;
pub const DASH_OFF_MM: f64 = 1.0;

/// Arc flattening tolerance: maximum chord sagitta in device px.
pub const ARC_SAGITTA_PX: f64 = 0.10;
/// Upper bound on chords per arc / circle (pathological radii).
pub const ARC_MAX_STEPS: usize = 8192;

/// Number of chords used to flatten an arc of `radius_um` and `sweep_deg`
/// (signed) at `px_per_mm` — the single definition shared by the display
/// list builder and the synthetic plan generator.
pub fn arc_chords_for(radius_um: f64, sweep_deg: f64, px_per_mm: f64) -> usize {
    let r_px = radius_um / 1000.0 * px_per_mm;
    let delta = if r_px > ARC_SAGITTA_PX {
        2.0 * (1.0 - ARC_SAGITTA_PX / r_px).clamp(-1.0, 1.0).acos()
    } else {
        std::f64::consts::FRAC_PI_8
    };
    let delta = delta.max(1e-4);
    let sweep = sweep_deg.to_radians().abs();
    ((sweep / delta).ceil() as usize).clamp(1, ARC_MAX_STEPS)
}

const BG_WHITE: [u8; 3] = [255, 255, 255];

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub width_px: u32,
    pub height_px: u32,
    pub px_per_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
}

impl View {
    /// Build a view for a paper size (µm) at `dpi` dots per inch.
    pub fn from_dpi(paper_w_um: i64, paper_h_um: i64, dpi: f64) -> Self {
        let px_per_mm = dpi / 25.4;
        let width_mm = paper_w_um as f64 / 1000.0;
        let height_mm = paper_h_um as f64 / 1000.0;
        let width_px = (width_mm * px_per_mm).round().max(1.0) as u32;
        let height_px = (height_mm * px_per_mm).round().max(1.0) as u32;
        View { width_px, height_px, px_per_mm, width_mm, height_mm }
    }

    /// Build a view with an exact pixel width; pixel height follows the paper
    /// aspect ratio.
    pub fn from_width(paper_w_um: i64, paper_h_um: i64, width_px: u32) -> Self {
        let width_mm = paper_w_um as f64 / 1000.0;
        let height_mm = paper_h_um as f64 / 1000.0;
        let px_per_mm = width_px as f64 / width_mm;
        let height_px = (height_mm * px_per_mm).round().max(1.0) as u32;
        View { width_px: width_px.max(1), height_px, px_per_mm, width_mm, height_mm }
    }

    /// Build a view with an exact pixel size (paper mapped to fill W x H).
    pub fn from_size(paper_w_um: i64, paper_h_um: i64, width_px: u32, height_px: u32) -> Self {
        let width_mm = paper_w_um as f64 / 1000.0;
        let height_mm = paper_h_um as f64 / 1000.0;
        let px_per_mm = (width_px as f64 / width_mm).min(height_px as f64 / height_mm);
        View {
            width_px: width_px.max(1),
            height_px: height_px.max(1),
            px_per_mm,
            width_mm,
            height_mm,
        }
    }

    #[inline]
    pub fn paper_um_to_px(&self, x_um: f64, y_um: f64) -> [f64; 2] {
        let s = self.px_per_mm / 1000.0;
        [x_um * s, self.height_px as f64 - y_um * s]
    }

    #[inline]
    pub fn paper_mm_to_px(&self, x_mm: f64, y_mm: f64) -> [f64; 2] {
        [x_mm * self.px_per_mm, self.height_px as f64 - y_mm * self.px_per_mm]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Stroke {
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// unit direction a -> b
    pub ux: f64,
    pub uy: f64,
    pub len: f64,
    /// half lineweight in device px
    pub half: f64,
    pub color: [u8; 3],
    /// device-px bounding box already expanded by half + 1 px, clipped to
    /// nothing (the rasteriser clips to image / tile).
    pub bbox: [f64; 4],
    pub sp: StripParams,
}

#[derive(Clone, Debug)]
pub struct Fill {
    pub poly: Vec<[f64; 2]>,
    pub color: [u8; 3],
    /// bounding box expanded by 1 px for antialiased edges
    pub bbox: [f64; 4],
}

/// A set of quads of one colour composited as a single union primitive
/// (used for text glyph blocks so touching rows/cells do not double-blend
/// their anti-aliased edges against each other).
#[derive(Clone, Debug)]
pub struct FillSet {
    pub quads: Vec<[[f64; 2]; 4]>,
    pub color: [u8; 3],
    pub bbox: [f64; 4],
}

#[derive(Clone, Debug)]
pub enum Prim {
    Stroke(Stroke),
    Fill(Fill),
    FillSet(FillSet),
}

impl Prim {
    #[inline]
    pub fn bbox(&self) -> [f64; 4] {
        match self {
            Prim::Stroke(s) => s.bbox,
            Prim::Fill(f) => f.bbox,
            Prim::FillSet(s) => s.bbox,
        }
    }
    pub fn color(&self) -> [u8; 3] {
        match self {
            Prim::Stroke(s) => s.color,
            Prim::Fill(f) => f.color,
            Prim::FillSet(s) => s.color,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DlStats {
    /// entities drawn (after hidden layers / unknown kinds are excluded)
    pub entities: usize,
    /// stroke primitives (after arc flattening and dashing)
    pub strokes: usize,
    /// fill primitives (proto fills + text glyph blocks)
    pub fills: usize,
    /// dash pieces emitted by dashing
    pub dash_pieces: usize,
    /// chords produced by arc / circle flattening
    pub arc_chords: usize,
    /// text entities rendered with the built-in 5x7 font
    pub texts: usize,
    /// entities skipped (hidden layer, empty geometry, zero lineweight)
    pub skipped: usize,
}

#[derive(Clone, Debug)]
pub struct DisplayList {
    pub prims: Vec<Prim>,
    pub stats: DlStats,
    pub view: View,
}

impl DisplayList {
    pub fn mem_bytes(&self) -> usize {
        let mut n = self.prims.len() * std::mem::size_of::<Prim>();
        for p in &self.prims {
            match p {
                Prim::Fill(f) => n += f.poly.len() * std::mem::size_of::<[f64; 2]>(),
                Prim::FillSet(s) => n += s.quads.len() * std::mem::size_of::<[[f64; 2]; 4]>(),
                Prim::Stroke(_) => {}
            }
        }
        n
    }
}

#[derive(Clone, Copy)]
struct Style {
    color: [u8; 3],
    half_px: f64,
    dashed: bool,
    proposed: bool,
}

struct Builder {
    view: View,
    prims: Vec<Prim>,
    stats: DlStats,
}

/// Build the display list for a plan.
///
/// Draw order (deterministic): layers in document order; within a layer,
/// confirmed entities in document order, each entity's fill (if any) before
/// its strokes; then every non-confirmed (proposed / unknown-state) entity in
/// document order on top, dashed in #7C3AED. Entities on hidden layers are
/// skipped. A state other than `"confirmed"` is never drawn as issued.
pub fn build_display_list(plan: &Plan, view: &View) -> DisplayList {
    let mut b = Builder {
        view: *view,
        prims: Vec::with_capacity(estimate_prim_capacity(plan, view)),
        stats: DlStats::default(),
    };

    // layer order: declared layers first, then any undeclared layer names
    let mut order: Vec<&str> = plan.layers.iter().map(|l| l.name.as_str()).collect();
    for e in &plan.entities {
        if !order.iter().any(|n| *n == e.layer.as_str()) {
            order.push(e.layer.as_str());
        }
    }
    let layer_of = |name: &str| -> Option<&Layer> { plan.layers.iter().find(|l| l.name == name) };

    let is_confirmed = |e: &Entity| e.state == "confirmed";

    // pass 1: confirmed, per layer, in document order
    for lname in &order {
        let layer = layer_of(lname);
        let visible = layer.map(|l| l.visible).unwrap_or(true);
        if !visible {
            continue;
        }
        for e in &plan.entities {
            if e.layer == *lname && is_confirmed(e) {
                b.emit_entity(e, layer);
            }
        }
    }
    // pass 2: proposed (anything not confirmed) in document order
    for e in &plan.entities {
        if !is_confirmed(e) {
            let layer = layer_of(&e.layer);
            if layer.map(|l| l.visible).unwrap_or(true) {
                b.emit_entity(e, layer);
            }
        }
    }

    b.stats.fills = b.prims.iter().filter(|p| matches!(p, Prim::Fill(_) | Prim::FillSet(_))).count();
    b.stats.strokes = b.prims.iter().filter(|p| matches!(p, Prim::Stroke(_))).count();

    DisplayList { prims: b.prims, stats: b.stats, view: *view }
}

/// Cheap upper-ish estimate of the number of primitives (logical segments,
/// with a 4x allowance for dashes on non-confirmed entities and 12 quads per
/// text character) so the display list does not repeatedly reallocate.
fn estimate_prim_capacity(plan: &Plan, view: &View) -> usize {
    let mut n = 16usize;
    for e in &plan.entities {
        let extra = if e.state == "confirmed" { 1 } else { 4 };
        match e.kind.as_str() {
            "line" => n += extra,
            "polyline" => {
                n += (e.points_um.len().saturating_sub(1) + usize::from(e.closed && e.points_um.len() >= 2)) * extra;
            }
            "arc" => {
                if e.radius_um > 0 && e.sweep_mdeg != 0 {
                    n += arc_chords_for(e.radius_um as f64, e.sweep_mdeg as f64 / 1000.0, view.px_per_mm) * extra;
                }
            }
            "circle" => {
                if e.radius_um > 0 {
                    n += arc_chords_for(e.radius_um as f64, 360.0, view.px_per_mm) * extra;
                }
            }
            "text" => n += e.text.chars().count() * 12,
            _ => {}
        }
    }
    n.min(8_000_000)
}

impl Builder {
    fn style_for(&self, e: &Entity, layer: Option<&Layer>) -> Style {
        let lw_mm = layer.map(|l| l.lineweight_mm).unwrap_or(crate::plan::DEFAULT_LINEWEIGHT_MM);
        let half_px = lw_mm.max(0.0) * self.view.px_per_mm * 0.5;
        if e.state == "confirmed" {
            let color = layer.map(|l| l.rgb()).unwrap_or(DEFAULT_COLOR);
            let dashed = layer.map(|l| l.is_dashed()).unwrap_or(false);
            Style { color, half_px, dashed, proposed: false }
        } else {
            Style { color: PROPOSED_COLOR, half_px, dashed: true, proposed: true }
        }
    }

    fn emit_entity(&mut self, e: &Entity, layer: Option<&Layer>) {
        let st = self.style_for(e, layer);
        let before = self.prims.len();
        match e.kind.as_str() {
            "line" => {
                let a = self.view.paper_um_to_px(e.a_um[0] as f64, e.a_um[1] as f64);
                let b = self.view.paper_um_to_px(e.b_um[0] as f64, e.b_um[1] as f64);
                self.emit_path(&[a, b], false, &st);
            }
            "polyline" => {
                if e.points_um.len() >= 2 {
                    let pts_px: Vec<[f64; 2]> = e
                        .points_um
                        .iter()
                        .map(|p| self.view.paper_um_to_px(p[0] as f64, p[1] as f64))
                        .collect();
                    // proto extension: optional fill on closed polylines
                    if e.closed {
                        if let Some(fill_hex) = &e.fill {
                            let pts_mm: Vec<[f64; 2]> = e
                                .points_um
                                .iter()
                                .map(|p| self.view.paper_mm_to_px(p[0] as f64 / 1000.0, p[1] as f64 / 1000.0))
                                .collect();
                            let color = parse_hex_color(fill_hex).unwrap_or(st.color);
                            self.emit_fill(&pts_mm, color);
                        }
                    }
                    self.emit_path(&pts_px, e.closed, &st);
                } else {
                    self.stats.skipped += 1;
                }
            }
            "arc" => {
                if e.radius_um <= 0 || e.sweep_mdeg == 0 {
                    self.stats.skipped += 1;
                    return;
                }
                let pts = self.flatten_arc(
                    e.center_um,
                    e.radius_um as f64,
                    e.start_mdeg as f64 / 1000.0,
                    e.sweep_mdeg as f64 / 1000.0,
                );
                self.stats.arc_chords += pts.len().saturating_sub(1);
                self.emit_path(&pts, false, &st);
            }
            "circle" => {
                if e.radius_um <= 0 {
                    self.stats.skipped += 1;
                    return;
                }
                let pts = self.flatten_arc(e.center_um, e.radius_um as f64, 0.0, 360.0);
                self.stats.arc_chords += pts.len().saturating_sub(1);
                self.emit_path(&pts, false, &st);
            }
            "text" => {
                if e.text.is_empty() || e.height_um <= 0 {
                    self.stats.skipped += 1;
                    return;
                }
                self.stats.texts += 1;
                self.emit_text(e, st.color);
            }
            _ => {
                self.stats.skipped += 1;
            }
        }
        if self.prims.len() > before {
            self.stats.entities += 1;
        }
    }

    /// Flatten an arc in paper space (degrees, CCW positive) into device-px
    /// points, chord sagitta <= ARC_SAGITTA_PX.
    fn flatten_arc(&self, center_um: [i64; 2], radius_um: f64, start_deg: f64, sweep_deg: f64) -> Vec<[f64; 2]> {
        let r_mm = radius_um / 1000.0;
        let start = start_deg.to_radians();
        let sweep = sweep_deg.to_radians();
        let n = arc_chords_for(radius_um, sweep_deg, self.view.px_per_mm);
        let cx_mm = center_um[0] as f64 / 1000.0;
        let cy_mm = center_um[1] as f64 / 1000.0;
        let mut pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let a = start + sweep * (i as f64) / (n as f64);
            pts.push(self.view.paper_mm_to_px(cx_mm + r_mm * a.cos(), cy_mm + r_mm * a.sin()));
        }
        pts
    }

    fn emit_segment(&mut self, a: [f64; 2], b: [f64; 2], half: f64, color: [u8; 3]) {
        if half <= 0.0 {
            return;
        }
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = dx.hypot(dy);
        let (ux, uy) = if len > 1e-12 { (dx / len, dy / len) } else { (1.0, 0.0) };
        let margin = half + 1.0;
        let bbox = [
            a[0].min(b[0]) - margin,
            a[1].min(b[1]) - margin,
            a[0].max(b[0]) + margin,
            a[1].max(b[1]) + margin,
        ];
        let sp = StripParams::new(-uy, ux);
        self.prims.push(Prim::Stroke(Stroke { a, b, ux, uy, len, half, color, bbox, sp }));
    }

    /// Emit a polyline (device-px points), dashing if the style asks for it.
    /// Allocation-free: walks the segments, closing back to the first point
    /// when `closed` and the caller did not repeat it.
    fn emit_path(&mut self, pts: &[[f64; 2]], closed: bool, st: &Style) {
        let n = pts.len();
        if n < 2 || st.half_px <= 0.0 {
            return;
        }
        let first = pts[0];
        let last = pts[n - 1];
        let close_extra = closed && ((first[0] - last[0]).abs() > 1e-9 || (first[1] - last[1]).abs() > 1e-9);
        let seg_count = (n - 1) + if close_extra { 1 } else { 0 };
        let seg = |k: usize| -> ([f64; 2], [f64; 2]) {
            let a = pts[k];
            let b = if k + 1 < n { pts[k + 1] } else { first };
            (a, b)
        };
        if !st.dashed {
            for k in 0..seg_count {
                let (a, b) = seg(k);
                self.emit_segment(a, b, st.half_px, st.color);
            }
            return;
        }
        let on = DASH_ON_MM * self.view.px_per_mm;
        let off = DASH_OFF_MM * self.view.px_per_mm;
        let period = on + off;
        let mut phase = 0.0f64; // distance into the pattern, 0 = start of a dash
        for k in 0..seg_count {
            let (a, b) = seg(k);
            let seg_len = (b[0] - a[0]).hypot(b[1] - a[1]);
            // mirror of dash_pieces_for_straight (same threshold)
            if seg_len <= 1e-12 {
                continue;
            }
            let ux = (b[0] - a[0]) / seg_len;
            let uy = (b[1] - a[1]) / seg_len;
            let mut pos = 0.0;
            while pos < seg_len - 1e-12 {
                let in_dash = phase < on;
                let remain = if in_dash { on - phase } else { period - phase };
                let step = remain.min(seg_len - pos);
                if in_dash {
                    let p0 = [a[0] + ux * pos, a[1] + uy * pos];
                    let p1 = [a[0] + ux * (pos + step), a[1] + uy * (pos + step)];
                    self.emit_segment(p0, p1, st.half_px, st.color);
                    self.stats.dash_pieces += 1;
                }
                pos += step;
                phase += step;
                if phase >= period - 1e-9 {
                    phase = 0.0;
                }
            }
        }
    }

    fn emit_fill(&mut self, poly: &[[f64; 2]], color: [u8; 3]) {
        if poly.len() < 3 {
            return;
        }
        let mut x0 = f64::INFINITY;
        let mut y0 = f64::INFINITY;
        let mut x1 = f64::NEG_INFINITY;
        let mut y1 = f64::NEG_INFINITY;
        for p in poly {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        self.prims.push(Prim::Fill(Fill {
            poly: poly.to_vec(),
            color,
            bbox: [x0 - 1.0, y0 - 1.0, x1 + 1.0, y1 + 1.0],
        }));
    }

    /// Built-in 5x7 bitmap font placeholder: every lit font cell is emitted
    /// as a rotated anti-aliased fill quad (horizontally adjacent cells in a
    /// row are merged into one run). Cap height = height_um; position is the
    /// bottom-left of the first cell; rotation is CCW in paper degrees.
    fn emit_text(&mut self, e: &Entity, color: [u8; 3]) {
        let unit_mm = e.height_um as f64 / 1000.0 / 7.0;
        if unit_mm <= 0.0 {
            return;
        }
        let pos_x = e.position_um[0] as f64 / 1000.0;
        let pos_y = e.position_um[1] as f64 / 1000.0;
        let rot = (e.rotation_mdeg as f64 / 1000.0).to_radians();
        let (sr, cr) = rot.sin_cos();
        let to_px = |lx: f64, ly: f64| -> [f64; 2] {
            let x = pos_x + lx * cr - ly * sr;
            let y = pos_y + lx * sr + ly * cr;
            self.view.paper_mm_to_px(x, y)
        };
        let mut quads: Vec<[[f64; 2]; 4]> = Vec::new();
        for (ci, ch) in e.text.chars().enumerate() {
            let rows = glyph_rows(ch);
            let base_x = ci as f64 * 6.0 * unit_mm;
            // Merge lit cells first horizontally into runs and then vertically
            // into blocks, so stems and bars become single rects (fewer
            // edges for the fill scanline; touching blocks of one colour are
            // unioned by the FillSet primitive anyway).
            // block = (col0, col1, first_row, last_row, matched_this_row)
            let mut blocks: Vec<(usize, usize, usize, usize, bool)> = Vec::new();
            for (ri, row) in rows.iter().enumerate() {
                for b in blocks.iter_mut() {
                    b.4 = false;
                }
                let mut c = 0usize;
                while c < 5 {
                    if row & (1 << (4 - c)) != 0 {
                        let c0 = c;
                        while c < 5 && row & (1 << (4 - c)) != 0 {
                            c += 1;
                        }
                        let c1 = c;
                        let mut merged = false;
                        for b in blocks.iter_mut() {
                            if !b.4 && b.3 + 1 == ri && b.0 == c0 && b.1 == c1 {
                                b.3 = ri;
                                b.4 = true;
                                merged = true;
                                break;
                            }
                        }
                        if !merged {
                            blocks.push((c0, c1, ri, ri, true));
                        }
                    } else {
                        c += 1;
                    }
                }
            }
            for (c0, c1, ri0, ri1, _) in blocks {
                let x0 = base_x + c0 as f64 * unit_mm;
                let x1 = base_x + c1 as f64 * unit_mm;
                // row 0 is the top row of the glyph
                let y0 = (6 - ri1) as f64 * unit_mm;
                let y1 = (7 - ri0) as f64 * unit_mm;
                quads.push([to_px(x0, y0), to_px(x1, y0), to_px(x1, y1), to_px(x0, y1)]);
            }
        }
        if quads.is_empty() {
            return;
        }
        let mut x0 = f64::INFINITY;
        let mut y0 = f64::INFINITY;
        let mut x1 = f64::NEG_INFINITY;
        let mut y1 = f64::NEG_INFINITY;
        for q in &quads {
            for p in q {
                x0 = x0.min(p[0]);
                y0 = y0.min(p[1]);
                x1 = x1.max(p[0]);
                y1 = y1.max(p[1]);
            }
        }
        self.prims.push(Prim::FillSet(FillSet {
            quads,
            color,
            bbox: [x0 - 1.0, y0 - 1.0, x1 + 1.0, y1 + 1.0],
        }));
    }
}

/// Number of dash pieces `emit_path` emits for one straight segment of
/// `len_px` device px at `px_per_mm`, with the proposed 2 mm / 1 mm pattern.
/// Used by the synthetic generator so its stroke-primitive budget is exact.
pub fn dash_pieces_for_straight(len_px: f64, px_per_mm: f64) -> usize {
    if len_px <= 1e-12 {
        return 0;
    }
    let on = DASH_ON_MM * px_per_mm;
    let off = DASH_OFF_MM * px_per_mm;
    let period = on + off;
    let mut phase = 0.0f64;
    let mut pos = 0.0f64;
    let mut pieces = 0usize;
    while pos < len_px - 1e-12 {
        let in_dash = phase < on;
        let remain = if in_dash { on - phase } else { period - phase };
        let step = remain.min(len_px - pos);
        if in_dash {
            pieces += 1;
        }
        pos += step;
        phase += step;
        if phase >= period - 1e-9 {
            phase = 0.0;
        }
    }
    pieces
}

/// Built-in 5x7 bitmap font (rows top to bottom, 5 bits each, MSB = left).
/// Lowercase is mapped to uppercase; unknown characters render as '?'.
pub fn glyph_rows(ch: char) -> [u8; 7] {
    const GLYPHS: &[(char, [&str; 7])] = &[
        ('A', [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"]),
        ('B', ["####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."]),
        ('C', [".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."]),
        ('D', ["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."]),
        ('E', ["#####", "#....", "#....", "####.", "#....", "#....", "#####"]),
        ('F', ["#####", "#....", "#....", "####.", "#....", "#....", "#...."]),
        ('G', [".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".###."]),
        ('H', ["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"]),
        ('I', ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "#####"]),
        ('J', ["..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##.."]),
        ('K', ["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"]),
        ('L', ["#....", "#....", "#....", "#....", "#....", "#....", "#####"]),
        ('M', ["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"]),
        ('N', ["#...#", "##..#", "#.#.#", "#.#.#", "#..##", "#...#", "#...#"]),
        ('O', [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."]),
        ('P', ["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."]),
        ('Q', [".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#"]),
        ('R', ["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"]),
        ('S', [".####", "#....", "#....", ".###.", "....#", "....#", "####."]),
        ('T', ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."]),
        ('U', ["#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."]),
        ('V', ["#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.."]),
        ('W', ["#...#", "#...#", "#...#", "#.#.#", "#.#.#", "##.##", "#...#"]),
        ('X', ["#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"]),
        ('Y', ["#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.."]),
        ('Z', ["#####", "....#", "...#.", "..#..", ".#...", "#....", "#####"]),
        ('0', [".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###."]),
        ('1', ["..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."]),
        ('2', [".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"]),
        ('3', ["####.", "....#", "....#", ".###.", "....#", "....#", "####."]),
        ('4', ["...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."]),
        ('5', ["#####", "#....", "####.", "....#", "....#", "#...#", ".###."]),
        ('6', [".###.", "#....", "#....", "####.", "#...#", "#...#", ".###."]),
        ('7', ["#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."]),
        ('8', [".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."]),
        ('9', [".###.", "#...#", "#...#", ".####", "....#", "....#", ".###."]),
        ('-', [".....", ".....", ".....", "#####", ".....", ".....", "....."]),
        ('.', [".....", ".....", ".....", ".....", ".....", ".##..", ".##.."]),
        ('/', ["....#", "...#.", "...#.", "..#..", ".#...", ".#...", "#...."]),
        (':', [".....", ".##..", ".##..", ".....", ".##..", ".##..", "....."]),
        ('(', ["...#.", "..#..", ".#...", ".#...", ".#...", "..#..", "...#."]),
        (')', [".#...", "..#..", "...#.", "...#.", "...#.", "..#..", ".#..."]),
        ('?', [".###.", "#...#", "....#", "...#.", "..#..", ".....", "..#.."]),
        (' ', [".....", ".....", ".....", ".....", ".....", ".....", "....."]),
    ];
    let up = ch.to_ascii_uppercase();
    if let Some((_, rows)) = GLYPHS.iter().find(|(c, _)| *c == up) {
        let mut out = [0u8; 7];
        for (i, row) in rows.iter().enumerate() {
            let mut bits = 0u8;
            for (j, b) in row.bytes().enumerate() {
                if b == b'#' {
                    bits |= 1 << (4 - j);
                }
            }
            out[i] = bits;
        }
        return out;
    }
    glyph_rows('?')
}

pub const BACKGROUND: [u8; 3] = BG_WHITE;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::parse_plan;

    fn mini_plan() -> Plan {
        let json = r##"{
          "schema": "scarpa.plan/1", "name": "t",
          "paper": { "width_um": 40000, "height_um": 30000 },
          "layers": [
            { "name": "0", "color": "#1B222A", "lineweight_mm": 0.25, "linetype": "continuous", "visible": true, "locked": false },
            { "name": "hide", "color": "#FF0000", "lineweight_mm": 0.5, "linetype": "continuous", "visible": false, "locked": false }
          ],
          "entities": [
            { "id": "e1", "kind": "line", "layer": "0", "state": "confirmed", "a_um": [0, 0], "b_um": [20000, 0] },
            { "id": "e2", "kind": "line", "layer": "hide", "state": "confirmed", "a_um": [0, 0], "b_um": [20000, 0] },
            { "id": "e3", "kind": "line", "layer": "0", "state": "proposed", "a_um": [0, 5000], "b_um": [20000, 5000] },
            { "id": "e4", "kind": "polyline", "layer": "0", "state": "confirmed", "closed": true,
              "points_um": [[0,0],[10000,0],[10000,10000],[0,10000]], "fill": "#EEEEEE" },
            { "id": "e5", "kind": "text", "layer": "0", "state": "confirmed", "position_um": [1000, 1000], "height_um": 3500, "text": "HI" },
            { "id": "e6", "kind": "nope", "layer": "0", "state": "confirmed" }
          ],
          "next_id": 7
        }"##;
        parse_plan(json).unwrap()
    }

    #[test]
    fn proposed_is_dashed_purple_and_hidden_layers_are_skipped() {
        let plan = mini_plan();
        let view = View::from_dpi(40000, 30000, 127.0); // 5 px/mm -> 200 x 150
        assert_eq!((view.width_px, view.height_px), (200, 150));
        let dl = build_display_list(&plan, &view);
        assert_eq!(dl.stats.skipped, 1);
        let proposed: Vec<&Stroke> = dl
            .prims
            .iter()
            .filter_map(|p| match p {
                Prim::Stroke(s) if s.color == PROPOSED_COLOR => Some(s),
                _ => None,
            })
            .collect();
        assert!(!proposed.is_empty());
        assert!(proposed.len() >= 3, "20 mm line at 5 px/mm with 2/1 mm dashes has >= 3 dashes");
        for s in &proposed {
            assert!(s.len <= DASH_ON_MM * view.px_per_mm + 1e-6);
        }
        // hidden layer entity must not appear (no pure red primitive)
        assert!(dl.prims.iter().all(|p| p.color() != [255, 0, 0]));
        // stats: 100mm of line on layer 0 + 4*10mm polyline + text
        assert_eq!(dl.stats.texts, 1);
        assert!(dl.stats.fills >= 2);
    }

    #[test]
    fn arc_flattening_respects_sagitta() {
        let view = View::from_dpi(420000, 297000, 127.0);
        let dl = build_display_list(
            &parse_plan(
                r##"{"schema":"scarpa.plan/1","paper":{"width_um":420000,"height_um":297000},
                "layers":[{"name":"0","color":"#000000","lineweight_mm":0.25}],
                "entities":[{"id":"e1","kind":"arc","layer":"0","state":"confirmed",
                  "center_um":[200000,150000],"radius_um":40000,"start_mdeg":0,"sweep_mdeg":90000}]}"##,
            )
            .unwrap(),
            &view,
        );
        let strokes: Vec<&Stroke> = dl
            .prims
            .iter()
            .filter_map(|p| match p {
                Prim::Stroke(s) => Some(s),
                _ => None,
            })
            .collect();
        assert!(strokes.len() > 20);
        // every vertex should sit on the paper circle (radius 200 px, centre
        // (1000, 1485-750)); chord sagitta = r - sqrt(r^2 - (c/2)^2)
        let c = [200.0 * 5.0, 1485.0 - 150.0 * 5.0];
        for s in &strokes {
            for p in [s.a, s.b] {
                let r = (p[0] - c[0]).hypot(p[1] - c[1]);
                assert!((r - 200.0).abs() < 1e-6, "vertex radius {r}");
            }
            let sag = 200.0 - (200.0f64.powi(2) - (s.len / 2.0).powi(2)).sqrt();
            assert!(sag <= ARC_SAGITTA_PX + 1e-6, "chord sagitta {sag} > tol");
        }
    }

    #[test]
    fn font_glyphs_are_well_formed() {
        for ch in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-./:()? ".chars() {
            let rows = glyph_rows(ch);
            // 5 bits per row max
            assert!(rows.iter().all(|r| *r < 32));
        }
        assert_ne!(glyph_rows('A'), glyph_rows(' '));
    }
}
