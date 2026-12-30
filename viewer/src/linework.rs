//! RQ-172 "linework-card-v1": a synthetic linework test card rendered
//! offscreen with wgpu through single-pass analytic fragment shaders (no
//! temporal accumulation, no TAA, no feedback between frames, no MSAA
//! reliance, no textures of previous frames) and compared against a CPU
//! supersampled reference computed in f64 in this module.
//!
//! Card (declared in the JSON output and in docs/phase10-viewer.md):
//!   * straight strokes at the four ISO pen weights 0.13 / 0.18 / 0.25 /
//!     0.35 mm, horizontal, vertical, 45 deg and 135 deg;
//!   * circular arcs (quarter arcs) at two radii (44 px and 22 px) across
//!     the same four weights — the 0.13 / 0.18 / 0.25 mm arcs are thinner
//!     than 1 px;
//!   * two hatched fill regions: a 45 deg single hatch and a 45/135 deg
//!     cross hatch (90 deg crossing) at a declared 6 px spacing, drawn with
//!     the 0.13 mm pen. The polygon fill face is hard-edged (no AA on the
//!     polygon boundary): that is the stated limit of the card.
//!
//! Paper-to-pixel mapping: 96 dpi at DPR 1 => PX_PER_MM_PAPER = 96/25.4 =
//! 3.779527559055118 px per paper mm. At 1:100 a 0.25 mm pen draws a 25 mm
//! wide line in the model (the card text is 0.25 mm on paper).
//!
//! Variants rendered in one bench call:
//!   good       analytic box-filter coverage in the fragment shader,
//!              sample_count 1 (the card under test)
//!   msaa_only  control: the same geometry tessellated into triangles in a
//!              4x hardware-MSAA pass, flat alpha 1 inside the geometry,
//!              resolved to a 1-sample target; no analytic coverage
//!   defect     control: analytic coverage quantised to 1 bit (>= 0.5)

use bytemuck::{Pod, Zeroable};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

pub const CARD_W: u32 = 720;
pub const CARD_H: u32 = 480;
/// 96 dpi, DPR 1: paper mm -> device px.
pub const PX_PER_MM_PAPER: f64 = 96.0 / 25.4;
/// Paper scale of the card: 1:100 (1 mm on paper = 100 mm in the model).
pub const SCALE_DENOMINATOR: f64 = 100.0;
/// ISO line weights on paper, mm.
pub const WEIGHTS_MM: [f64; 4] = [0.13, 0.18, 0.25, 0.35];
/// Supersample grid of the CPU reference (samples per pixel per axis).
/// Declared N = 128: 16 384 samples per pixel. Measured channel residual of
/// the card against this grid: 8/255 at N = 16, 2/255 at N = 64, 1/255 at
/// N = 128, so at the declared N the channel criterion (<= 2/255) is decided
/// by the renderer, not by the reference grid.
pub const SUPERSAMPLE_N: u32 = 128;
pub const FIELD_RGB: [u8; 3] = [247, 245, 239];
pub const INK_RGB: [u8; 3] = [27, 33, 38];
pub const FACE_RGB: [u8; 3] = [228, 222, 208];
pub const HATCH_SPACING_PX: f64 = 6.0;
pub const HATCH_PEN_MM: f64 = 0.13;
/// Pixels whose centre is closer than this to a hard-edged polygon boundary
/// are excluded from the channel metric (and reported separately).
pub const EDGE_BAND_PX: f64 = 1.0;
/// A primitive's compared region is its geometry bounding box grown by this
/// many device px (bigger than half_px + 0.5 for every pen in the card).
pub const BOX_MARGIN_PX: f64 = 2.0;
pub const COVERAGE_LIMIT_PX: f64 = 0.5;
pub const CHANNEL_LIMIT: u32 = 2;
/// Recovery channel of the coverage estimate (R has the largest contrast).
pub const RECOVERY_CHANNEL: &str = "R";

pub fn weight_px(w_mm: f64) -> f64 {
    w_mm * PX_PER_MM_PAPER
}

pub fn weight_model_mm(w_mm: f64) -> f64 {
    w_mm * SCALE_DENOMINATOR
}

fn r6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

// ------------------------------------------------------------- geometry ---

#[derive(Clone, Debug)]
struct Family {
    nx: f64,
    ny: f64,
    spacing: f64,
}

#[derive(Clone, Debug)]
enum Shape {
    Segment { a: [f64; 2], b: [f64; 2] },
    Arc { c: [f64; 2], r: f64, a0: f64, sweep: f64 },
    Hatch { poly: Vec<[f64; 2]>, families: Vec<Family> },
}

#[derive(Clone, Debug)]
struct Prim {
    label: String,
    weight: usize,
    half_px: f64,
    shape: Shape,
    /// Tight geometry bounding box in device px (before BOX_MARGIN_PX).
    bbox: [f64; 4],
}

fn tight_bbox(shape: &Shape) -> [f64; 4] {
    match shape {
        Shape::Segment { a, b } => [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])],
        Shape::Arc { c, r, a0, sweep } => {
            let mut mn = [f64::MAX, f64::MAX];
            let mut mx = [f64::MIN, f64::MIN];
            let mut consider = |ang: f64| {
                let x = c[0] + r * ang.cos();
                let y = c[1] + r * ang.sin();
                mn[0] = mn[0].min(x);
                mn[1] = mn[1].min(y);
                mx[0] = mx[0].max(x);
                mx[1] = mx[1].max(y);
            };
            let n = 64;
            for i in 0..=n {
                consider(a0 + sweep * i as f64 / n as f64);
            }
            let mut k = (a0 / std::f64::consts::FRAC_PI_2).ceil() as i64;
            loop {
                let ang = k as f64 * std::f64::consts::FRAC_PI_2;
                if ang > a0 + sweep {
                    break;
                }
                consider(ang);
                k += 1;
            }
            [mn[0], mn[1], mx[0], mx[1]]
        }
        Shape::Hatch { poly, .. } => {
            let mut mn = [f64::MAX, f64::MAX];
            let mut mx = [f64::MIN, f64::MIN];
            for v in poly {
                mn[0] = mn[0].min(v[0]);
                mn[1] = mn[1].min(v[1]);
                mx[0] = mx[0].max(v[0]);
                mx[1] = mx[1].max(v[1]);
            }
            [mn[0], mn[1], mx[0], mx[1]]
        }
    }
}

fn push_seg(prims: &mut Vec<Prim>, label: String, weight: usize, half_px: f64, a: [f64; 2], b: [f64; 2]) {
    let shape = Shape::Segment { a, b };
    let bbox = tight_bbox(&shape);
    prims.push(Prim { label, weight, half_px, shape, bbox });
}

fn push_arc(prims: &mut Vec<Prim>, label: String, weight: usize, half_px: f64, c: [f64; 2], r: f64, a0: f64, sweep: f64) {
    let shape = Shape::Arc { c, r, a0, sweep };
    let bbox = tight_bbox(&shape);
    prims.push(Prim { label, weight, half_px, shape, bbox });
}

fn push_hatch(prims: &mut Vec<Prim>, label: String, weight: usize, half_px: f64, poly: Vec<[f64; 2]>, families: Vec<Family>) {
    let shape = Shape::Hatch { poly, families };
    let bbox = tight_bbox(&shape);
    prims.push(Prim { label, weight, half_px, shape, bbox });
}

/// The linework card geometry. Every coordinate is in device px at DPR 1.
fn build_card() -> Vec<Prim> {
    let mut prims: Vec<Prim> = Vec::new();
    let tag = |w: f64| format!("{:.2}", w);

    // --- straight strokes: one 44 px band per ISO weight -------------------
    let band_h = 44.0;
    let y_top = 10.0;
    for (wi, &w_mm) in WEIGHTS_MM.iter().enumerate() {
        let half = weight_px(w_mm) * 0.5;
        let yc = y_top + wi as f64 * band_h + 18.0;
        let t = tag(w_mm);
        push_seg(&mut prims, format!("stroke-h-{t}"), wi, half, [16.0, yc], [176.0, yc]);
        push_seg(&mut prims, format!("stroke-v-{t}"), wi, half, [208.0, yc - 15.0], [208.0, yc + 15.0]);
        let k = 14.0;
        push_seg(&mut prims, format!("stroke-45-{t}"), wi, half, [240.0, yc - k], [240.0 + k, yc + k]);
        push_seg(&mut prims, format!("stroke-135-{t}"), wi, half, [300.0, yc + k], [300.0 + k, yc - k]);
    }

    // --- arcs: two radii (44 px, 22 px) across the same four weights ------
    let radii = [44.0f64, 22.0];
    let row_y = [196.0f64, 286.0];
    let col_x = [24.0f64, 200.0, 376.0, 552.0];
    for (ri, &r) in radii.iter().enumerate() {
        for (wi, &w_mm) in WEIGHTS_MM.iter().enumerate() {
            let half = weight_px(w_mm) * 0.5;
            let c = [col_x[wi] + 12.0 + r, row_y[ri] + 58.0];
            let a0 = -std::f64::consts::FRAC_PI_2;
            let sweep = std::f64::consts::FRAC_PI_2;
            push_arc(&mut prims, format!("arc-r{:.0}-{}", r, tag(w_mm)), wi, half, c, r, a0, sweep);
        }
    }

    // --- hatched fill regions: hard-edged faces, analytic hatch ink --------
    let hatch_half = weight_px(HATCH_PEN_MM) * 0.5;
    let s45 = std::f64::consts::FRAC_1_SQRT_2;
    // Normal (nx, ny) of a hatch family; lines run along (-ny, nx).
    let fam45 = Family { nx: -s45, ny: s45, spacing: HATCH_SPACING_PX }; // lines at +45 deg (down-right)
    let fam135 = Family { nx: -s45, ny: -s45, spacing: HATCH_SPACING_PX }; // lines at 135 deg (up-right)
    let poly_a = vec![[24.0, 388.0], [312.0, 388.0], [312.0, 460.0], [24.0, 460.0]];
    push_hatch(&mut prims, "hatch-45".to_string(), 0, hatch_half, poly_a, vec![fam45.clone()]);
    let poly_b = vec![[392.0, 388.0], [680.0, 388.0], [680.0, 460.0], [392.0, 460.0]];
    push_hatch(&mut prims, "hatch-cross-90".to_string(), 0, hatch_half, poly_b, vec![fam45, fam135]);

    prims
}

/// Pairwise disjointness of the compared regions (geometry bbox grown by
/// BOX_MARGIN_PX): a pixel belongs to at most one compared region.
fn boxes_disjoint(card: &[Prim]) -> bool {
    let boxes: Vec<[f64; 4]> = card
        .iter()
        .map(|p| [p.bbox[0] - BOX_MARGIN_PX, p.bbox[1] - BOX_MARGIN_PX, p.bbox[2] + BOX_MARGIN_PX, p.bbox[3] + BOX_MARGIN_PX])
        .collect();
    for i in 0..boxes.len() {
        for j in (i + 1)..boxes.len() {
            let a = boxes[i];
            let b = boxes[j];
            let overlap_x = a[0] < b[2] && b[0] < a[2];
            let overlap_y = a[1] < b[3] && b[1] < a[3];
            if overlap_x && overlap_y {
                return false;
            }
        }
    }
    true
}

// -------------------------------------------------------- CPU geometry ----

fn dist_point_seg(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if len2 > 0.0 { ((ap[0] * ab[0] + ap[1] * ab[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let dx = p[0] - (a[0] + ab[0] * t);
    let dy = p[1] - (a[1] + ab[1] * t);
    (dx * dx + dy * dy).sqrt()
}

fn dist_point_arc(p: [f64; 2], c: [f64; 2], r: f64, a0: f64, sweep: f64) -> f64 {
    let qx = p[0] - c[0];
    let qy = p[1] - c[1];
    let ang = qy.atan2(qx);
    let tau = std::f64::consts::TAU;
    let rel = ang - a0;
    let t = rel - tau * (rel / tau).floor();
    if t <= sweep {
        return (qx.hypot(qy) - r).abs();
    }
    let e0 = [c[0] + r * a0.cos(), c[1] + r * a0.sin()];
    let a1 = a0 + sweep;
    let e1 = [c[0] + r * a1.cos(), c[1] + r * a1.sin()];
    let d0 = (p[0] - e0[0]).hypot(p[1] - e0[1]);
    let d1 = (p[0] - e1[0]).hypot(p[1] - e1[1]);
    d0.min(d1)
}

/// True where the distance to the segment's centre line is at most `half`
/// (capsule = butt-sided rectangle plus two half-disc caps). Squared test,
/// no sqrt: the same region the fragment shader integrates exactly.
fn seg_ink(p: [f64; 2], a: [f64; 2], b: [f64; 2], half: f64) -> bool {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if len2 > 0.0 { ((ap[0] * ab[0] + ap[1] * ab[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let dx = p[0] - (a[0] + ab[0] * t);
    let dy = p[1] - (a[1] + ab[1] * t);
    dx * dx + dy * dy <= half * half
}

/// True where the distance to the true circular arc is at most `half`
/// (sweep in (0, pi]): radial distance inside the angular span, distance to
/// the nearest endpoint outside it. Squared test, no sqrt, no atan2.
fn arc_ink(p: [f64; 2], c: [f64; 2], r: f64, a0: f64, sweep: f64, half: f64) -> bool {
    let qx = p[0] - c[0];
    let qy = p[1] - c[1];
    let u0 = [a0.cos(), a0.sin()];
    let a1 = a0 + sweep;
    let u1 = [a1.cos(), a1.sin()];
    let am = a0 + 0.5 * sweep;
    let um = [am.cos(), am.sin()];
    let c0 = u0[0] * qy - u0[1] * qx;
    let c1 = u1[0] * qy - u1[1] * qx;
    let cm = um[0] * qx + um[1] * qy;
    if c0 >= 0.0 && c1 <= 0.0 && cm >= 0.0 {
        let r2 = qx * qx + qy * qy;
        let ro = r + half;
        let ri = (r - half).max(0.0);
        return r2 <= ro * ro && r2 >= ri * ri;
    }
    let e0 = [c[0] + u0[0] * r, c[1] + u0[1] * r];
    let e1 = [c[0] + u1[0] * r, c[1] + u1[1] * r];
    let d0x = p[0] - e0[0];
    let d0y = p[1] - e0[1];
    let d1x = p[0] - e1[0];
    let d1y = p[1] - e1[1];
    (d0x * d0x + d0y * d0y).min(d1x * d1x + d1y * d1y) <= half * half
}

/// True where the point is on a hatch line of the family: the nearest line of
/// the repeating lattice dot(p, n) = k * spacing is within `half`.
fn hatch_line_ink(p: [f64; 2], fam: &Family, half: f64) -> bool {
    let u = p[0] * fam.nx + p[1] * fam.ny;
    let k = (u / fam.spacing).round();
    (u - k * fam.spacing).abs() <= half
}

fn hatch_ink(p: [f64; 2], families: &[Family], half: f64) -> bool {
    families.iter().any(|fam| hatch_line_ink(p, fam, half))
}

fn point_in_poly(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let n = poly.len();
    let mut pos = 0;
    let mut neg = 0;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let cr = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        if cr > 0.0 {
            pos += 1;
        } else if cr < 0.0 {
            neg += 1;
        }
    }
    !(pos > 0 && neg > 0)
}

fn dist_poly_boundary(p: [f64; 2], poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    let mut d = f64::MAX;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        d = d.min(dist_point_seg(p, a, b));
    }
    d
}

// ------------------------------------------------------- CPU reference ----

struct Reference {
    /// Reference rendered image, W*H*3, 8-bit.
    rgb: Vec<u8>,
    /// Reference ink coverage per pixel: fraction of the N*N samples that are
    /// ink (mean over N*N samples).
    cov: Vec<f64>,
    /// Weight class per compared pixel, -1 = not compared.
    weight: Vec<i8>,
    /// Coverage recovery base and contrast on the recovery channel (R), per
    /// compared pixel: cov = (base - pixel) / contrast.
    base_r: Vec<f32>,
    contrast_r: Vec<f32>,
    /// 1 = pixel centre within EDGE_BAND_PX of a hard-edged polygon boundary.
    edge_band: Vec<u8>,
}

/// CPU supersampled reference: N*N samples per compared pixel in f64, each
/// sample classified by the geometric definitions (capsule / arc distance,
/// hatch line distance, hard-edged polygon inside test). No AA ramp: the
/// reference is ground truth, so the GPU's analytic coverage is judged
/// against the real covered fraction, not against a matching approximation.
/// Distance from the point to the nearest hatch line of any family.
fn hatch_dist(p: [f64; 2], families: &[Family]) -> f64 {
    let mut d = f64::MAX;
    for fam in families {
        let u = p[0] * fam.nx + p[1] * fam.ny;
        let k = (u / fam.spacing).round();
        d = d.min((u - k * fam.spacing).abs());
    }
    d
}

/// Half the diagonal of a pixel: no sample of a pixel is further than this
/// from the pixel centre (1/sqrt(2) rounded up).
const HALF_DIAG_PX: f64 = 0.70711;

/// Per-pixel accumulation state of the CPU reference while the card's
/// primitives are applied in card order. One pixel's state depends only on
/// its centre and the primitive list, never on another pixel: that is what
/// lets `compute_reference` evaluate pixels in parallel with bit-identical
/// output.
#[derive(Clone, Copy)]
struct PixelState {
    acc: [f64; 3],
    cov: f64,
    weight: i8,
    base_r: f32,
    contrast_r: f32,
    edge_band: u8,
}

impl PixelState {
    fn blank(field: [f64; 3]) -> Self {
        PixelState {
            acc: field,
            cov: 0.0,
            weight: -1,
            base_r: FIELD_RGB[0] as f32,
            contrast_r: (FIELD_RGB[0] as f64 - INK_RGB[0] as f64) as f32,
            edge_band: 0,
        }
    }
}

/// Apply one primitive to one pixel: the body of the serial reference loop,
/// a pure function of the pixel centre (px, py) and the primitive, with the
/// exact same per-sample arithmetic in the same order.
fn eval_pixel(
    st: &mut PixelState,
    prim: &Prim,
    px: usize,
    py: usize,
    n: u32,
    inv_n: f64,
    nn: f64,
    inv_nn: f64,
    field: [f64; 3],
    ink: [f64; 3],
    face: [f64; 3],
) {
    let half = prim.half_px;
    let centre = [px as f64 + 0.5, py as f64 + 0.5];
    let mut ink_samples = 0u32;
    let mut face_samples = 0u32;
    // Exact early-outs: every sample of the pixel lies within
    // HALF_DIAG_PX of the pixel centre, so a pixel whose centre is
    // further than half + HALF_DIAG_PX from the ink set has no ink
    // sample, and one whose centre is inside the polygon by more
    // than HALF_DIAG_PX and further than that from every hatch line
    // is all face. Neither shortcut changes a single sample.
    let mut outside = false;
    match &prim.shape {
        Shape::Segment { a, b } => {
            let d = dist_point_seg(centre, *a, *b);
            if d > half + HALF_DIAG_PX {
                outside = true;
            } else if d < half - HALF_DIAG_PX {
                ink_samples = nn as u32;
            } else {
                for sy in 0..n {
                    let y = py as f64 + (sy as f64 + 0.5) * inv_n;
                    for sx in 0..n {
                        let x = px as f64 + (sx as f64 + 0.5) * inv_n;
                        if seg_ink([x, y], *a, *b, half) {
                            ink_samples += 1;
                        }
                    }
                }
            }
        }
        Shape::Arc { c, r, a0, sweep } => {
            let d = dist_point_arc(centre, *c, *r, *a0, *sweep);
            if d > half + HALF_DIAG_PX {
                outside = true;
            } else if d < half - HALF_DIAG_PX {
                ink_samples = nn as u32;
            } else {
                for sy in 0..n {
                    let y = py as f64 + (sy as f64 + 0.5) * inv_n;
                    for sx in 0..n {
                        let x = px as f64 + (sx as f64 + 0.5) * inv_n;
                        if arc_ink([x, y], *c, *r, *a0, *sweep, half) {
                            ink_samples += 1;
                        }
                    }
                }
            }
        }
        Shape::Hatch { poly, families } => {
            let inside = point_in_poly(centre, poly);
            let db = dist_poly_boundary(centre, poly);
            if inside {
                if db > HALF_DIAG_PX && hatch_dist(centre, families) > half + HALF_DIAG_PX {
                    face_samples = nn as u32;
                } else {
                    for sy in 0..n {
                        let y = py as f64 + (sy as f64 + 0.5) * inv_n;
                        for sx in 0..n {
                            let x = px as f64 + (sx as f64 + 0.5) * inv_n;
                            let p = [x, y];
                            if point_in_poly(p, poly) {
                                if hatch_ink(p, families, half) {
                                    ink_samples += 1;
                                } else {
                                    face_samples += 1;
                                }
                            }
                        }
                    }
                }
            } else if db <= HALF_DIAG_PX {
                // The hard polygon edge may cross this pixel.
                for sy in 0..n {
                    let y = py as f64 + (sy as f64 + 0.5) * inv_n;
                    for sx in 0..n {
                        let x = px as f64 + (sx as f64 + 0.5) * inv_n;
                        let p = [x, y];
                        if point_in_poly(p, poly) {
                            if hatch_ink(p, families, half) {
                                ink_samples += 1;
                            } else {
                                face_samples += 1;
                            }
                        }
                    }
                }
            }
            // GPU hatch ink is recovered against the face when the
            // pixel centre is inside the polygon (the GPU's
            // hard-edged inside test), otherwise against the field.
            if inside {
                st.base_r = FACE_RGB[0] as f32;
                st.contrast_r = (FACE_RGB[0] as f64 - INK_RGB[0] as f64) as f32;
            } else {
                st.base_r = FIELD_RGB[0] as f32;
                st.contrast_r = (FIELD_RGB[0] as f64 - INK_RGB[0] as f64) as f32;
            }
            if db < EDGE_BAND_PX {
                st.edge_band = 1;
            }
        }
    }
    st.weight = prim.weight as i8;
    if matches!(prim.shape, Shape::Segment { .. } | Shape::Arc { .. }) {
        st.base_r = FIELD_RGB[0] as f32;
        st.contrast_r = (FIELD_RGB[0] as f64 - INK_RGB[0] as f64) as f32;
    }
    if outside {
        // No ink sample: the pixel stays pure field, coverage 0.
        return;
    }
    let field_samples = nn as u32 - ink_samples - face_samples;
    let ifr = ink_samples as f64 * inv_nn;
    let ffr = face_samples as f64 * inv_nn;
    let fld = field_samples as f64 * inv_nn;
    st.acc = [
        field[0] * fld + face[0] * ffr + ink[0] * ifr,
        field[1] * fld + face[1] * ffr + ink[1] * ifr,
        field[2] * fld + face[2] * ffr + ink[2] * ifr,
    ];
    st.cov = ifr;
}

/// Pixel range (x0, y0, x1, y1) one primitive can write: its geometry bbox
/// grown by BOX_MARGIN_PX, clamped to the card, upper bounds exclusive.
fn prim_pixel_box(prim: &Prim, w: usize, h: usize) -> (usize, usize, usize, usize) {
    let b = prim.bbox;
    let x0 = ((b[0] - BOX_MARGIN_PX).floor().max(0.0) as usize).min(w);
    let y0 = ((b[1] - BOX_MARGIN_PX).floor().max(0.0) as usize).min(h);
    let x1 = ((b[2] + BOX_MARGIN_PX).ceil().max(0.0) as usize).min(w);
    let y1 = ((b[3] + BOX_MARGIN_PX).ceil().max(0.0) as usize).min(h);
    (x0, y0, x1, y1)
}

fn compute_reference(card: &[Prim], n: u32) -> Reference {
    let w = CARD_W as usize;
    let h = CARD_H as usize;
    let field = [FIELD_RGB[0] as f64, FIELD_RGB[1] as f64, FIELD_RGB[2] as f64];
    let ink = [INK_RGB[0] as f64, INK_RGB[1] as f64, INK_RGB[2] as f64];
    let face = [FACE_RGB[0] as f64, FACE_RGB[1] as f64, FACE_RGB[2] as f64];
    let inv_n = 1.0 / n as f64;
    let nn = (n as f64) * (n as f64);
    let inv_nn = 1.0 / nn;
    let boxes: Vec<(usize, usize, usize, usize)> = card.iter().map(|prim| prim_pixel_box(prim, w, h)).collect();

    // Deterministic pixel-parallel evaluation. A pixel's accumulation is a
    // pure function of its centre and the primitive list (applied in card
    // order): no sample of one pixel reads another pixel's state. The card is
    // therefore cut into one-row column-segment tasks; each task replays the
    // serial primitive loop over its own pixels with the exact same per-sample
    // arithmetic in the same order, and the results are assembled in a fixed
    // task order, so the output is bit-identical to the serial loop whatever
    // the thread schedule. Workers pull tasks from a shared counter, so the
    // heavy rows (the hatched regions) spread evenly over the threads.
    const TASK_W: usize = 90;
    let n_chunks = (w + TASK_W - 1) / TASK_W;
    let n_tasks = h * n_chunks;
    let run_task = |task: usize| -> Vec<PixelState> {
        let py = task / n_chunks;
        let cx = task % n_chunks;
        let c0 = cx * TASK_W;
        let c1 = (c0 + TASK_W).min(w);
        let mut st = vec![PixelState::blank(field); c1 - c0];
        for (prim, &(x0, y0, x1, y1)) in card.iter().zip(boxes.iter()) {
            if py < y0 || py >= y1 || x0 >= c1 || x1 <= c0 {
                continue;
            }
            for px in x0.max(c0)..x1.min(c1) {
                eval_pixel(&mut st[px - c0], prim, px, py, n, inv_n, nn, inv_nn, field, ink, face);
            }
        }
        st
    };
    let n_threads = std::thread::available_parallelism()
        .map(|v| v.get())
        .unwrap_or(1)
        .clamp(1, 8)
        .min(n_tasks.max(1));
    let mut gathered: Vec<(usize, Vec<PixelState>)> = Vec::with_capacity(n_tasks);
    if n_threads <= 1 {
        for task in 0..n_tasks {
            gathered.push((task, run_task(task)));
        }
    } else {
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let mut workers = Vec::with_capacity(n_threads);
            for _ in 0..n_threads {
                let run_task = &run_task;
                let next = &next;
                workers.push(scope.spawn(move || {
                    let mut mine: Vec<(usize, Vec<PixelState>)> = Vec::new();
                    loop {
                        let task = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if task >= n_tasks {
                            break;
                        }
                        mine.push((task, run_task(task)));
                    }
                    mine
                }));
            }
            for worker in workers {
                let mine = worker.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
                gathered.extend(mine);
            }
        });
    }

    // Fixed-order assembly into the reference arrays.
    let mut rgb = vec![0u8; w * h * 3];
    let mut cov = vec![0.0f64; w * h];
    let mut weight = vec![-1i8; w * h];
    let mut base_r = vec![FIELD_RGB[0] as f32; w * h];
    let mut contrast_r = vec![(FIELD_RGB[0] as f64 - INK_RGB[0] as f64) as f32; w * h];
    let mut edge_band = vec![0u8; w * h];
    gathered.sort_by_key(|(task, _)| *task);
    for (task, st) in &gathered {
        let py = task / n_chunks;
        let c0 = (task % n_chunks) * TASK_W;
        for (j, p) in st.iter().enumerate() {
            let idx = py * w + c0 + j;
            for k in 0..3 {
                rgb[idx * 3 + k] = p.acc[k].round().clamp(0.0, 255.0) as u8;
            }
            cov[idx] = p.cov;
            weight[idx] = p.weight;
            base_r[idx] = p.base_r;
            contrast_r[idx] = p.contrast_r;
            edge_band[idx] = p.edge_band;
        }
    }
    Reference { rgb, cov, weight, base_r, contrast_r, edge_band }
}

// ------------------------------------------------------------ GPU side ----

const CARD_SHADER: &str = r#"
struct Globals {
    size: vec4<f32>,     // width, height, variant (0 analytic box-filter area, 2 1-bit defect, 3 linear ramp), unused
    field: vec4<f32>,
    ink: vec4<f32>,
    face: vec4<f32>,
};
@group(0) @binding(0) var<uniform> G: Globals;

struct Prim {
    bbox: vec4<f32>,     // min_x, min_y, max_x, max_y in device px
    a: vec4<f32>,        // seg: ax, ay, bx, by | arc: cx, cy, r, a0 | hatch: -
    b: vec4<f32>,        // seg: half_px | arc: sweep, half_px | hatch: half_px, nfam
    h0: vec4<f32>,       // hatch family 0: nx, ny, spacing, -
    h1: vec4<f32>,       // hatch family 1: nx, ny, spacing, -
    p0: vec4<f32>,       // polygon v0.xy, v1.xy
    p1: vec4<f32>,       // polygon v2.xy, v3.xy
    kmeta: vec4<u32>,    // kind (0 seg, 1 arc, 2 hatch), nverts, nfam, -
};
@group(0) @binding(1) var<storage, read> prims: array<Prim>;

const TAU: f32 = 6.283185307179586;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) idx: u32,
};

// One quad per primitive, covering the primitive's expanded bounding box.
@vertex fn vs_card(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    let pr = prims[ii];
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let c = corners[vi];
    let x = mix(pr.bbox.x, pr.bbox.z, c.x);
    let y = mix(pr.bbox.y, pr.bbox.w, c.y);
    var o: VOut;
    o.pos = vec4<f32>(x / G.size.x * 2.0 - 1.0, 1.0 - y / G.size.y * 2.0, 0.0, 1.0);
    o.idx = ii;
    return o;
}

fn seg_dist(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let t = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-8), 0.0, 1.0);
    return length(p - (a + ab * t));
}

// Distance to the true circular arc: radial distance inside the angular
// span [a0, a0 + sweep], distance to the nearest endpoint outside it.
fn arc_dist(p: vec2<f32>, c: vec2<f32>, r: f32, a0: f32, sweep: f32) -> f32 {
    let q = p - c;
    let ang = atan2(q.y, q.x);
    let rel = ang - a0;
    let t = rel - TAU * floor(rel / TAU);
    if (t <= sweep) {
        return abs(length(q) - r);
    }
    let e0 = c + vec2<f32>(cos(a0), sin(a0)) * r;
    let a1 = a0 + sweep;
    let e1 = c + vec2<f32>(cos(a1), sin(a1)) * r;
    return min(length(p - e0), length(p - e1));
}

// Distance from p to the nearest line of a hatch family: the repeating
// lattice is dot(p, n) = k * spacing (k integer).
fn hatch_line_dist(p: vec2<f32>, fam: vec4<f32>) -> f32 {
    let u = dot(p, fam.xy);
    let k = round(u / fam.z);
    return abs(u - k * fam.z);
}

// Box-filter coverage of the nearest line of a hatch family. This is the
// linear-ramp approximation, kept only for the rejected-formula probe
// (variant 3): measured against the supersampled reference it does not meet
// the 2/255 channel criterion at 45 deg, which is why the good path
// integrates the exact pixel area instead.
fn hatch_cov(p: vec2<f32>, fam: vec4<f32>, half_px: f32) -> f32 {
    return clamp(half_px + 0.5 - hatch_line_dist(p, fam), 0.0, 1.0);
}

fn cross2(a: vec2<f32>, b: vec2<f32>, p: vec2<f32>) -> f32 {
    return (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
}

// Convex polygon, consistent winding, 3 or 4 vertices: all cross products
// same sign. Hard-edged: evaluated at the pixel centre, 0 or 1.
fn inside_poly(p: vec2<f32>, v0: vec2<f32>, v1: vec2<f32>, v2: vec2<f32>, v3: vec2<f32>, n: u32) -> bool {
    var pos = 0;
    var neg = 0;
    let quad = n >= 4u;
    let c0 = cross2(v0, v1, p);
    let c1 = cross2(v1, v2, p);
    let c2 = select(cross2(v2, v0, p), cross2(v2, v3, p), quad);
    let c3 = select(0.0, cross2(v3, v0, p), quad);
    if (c0 > 0.0) { pos = pos + 1; } else if (c0 < 0.0) { neg = neg + 1; }
    if (c1 > 0.0) { pos = pos + 1; } else if (c1 < 0.0) { neg = neg + 1; }
    if (c2 > 0.0) { pos = pos + 1; } else if (c2 < 0.0) { neg = neg + 1; }
    if (c3 > 0.0) { pos = pos + 1; } else if (c3 < 0.0) { neg = neg + 1; }
    return !(pos > 0 && neg > 0);
}

// ---------------------------------------- exact pixel-area box filter ------
// The fragment shader evaluates the exact area of ink ∩ pixel square in f32:
// convex polygon clipping by half-planes and the closed-form circle-polygon
// intersection. No history, no temporal accumulation, no MSAA, no textures.
// The clipper works on a fixed set of nine scalars (eight vertices and a
// count); vertices are read and written through select chains, never through
// a dynamically indexed local array (FXC refuses local arrays as l-values).

struct P8 {
    v0: vec2<f32>,
    v1: vec2<f32>,
    v2: vec2<f32>,
    v3: vec2<f32>,
    v4: vec2<f32>,
    v5: vec2<f32>,
    v6: vec2<f32>,
    v7: vec2<f32>,
    n: u32,
};

fn p8_zero() -> P8 {
    let z = vec2<f32>(0.0, 0.0);
    return P8(z, z, z, z, z, z, z, z, 0u);
}

fn p8_get(p: P8, i: u32) -> vec2<f32> {
    var v = p.v0;
    v = select(v, p.v1, i == 1u);
    v = select(v, p.v2, i == 2u);
    v = select(v, p.v3, i == 3u);
    v = select(v, p.v4, i == 4u);
    v = select(v, p.v5, i == 5u);
    v = select(v, p.v6, i == 6u);
    v = select(v, p.v7, i == 7u);
    return v;
}

fn p8_put(q: P8, i: u32, v: vec2<f32>) -> P8 {
    var r = q;
    r.v0 = select(r.v0, v, i == 0u);
    r.v1 = select(r.v1, v, i == 1u);
    r.v2 = select(r.v2, v, i == 2u);
    r.v3 = select(r.v3, v, i == 3u);
    r.v4 = select(r.v4, v, i == 4u);
    r.v5 = select(r.v5, v, i == 5u);
    r.v6 = select(r.v6, v, i == 6u);
    r.v7 = select(r.v7, v, i == 7u);
    return r;
}

fn p8_push(q: P8, v: vec2<f32>) -> P8 {
    var r = q;
    if (r.n < 8u) {
        r = p8_put(r, r.n, v);
        r.n = r.n + 1u;
    }
    return r;
}

// Fan triangulation about the first vertex, in coordinates relative to it.
// (A shoelace over absolute device coordinates cancels ~500*400 products in
// f32 and loses 1e-2 of area; relative terms are <= 1.5 px.)
fn poly_area(p: P8) -> f32 {
    let n = p.n;
    if (n < 3u) {
        return 0.0;
    }
    var s = 0.0;
    let o = p.v0;
    for (var i = 1u; i + 1u < n; i = i + 1u) {
        let a = p8_get(p, i) - o;
        let b = p8_get(p, i + 1u) - o;
        s = s + (a.x * b.y - a.y * b.x);
    }
    return abs(s) * 0.5;
}

// Sutherland-Hodgman: keep the part of a convex polygon where dot(nrm, p) <= c.
// A convex polygon cut by one half-plane gains at most one vertex (<= 7 + 1).
fn clip_plane(p: P8, nrm: vec2<f32>, c: f32) -> P8 {
    var out = p8_zero();
    let n = p.n;
    for (var i = 0u; i < n; i = i + 1u) {
        let j = select(i + 1u, 0u, i + 1u >= n);
        let a = p8_get(p, i);
        let b = p8_get(p, j);
        let da = dot(nrm, a) - c;
        let db = dot(nrm, b) - c;
        if (da <= 0.0) {
            out = p8_push(out, a);
        }
        if ((da < 0.0) != (db < 0.0)) {
            let t = da / (da - db);
            out = p8_push(out, mix(a, b, t));
        }
    }
    return out;
}

// Signed area of the intersection of the disc (centre 0, radius r) with the
// triangle (0, a, b). Summed over a convex polygon's edges it gives the area
// of disc ∩ polygon (the standard circle-polygon intersection sum).
fn edge_piece(a: vec2<f32>, d: vec2<f32>, t0: f32, t1: f32, r: f32) -> f32 {
    if (t0 < t1 && t1 <= 1.0) {
        let p0 = a + d * t0;
        let p1 = a + d * t1;
        let pm = a + d * (0.5 * (t0 + t1));
        if (dot(pm, pm) <= r * r) {
            return 0.5 * (p0.x * p1.y - p0.y * p1.x);
        }
        return 0.5 * r * r * atan2(p0.x * p1.y - p0.y * p1.x, dot(p0, p1));
    }
    return 0.0;
}

fn edge_disc_area(a: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let d = b - a;
    let qa = dot(d, d);
    // breakpoints along the segment: 0, 1 and the two circle crossings
    // (values outside [0, 1] stay as sentinels > 1)
    var t0 = 0.0;
    var t1 = 1.0;
    var t2 = 2.0;
    var t3 = 3.0;
    if (qa > 1e-12) {
        let qb = 2.0 * dot(a, d);
        let qc = dot(a, a) - r * r;
        let disc = qb * qb - 4.0 * qa * qc;
        if (disc > 0.0) {
            let sq = sqrt(disc);
            let s1 = (-qb - sq) / (2.0 * qa);
            let s2 = (-qb + sq) / (2.0 * qa);
            if (s1 > 0.0 && s1 < 1.0) {
                t2 = s1;
            }
            if (s2 > 0.0 && s2 < 1.0) {
                t3 = s2;
            }
        }
    }
    var tmp = 0.0;
    if (t1 < t0) { tmp = t0; t0 = t1; t1 = tmp; }
    if (t3 < t2) { tmp = t2; t2 = t3; t3 = tmp; }
    if (t2 < t0) { tmp = t0; t0 = t2; t2 = tmp; }
    if (t3 < t1) { tmp = t1; t1 = t3; t3 = tmp; }
    if (t2 < t1) { tmp = t1; t1 = t2; t2 = tmp; }
    return edge_piece(a, d, t0, t1, r) + edge_piece(a, d, t1, t2, r) + edge_piece(a, d, t2, t3, r);
}

fn disc_poly_area(p: P8, centre: vec2<f32>, r: f32) -> f32 {
    var s = 0.0;
    let n = p.n;
    for (var i = 0u; i < n; i = i + 1u) {
        let j = select(i + 1u, 0u, i + 1u >= n);
        let a = p8_get(p, i) - centre;
        let b = p8_get(p, j) - centre;
        s = s + edge_disc_area(a, b, r);
    }
    return abs(s);
}

fn pixel_square(p: vec2<f32>) -> P8 {
    var q = p8_zero();
    q.v0 = p + vec2<f32>(-0.5, -0.5);
    q.v1 = p + vec2<f32>(0.5, -0.5);
    q.v2 = p + vec2<f32>(0.5, 0.5);
    q.v3 = p + vec2<f32>(-0.5, 0.5);
    q.n = 4u;
    return q;
}

// Area of the pixel ∩ {|dot(nrm, p) - centre_u| <= h}: one hatch line of a
// repeating lattice, exact.
fn strip_area(sq: P8, nrm: vec2<f32>, centre_u: f32, h: f32) -> f32 {
    var q = clip_plane(sq, nrm, centre_u + h);
    q = clip_plane(q, -nrm, -centre_u + h);
    return poly_area(q);
}

// Single pass, analytic coverage, no history: exact box-filter area of the
// ink region inside the pixel square.
//   segment: butt-sided rectangle plus two half-disc caps = {dist(p, ab) <= h}
//   arc:     annular sector (disc(r + h) - disc(r - h)) inside the angular
//            wedge plus two half-disc caps beyond the end planes
//   hatch:   union of the nearest line strips of the hatch families, inside
//            the hard-edged polygon (point-in-polygon at the pixel centre)
@fragment fn fs_card(i: VOut) -> @location(0) vec4<f32> {
    let pr = prims[i.idx];
    let p = i.pos.xy;
    let kind = pr.kmeta.x;
    let defect = G.size.z > 1.5 && G.size.z < 2.5;
    let ramp = G.size.z > 2.5;
    let sq = pixel_square(p);
    if (kind == 0u) {
        let a = pr.a.xy;
        let b = pr.a.zw;
        let h = pr.b.x;
        // Early out (exact): when the distance from the pixel centre to the
        // centre line is at least h + the square's half diagonal (0.70711)
        // the pixel lies wholly outside the stroke; at most h - half diagonal
        // it lies wholly inside.
        let dc = seg_dist(p, a, b);
        if (dc >= h + 0.7072) {
            discard;
        }
        var cov = 1.0;
        if (dc <= h - 0.7072) {
            cov = 1.0;
        } else if (ramp) {
            cov = clamp(h + 0.5 - dc, 0.0, 1.0);
        } else {
            let ab = b - a;
            let len = length(ab);
            var area = 0.0;
            if (len < 1e-6) {
                area = disc_poly_area(sq, a, h);
            } else {
                let u = ab / len;
                let nrm = vec2<f32>(-u.y, u.x);
                let ua = dot(u, a);
                let ub = dot(u, b);
                var q = clip_plane(sq, nrm, dot(nrm, a) + h);
                q = clip_plane(q, -nrm, -dot(nrm, a) + h);
                q = clip_plane(q, u, ub);
                q = clip_plane(q, -u, -ua);
                area = poly_area(q);
                let qa = clip_plane(sq, u, ua);
                area = area + disc_poly_area(qa, a, h);
                let qb = clip_plane(sq, -u, -ub);
                area = area + disc_poly_area(qb, b, h);
            }
            cov = clamp(area, 0.0, 1.0);
        }
        if (defect) {
            cov = select(0.0, 1.0, cov >= 0.5);
        }
        if (cov <= 0.0) {
            discard;
        }
        return vec4<f32>(G.ink.rgb, cov);
    }
    if (kind == 1u) {
        let c = pr.a.xy;
        let r = pr.a.z;
        let a0 = pr.a.w;
        let sweep = pr.b.x;
        let h = pr.b.y;
        // Early out (exact), same half-diagonal bound as the segment.
        let dc = arc_dist(p, c, r, a0, sweep);
        if (dc >= h + 0.7072) {
            discard;
        }
        var cov = 1.0;
        if (dc <= h - 0.7072) {
            cov = 1.0;
        } else if (ramp) {
            cov = clamp(h + 0.5 - dc, 0.0, 1.0);
        } else {
            let a1 = a0 + sweep;
            let u0 = vec2<f32>(cos(a0), sin(a0));
            let u1 = vec2<f32>(cos(a1), sin(a1));
            // angular wedge [a0, a1] for sweep in (0, pi):
            // cross(u0, p - c) >= 0 and cross(u1, p - c) <= 0, on the
            // half-plane of the bisector (excludes the opposite cone)
            let n0 = vec2<f32>(u0.y, -u0.x);
            let n1 = vec2<f32>(-u1.y, u1.x);
            let am = a0 + 0.5 * sweep;
            let um = vec2<f32>(cos(am), sin(am));
            var q = clip_plane(sq, n0, dot(n0, c));
            q = clip_plane(q, n1, dot(n1, c));
            q = clip_plane(q, -um, -dot(um, c));
            var area = disc_poly_area(q, c, r + h) - disc_poly_area(q, c, max(r - h, 0.0));
            let e0 = c + u0 * r;
            let q0 = clip_plane(sq, -n0, -dot(n0, c));
            area = area + disc_poly_area(q0, e0, h);
            let e1 = c + u1 * r;
            let q1 = clip_plane(sq, -n1, -dot(n1, c));
            area = area + disc_poly_area(q1, e1, h);
            cov = clamp(area, 0.0, 1.0);
        }
        if (defect) {
            cov = select(0.0, 1.0, cov >= 0.5);
        }
        if (cov <= 0.0) {
            discard;
        }
        return vec4<f32>(G.ink.rgb, cov);
    }
    // Hatch region: hard-edged face inside the polygon, analytic hatch ink.
    if (!inside_poly(p, pr.p0.xy, pr.p0.zw, pr.p1.xy, pr.p1.zw, pr.kmeta.y)) {
        discard;
    }
    let h = pr.b.x;
    // Early out (exact): no hatch family comes within h + half diagonal of the
    // pixel centre, so the pixel is pure face inside the polygon.
    var d_min = hatch_line_dist(p, pr.h0);
    if (pr.kmeta.z >= 1u) {
        d_min = min(d_min, hatch_line_dist(p, pr.h1));
    }
    if (d_min >= h + 0.7072) {
        return vec4<f32>(G.face.rgb, 1.0);
    }
    var cov = 0.0;
    if (ramp) {
        cov = hatch_cov(p, pr.h0, h);
        if (pr.kmeta.z >= 1u) {
            let c1 = hatch_cov(p, pr.h1, h);
            cov = 1.0 - (1.0 - cov) * (1.0 - c1);
        }
    } else {
        let n_a = pr.h0.xy;
        let ka = round(dot(n_a, p) / pr.h0.z);
        let u_a = ka * pr.h0.z;
        let area_a = strip_area(sq, n_a, u_a, h);
        var area = area_a;
        if (pr.kmeta.z >= 1u) {
            let n_b = pr.h1.xy;
            let kb = round(dot(n_b, p) / pr.h1.z);
            let u_b = kb * pr.h1.z;
            let area_b = strip_area(sq, n_b, u_b, h);
            var q = clip_plane(sq, n_a, u_a + h);
            q = clip_plane(q, -n_a, -u_a + h);
            q = clip_plane(q, n_b, u_b + h);
            q = clip_plane(q, -n_b, -u_b + h);
            area = area_a + area_b - poly_area(q);
        }
        cov = clamp(area, 0.0, 1.0);
    }
    if (defect) {
        cov = select(0.0, 1.0, cov >= 0.5);
    }
    return vec4<f32>(mix(G.face.rgb, G.ink.rgb, cov), 1.0);
}
"#;

const MSAA_SHADER: &str = r#"
struct MsaaGlobals {
    size: vec4<f32>,
};
@group(0) @binding(0) var<uniform> M: MsaaGlobals;

struct MV {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) col: vec4<f32>,
};

// Flat triangle mesh in device px, multisampled by the hardware (sample_count
// 4). No analytic coverage anywhere: a sample is covered or it is not.
@vertex fn vs_msaa(@location(0) x: f32, @location(1) y: f32, @location(2) col: vec4<f32>) -> MV {
    var o: MV;
    o.pos = vec4<f32>(x / M.size.x * 2.0 - 1.0, 1.0 - y / M.size.y * 2.0, 0.0, 1.0);
    o.col = col;
    return o;
}

@fragment fn fs_msaa(i: MV) -> @location(0) vec4<f32> {
    return vec4<f32>(i.col.rgb, 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuPrim {
    bbox: [f32; 4],
    a: [f32; 4],
    b: [f32; 4],
    h0: [f32; 4],
    h1: [f32; 4],
    p0: [f32; 4],
    p1: [f32; 4],
    meta: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuGlobals {
    size: [f32; 4],
    field: [f32; 4],
    ink: [f32; 4],
    face: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MsaaGlobals {
    size: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MsaaVertex {
    x: f32,
    y: f32,
    col: [f32; 4],
}

fn to_gpu_prim(p: &Prim) -> GpuPrim {
    let mut g = GpuPrim {
        bbox: [
            (p.bbox[0] - BOX_MARGIN_PX) as f32,
            (p.bbox[1] - BOX_MARGIN_PX) as f32,
            (p.bbox[2] + BOX_MARGIN_PX) as f32,
            (p.bbox[3] + BOX_MARGIN_PX) as f32,
        ],
        a: [0.0; 4],
        b: [0.0; 4],
        h0: [0.0; 4],
        h1: [0.0; 4],
        p0: [0.0; 4],
        p1: [0.0; 4],
        meta: [0; 4],
    };
    match &p.shape {
        Shape::Segment { a, b } => {
            g.a = [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32];
            g.b = [p.half_px as f32, 0.0, 0.0, 0.0];
            g.meta = [0, 0, 0, 0];
        }
        Shape::Arc { c, r, a0, sweep } => {
            g.a = [c[0] as f32, c[1] as f32, *r as f32, *a0 as f32];
            g.b = [*sweep as f32, p.half_px as f32, 0.0, 0.0];
            g.meta = [1, 0, 0, 0];
        }
        Shape::Hatch { poly, families } => {
            g.b = [p.half_px as f32, families.len() as f32, 0.0, 0.0];
            if !families.is_empty() {
                g.h0 = [families[0].nx as f32, families[0].ny as f32, families[0].spacing as f32, 0.0];
            }
            if families.len() > 1 {
                g.h1 = [families[1].nx as f32, families[1].ny as f32, families[1].spacing as f32, 0.0];
            }
            let nv = poly.len().min(4);
            if nv >= 2 {
                g.p0 = [poly[0][0] as f32, poly[0][1] as f32, poly[1][0] as f32, poly[1][1] as f32];
            }
            if nv >= 4 {
                g.p1 = [poly[2][0] as f32, poly[2][1] as f32, poly[3][0] as f32, poly[3][1] as f32];
            }
            g.meta = [2, nv as u32, families.len() as u32, 0];
        }
    }
    g
}

// --- MSAA control mesh: the same geometry as triangles ---------------------

fn col4(c: [u8; 3]) -> [f32; 4] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0]
}

fn push_v(out: &mut Vec<MsaaVertex>, p: [f64; 2], col: [f32; 4]) {
    out.push(MsaaVertex { x: p[0] as f32, y: p[1] as f32, col });
}

fn push_tri(out: &mut Vec<MsaaVertex>, a: [f64; 2], b: [f64; 2], c: [f64; 2], col: [f32; 4]) {
    push_v(out, a, col);
    push_v(out, b, col);
    push_v(out, c, col);
}

fn push_quad(out: &mut Vec<MsaaVertex>, a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2], col: [f32; 4]) {
    push_tri(out, a, b, c, col);
    push_tri(out, a, c, d, col);
}

fn push_capsule(out: &mut Vec<MsaaVertex>, a: [f64; 2], b: [f64; 2], half: f64, col: [f32; 4]) {
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    let dir = if len > 0.0 { [(b[0] - a[0]) / len, (b[1] - a[1]) / len] } else { [1.0, 0.0] };
    let nrm = [-dir[1], dir[0]];
    let p0 = [a[0] + nrm[0] * half, a[1] + nrm[1] * half];
    let p1 = [b[0] + nrm[0] * half, b[1] + nrm[1] * half];
    let p2 = [b[0] - nrm[0] * half, b[1] - nrm[1] * half];
    let p3 = [a[0] - nrm[0] * half, a[1] - nrm[1] * half];
    push_quad(out, p0, p1, p2, p3, col);
    let ang = dir[1].atan2(dir[0]);
    let steps = 8;
    let pi = std::f64::consts::PI;
    for i in 0..steps {
        let t0 = ang + std::f64::consts::FRAC_PI_2 + pi * i as f64 / steps as f64;
        let t1 = ang + std::f64::consts::FRAC_PI_2 + pi * (i + 1) as f64 / steps as f64;
        push_tri(out, a, [a[0] + half * t0.cos(), a[1] + half * t0.sin()], [a[0] + half * t1.cos(), a[1] + half * t1.sin()], col);
    }
    for i in 0..steps {
        let t0 = ang - std::f64::consts::FRAC_PI_2 + pi * i as f64 / steps as f64;
        let t1 = ang - std::f64::consts::FRAC_PI_2 + pi * (i + 1) as f64 / steps as f64;
        push_tri(out, b, [b[0] + half * t0.cos(), b[1] + half * t0.sin()], [b[0] + half * t1.cos(), b[1] + half * t1.sin()], col);
    }
}

fn push_arc_band(out: &mut Vec<MsaaVertex>, c: [f64; 2], r: f64, a0: f64, sweep: f64, half: f64, col: [f32; 4]) {
    let pi = std::f64::consts::PI;
    let nseg = ((sweep.abs() / (pi / 90.0)).ceil() as usize).max(2);
    let ro = r + half;
    let ri = (r - half).max(0.0);
    for i in 0..nseg {
        let t0 = a0 + sweep * i as f64 / nseg as f64;
        let t1 = a0 + sweep * (i + 1) as f64 / nseg as f64;
        let o0 = [c[0] + ro * t0.cos(), c[1] + ro * t0.sin()];
        let o1 = [c[0] + ro * t1.cos(), c[1] + ro * t1.sin()];
        let i0 = [c[0] + ri * t0.cos(), c[1] + ri * t0.sin()];
        let i1 = [c[0] + ri * t1.cos(), c[1] + ri * t1.sin()];
        push_quad(out, i0, o0, o1, i1, col);
    }
    let steps = 8;
    let p0 = [c[0] + r * a0.cos(), c[1] + r * a0.sin()];
    for i in 0..steps {
        let t0 = a0 - pi + pi * i as f64 / steps as f64;
        let t1 = a0 - pi + pi * (i + 1) as f64 / steps as f64;
        push_tri(out, p0, [p0[0] + half * t0.cos(), p0[1] + half * t0.sin()], [p0[0] + half * t1.cos(), p0[1] + half * t1.sin()], col);
    }
    let a1 = a0 + sweep;
    let p1 = [c[0] + r * a1.cos(), c[1] + r * a1.sin()];
    for i in 0..steps {
        let t0 = a1 + pi * i as f64 / steps as f64;
        let t1 = a1 + pi * (i + 1) as f64 / steps as f64;
        push_tri(out, p1, [p1[0] + half * t0.cos(), p1[1] + half * t0.sin()], [p1[0] + half * t1.cos(), p1[1] + half * t1.sin()], col);
    }
}

fn push_convex_poly(out: &mut Vec<MsaaVertex>, poly: &[[f64; 2]], col: [f32; 4]) {
    for i in 1..poly.len().saturating_sub(1) {
        push_tri(out, poly[0], poly[i], poly[i + 1], col);
    }
}

fn push_hatch_lines(out: &mut Vec<MsaaVertex>, poly: &[[f64; 2]], families: &[Family], half: f64, col: [f32; 4]) {
    let np = poly.len();
    for fam in families {
        let n = [fam.nx, fam.ny];
        let d = [-fam.ny, fam.nx];
        let mut umin = f64::MAX;
        let mut umax = f64::MIN;
        for v in poly {
            let u = v[0] * n[0] + v[1] * n[1];
            umin = umin.min(u);
            umax = umax.max(u);
        }
        let k0 = (umin / fam.spacing).ceil() as i64;
        let k1 = (umax / fam.spacing).floor() as i64;
        for k in k0..=k1 {
            let u0 = k as f64 * fam.spacing;
            let mut tmin = f64::MAX;
            let mut tmax = f64::MIN;
            let mut hits = 0;
            for i in 0..np {
                let a = poly[i];
                let b = poly[(i + 1) % np];
                let sa = a[0] * n[0] + a[1] * n[1] - u0;
                let sb = b[0] * n[0] + b[1] * n[1] - u0;
                if (sa > 0.0) != (sb > 0.0) {
                    let tt = sa / (sa - sb);
                    let px = a[0] + (b[0] - a[0]) * tt;
                    let py = a[1] + (b[1] - a[1]) * tt;
                    let along = px * d[0] + py * d[1];
                    tmin = tmin.min(along);
                    tmax = tmax.max(along);
                    hits += 1;
                }
            }
            if hits >= 2 {
                let pa = [n[0] * u0 + d[0] * tmin, n[1] * u0 + d[1] * tmin];
                let pb = [n[0] * u0 + d[0] * tmax, n[1] * u0 + d[1] * tmax];
                let q0 = [pa[0] - n[0] * half, pa[1] - n[1] * half];
                let q1 = [pb[0] - n[0] * half, pb[1] - n[1] * half];
                let q2 = [pb[0] + n[0] * half, pb[1] + n[1] * half];
                let q3 = [pa[0] + n[0] * half, pa[1] + n[1] * half];
                push_quad(out, q0, q1, q2, q3, col);
            }
        }
    }
}

fn build_msaa_mesh(card: &[Prim]) -> Vec<MsaaVertex> {
    let mut out: Vec<MsaaVertex> = Vec::new();
    let ink = col4(INK_RGB);
    let face = col4(FACE_RGB);
    for p in card {
        if let Shape::Hatch { poly, families } = &p.shape {
            push_convex_poly(&mut out, poly, face);
            push_hatch_lines(&mut out, poly, families, p.half_px, ink);
        }
    }
    for p in card {
        match &p.shape {
            Shape::Segment { a, b } => push_capsule(&mut out, *a, *b, p.half_px, ink),
            Shape::Arc { c, r, a0, sweep } => push_arc_band(&mut out, *c, *r, *a0, *sweep, p.half_px, ink),
            Shape::Hatch { .. } => {}
        }
    }
    out
}

struct Rendered {
    info: wgpu::AdapterInfo,
    good: Vec<u8>,
    msaa_only: Option<Vec<u8>>,
    defect: Option<Vec<u8>>,
    msaa_vertices: u32,
    msaa_triangles: u32,
    /// Draw calls of the good path alone (always 1: one instanced draw of the
    /// whole card, no depth pass, no second pass).
    good_draw_calls: u32,
    /// Draw calls of every render made by this bench call: the good path plus
    /// the rendered controls (one each).
    draw_calls: u32,
}

fn read_texture(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture, w: u32, h: u32) -> Result<Vec<u8>, String> {
    let bpr = ((w * 4 + 255) / 256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("linework-readback"),
        size: (bpr as u64) * (h as u64),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("linework-read") });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit(std::iter::once(enc.finish()));
    let slice = buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
    rx.recv().map_err(|_| "linework readback channel closed".to_string())?.map_err(|e| format!("linework map failed: {e}"))?;
    let mut out = vec![0u8; (w * h * 4) as usize];
    {
        let data = slice.get_mapped_range().map_err(|e| format!("linework range: {e}"))?;
        for row in 0..h as usize {
            let src = row * bpr as usize;
            let dst = row * (w * 4) as usize;
            out[dst..dst + (w * 4) as usize].copy_from_slice(&data[src..src + (w * 4) as usize]);
        }
    }
    buf.unmap();
    Ok(out)
}

/// Compiled per-device linework GPU state. Creating the two D3D12 render
/// pipelines costs ~15 s and the first draw's WARP shader JIT another ~10 s
/// on the basic render driver: one-time costs per device and pipeline. The
/// state is therefore cached per process, keyed by the requested adapter
/// string ("cpu", "gpu", ...), so a second bench call in the same process
/// reuses the compiled pipelines. Every buffer, bind group and texture is
/// still created per call, and the rendered pixels are unchanged.
struct LineworkGpu {
    info: wgpu::AdapterInfo,
    device: wgpu::Device,
    queue: wgpu::Queue,
    card_layout: wgpu::BindGroupLayout,
    msaa_layout: wgpu::BindGroupLayout,
    card_pipeline: wgpu::RenderPipeline,
    msaa_pipeline: wgpu::RenderPipeline,
}

static LINEWORK_GPU: OnceLock<Mutex<std::collections::HashMap<String, Arc<LineworkGpu>>>> = OnceLock::new();

fn linework_gpu(adapter_want: &str) -> Result<Arc<LineworkGpu>, String> {
    let cache = LINEWORK_GPU.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let mut guard = cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(gpu) = guard.get(adapter_want) {
        return Ok(Arc::clone(gpu));
    }
    let gpu = Arc::new(build_linework_gpu(adapter_want)?);
    guard.insert(adapter_want.to_string(), Arc::clone(&gpu));
    Ok(gpu)
}

/// Select the adapter named by `adapter_want`, request its device and create
/// the two compiled linework pipelines (the good card and the 4x MSAA control).
fn build_linework_gpu(adapter_want: &str) -> Result<LineworkGpu, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
    let pref = |dt: wgpu::DeviceType| -> u32 {
        match dt {
            wgpu::DeviceType::DiscreteGpu => 0,
            wgpu::DeviceType::IntegratedGpu => 1,
            wgpu::DeviceType::VirtualGpu => 2,
            wgpu::DeviceType::Cpu => 3,
            _ => 4,
        }
    };
    let mut candidates: Vec<&wgpu::Adapter> = Vec::new();
    for a in &adapters {
        let dt = a.get_info().device_type;
        let ok = match adapter_want {
            "cpu" => dt == wgpu::DeviceType::Cpu,
            "gpu" => dt == wgpu::DeviceType::DiscreteGpu || dt == wgpu::DeviceType::IntegratedGpu,
            _ => true,
        };
        if ok {
            candidates.push(a);
        }
    }
    candidates.sort_by_key(|a| pref(a.get_info().device_type));
    let Some(adapter) = candidates.first().copied() else {
        return Err(format!("linework: adapter {adapter_want} unavailable"));
    };
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("scarpa-viewer-linework"), ..Default::default() }))
        .map_err(|e| format!("linework: device request failed: {e}"))?;

    let mk_module = |label: &str, src: &str| -> Result<wgpu::ShaderModule, String> {
        let guard = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let m = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(src.into()) });
        match pollster::block_on(guard.pop()) {
            Some(e) => {
                let info = pollster::block_on(m.get_compilation_info());
                let msgs: Vec<String> = info
                    .messages
                    .iter()
                    .map(|msg| match &msg.location {
                        Some(loc) => format!("{}:{}: {}", loc.line_number, loc.line_position, msg.message),
                        None => msg.message.clone(),
                    })
                    .collect();
                Err(format!("linework shader {label}: {e} [{}]", msgs.join(" | ")))
            }
            None => Ok(m),
        }
    };
    let card_shader = mk_module("linework-card", CARD_SHADER)?;
    let msaa_shader = mk_module("linework-msaa", MSAA_SHADER)?;

    let card_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("linework-card-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
        ],
    });
    let msaa_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("linework-msaa-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let card_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("linework-card-pl"), bind_group_layouts: &[Some(&card_layout)], immediate_size: 0 });
    let msaa_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("linework-msaa-pl"), bind_group_layouts: &[Some(&msaa_layout)], immediate_size: 0 });

    let blend = Some(wgpu::BlendState {
        color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
    });
    let primitive = wgpu::PrimitiveState {
        topology: wgpu::PrimitiveTopology::TriangleList,
        strip_index_format: None,
        front_face: wgpu::FrontFace::Ccw,
        cull_mode: None,
        unclipped_depth: false,
        polygon_mode: wgpu::PolygonMode::Fill,
        conservative: false,
    };
    let card_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("linework-card"),
        layout: Some(&card_pl),
        vertex: wgpu::VertexState { module: &card_shader, entry_point: Some("vs_card"), compilation_options: wgpu::PipelineCompilationOptions::default(), buffers: &[] },
        primitive: primitive.clone(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState { count: 1, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: &card_shader,
            entry_point: Some("fs_card"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    });

    let msaa_attrs = [
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 0, shader_location: 0 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 4, shader_location: 1 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 8, shader_location: 2 },
    ];
    let msaa_vb = [Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<MsaaVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &msaa_attrs })];
    let msaa_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("linework-msaa"),
        layout: Some(&msaa_pl),
        vertex: wgpu::VertexState { module: &msaa_shader, entry_point: Some("vs_msaa"), compilation_options: wgpu::PipelineCompilationOptions::default(), buffers: &msaa_vb },
        primitive,
        depth_stencil: None,
        multisample: wgpu::MultisampleState { count: 4, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: &msaa_shader,
            entry_point: Some("fs_msaa"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    });

    Ok(LineworkGpu { info, device, queue, card_layout, msaa_layout, card_pipeline, msaa_pipeline })
}

fn render_card(card: &[Prim], gprim: &[GpuPrim], adapter_want: &str, with_controls: bool) -> Result<Rendered, String> {
    let gpu = linework_gpu(adapter_want)?;
    let device = &gpu.device;
    let queue = &gpu.queue;
    let card_layout = &gpu.card_layout;
    let msaa_layout = &gpu.msaa_layout;
    let card_pipeline = &gpu.card_pipeline;
    let msaa_pipeline = &gpu.msaa_pipeline;
    let w = CARD_W;
    let h = CARD_H;
    let prim_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("linework-prims"),
        size: (gprim.len().max(1) * std::mem::size_of::<GpuPrim>()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&prim_buf, 0, bytemuck::cast_slice(gprim));

    let mk_globals = |label: &str, variant: f32| -> wgpu::Buffer {
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: std::mem::size_of::<GpuGlobals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let g = GpuGlobals {
            size: [w as f32, h as f32, variant, 0.0],
            field: [FIELD_RGB[0] as f32 / 255.0, FIELD_RGB[1] as f32 / 255.0, FIELD_RGB[2] as f32 / 255.0, 1.0],
            ink: [INK_RGB[0] as f32 / 255.0, INK_RGB[1] as f32 / 255.0, INK_RGB[2] as f32 / 255.0, 1.0],
            face: [FACE_RGB[0] as f32 / 255.0, FACE_RGB[1] as f32 / 255.0, FACE_RGB[2] as f32 / 255.0, 1.0],
        };
        queue.write_buffer(&buf, 0, bytemuck::bytes_of(&g));
        buf
    };
    let globals_good = mk_globals("linework-globals-good", 0.0);
    let globals_defect = mk_globals("linework-globals-defect", 2.0);
    let mk_card_bg = |label: &str, globals: &wgpu::Buffer| -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: card_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: prim_buf.as_entire_binding() },
            ],
        })
    };
    let bg_good = mk_card_bg("linework-card-bg-good", &globals_good);
    let bg_defect = mk_card_bg("linework-card-bg-defect", &globals_defect);

    let mk_tex = |label: &str, samples: u32, usage: wgpu::TextureUsages| -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let rt_usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    let good_tex = mk_tex("linework-good", 1, rt_usage);
    let good_view = good_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let field_clear = wgpu::Color { r: FIELD_RGB[0] as f64 / 255.0, g: FIELD_RGB[1] as f64 / 255.0, b: FIELD_RGB[2] as f64 / 255.0, a: 1.0 };

    let mut draw_calls = 0u32;
    let mut good_draw_calls = 0u32;
    // --- the good card: analytic coverage, sample_count 1 ------------------
    {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("linework-good") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("linework-good-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &good_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(field_clear), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(card_pipeline);
            pass.set_bind_group(0, &bg_good, &[]);
            pass.draw(0..6, 0..gprim.len() as u32);
            draw_calls += 1;
            good_draw_calls += 1;
        }
        queue.submit(std::iter::once(enc.finish()));
        let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
    }
    let good = read_texture(device, queue, &good_tex, w, h)?;

    let mut defect: Option<Vec<u8>> = None;
    let mut msaa_only: Option<Vec<u8>> = None;
    let mut msaa_vertices = 0u32;
    let mut msaa_triangles = 0u32;

    if with_controls {
        // --- control: analytic coverage quantised to 1 bit -----------------
        let defect_tex = mk_tex("linework-defect", 1, rt_usage);
        let defect_view = defect_tex.create_view(&wgpu::TextureViewDescriptor::default());
        {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("linework-defect") });
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("linework-defect-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &defect_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(field_clear), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(card_pipeline);
                pass.set_bind_group(0, &bg_defect, &[]);
                pass.draw(0..6, 0..gprim.len() as u32);
                draw_calls += 1;
            }
            queue.submit(std::iter::once(enc.finish()));
            let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        }
        defect = Some(read_texture(device, queue, &defect_tex, w, h)?);

        // --- control: 4x hardware MSAA, flat colour, no analytic coverage --
        let mesh = build_msaa_mesh(card);
        msaa_vertices = mesh.len() as u32;
        msaa_triangles = msaa_vertices / 3;
        let vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("linework-msaa-mesh"),
            size: (mesh.len().max(1) * std::mem::size_of::<MsaaVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&vbuf, 0, bytemuck::cast_slice(&mesh));
        let mglob = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("linework-msaa-globals"),
            size: std::mem::size_of::<MsaaGlobals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mg = MsaaGlobals { size: [w as f32, h as f32, 0.0, 0.0] };
        queue.write_buffer(&mglob, 0, bytemuck::bytes_of(&mg));
        let msaa_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("linework-msaa-bg"),
            layout: msaa_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: mglob.as_entire_binding() }],
        });
        let msaa_tex = mk_tex("linework-msaa4", 4, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let msaa_view = msaa_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let resolve_tex = mk_tex("linework-msaa-resolve", 1, rt_usage);
        let resolve_view = resolve_tex.create_view(&wgpu::TextureViewDescriptor::default());
        {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("linework-msaa") });
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("linework-msaa-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &msaa_view,
                        depth_slice: None,
                        resolve_target: Some(&resolve_view),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(field_clear), store: wgpu::StoreOp::Discard },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(msaa_pipeline);
                pass.set_bind_group(0, &msaa_bg, &[]);
                pass.set_vertex_buffer(0, vbuf.slice(..));
                pass.draw(0..msaa_vertices, 0..1);
                draw_calls += 1;
            }
            queue.submit(std::iter::once(enc.finish()));
            let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        }
        msaa_only = Some(read_texture(device, queue, &resolve_tex, w, h)?);
    }

    Ok(Rendered { info: gpu.info.clone(), good, msaa_only, defect, msaa_vertices, msaa_triangles, good_draw_calls, draw_calls })
}

// ----------------------------------------------------------- metrics ------

#[derive(Clone, Debug, Default)]
struct WeightMetrics {
    weight_mm: f64,
    width_px: f64,
    compared_px: u64,
    excluded_edge_px: u64,
    cov_err_all_px: f64,
    cov_err_all_at: [u32; 2],
    cov_err_non_edge_px: f64,
    cov_err_non_edge_at: [u32; 2],
    channel_err_all: u32,
    channel_err_all_at: [u32; 2],
    channel_err_non_edge: u32,
    channel_err_non_edge_at: [u32; 2],
}

fn measure(image: &[u8], reference: &Reference) -> Vec<WeightMetrics> {
    let w = CARD_W as usize;
    let h = CARD_H as usize;
    let mut rows: Vec<WeightMetrics> = (0..WEIGHTS_MM.len())
        .map(|i| WeightMetrics { weight_mm: WEIGHTS_MM[i], width_px: weight_px(WEIGHTS_MM[i]), ..Default::default() })
        .collect();
    for py in 0..h {
        for px in 0..w {
            let idx = py * w + px;
            let wi = reference.weight[idx];
            if wi < 0 {
                continue;
            }
            let r = &mut rows[wi as usize];
            r.compared_px += 1;
            let edge = reference.edge_band[idx] != 0;
            if edge {
                r.excluded_edge_px += 1;
            }
            let mut ce: u32 = 0;
            for k in 0..3 {
                let d = (image[idx * 4 + k] as i32 - reference.rgb[idx * 3 + k] as i32).unsigned_abs();
                if d > ce {
                    ce = d;
                }
            }
            if ce > r.channel_err_all {
                r.channel_err_all = ce;
                r.channel_err_all_at = [px as u32, py as u32];
            }
            if !edge && ce > r.channel_err_non_edge {
                r.channel_err_non_edge = ce;
                r.channel_err_non_edge_at = [px as u32, py as u32];
            }
            let g = image[idx * 4] as f64;
            let cov_gpu = (reference.base_r[idx] as f64 - g) / reference.contrast_r[idx] as f64;
            let err = (cov_gpu - reference.cov[idx]).abs() * r.width_px;
            if err > r.cov_err_all_px {
                r.cov_err_all_px = err;
                r.cov_err_all_at = [px as u32, py as u32];
            }
            if !edge && err > r.cov_err_non_edge_px {
                r.cov_err_non_edge_px = err;
                r.cov_err_non_edge_at = [px as u32, py as u32];
            }
        }
    }
    rows
}

fn predicate_pass(rows: &[WeightMetrics]) -> bool {
    rows.len() == WEIGHTS_MM.len()
        && rows.iter().all(|r| r.cov_err_all_px <= COVERAGE_LIMIT_PX && r.channel_err_non_edge <= CHANNEL_LIMIT)
}

fn rows_json(rows: &[WeightMetrics]) -> Value {
    let mut arr: Vec<Value> = Vec::new();
    for r in rows {
        arr.push(json!({
            "paper_mm": r.weight_mm,
            "px": r6(r.width_px),
            "model_mm_at_1_100": r6(weight_model_mm(r.weight_mm)),
            "compared_px": r.compared_px,
            "excluded_polygon_edge_px": r.excluded_edge_px,
            "coverage_err_all_px": r6(r.cov_err_all_px),
            "coverage_err_all_at": r.cov_err_all_at,
            "coverage_err_polygon_edge_excluded_px": r6(r.cov_err_non_edge_px),
            "coverage_err_polygon_edge_excluded_at": r.cov_err_non_edge_at,
            "channel_err_all": r.channel_err_all,
            "channel_err_all_at": r.channel_err_all_at,
            "channel_err_polygon_edge_excluded": r.channel_err_non_edge,
            "channel_err_polygon_edge_excluded_at": r.channel_err_non_edge_at,
        }));
    }
    Value::Array(arr)
}

fn overall_json(rows: &[WeightMetrics], pass: bool) -> Value {
    let cov_all = rows.iter().map(|r| r.cov_err_all_px).fold(0.0f64, f64::max);
    let cov_ne = rows.iter().map(|r| r.cov_err_non_edge_px).fold(0.0f64, f64::max);
    let ch_all = rows.iter().map(|r| r.channel_err_all).max().unwrap_or(0);
    let ch_ne = rows.iter().map(|r| r.channel_err_non_edge).max().unwrap_or(0);
    let compared: u64 = rows.iter().map(|r| r.compared_px).sum();
    let excluded: u64 = rows.iter().map(|r| r.excluded_edge_px).sum();
    json!({
        "coverage_err_all_px": r6(cov_all),
        "coverage_err_polygon_edge_excluded_px": r6(cov_ne),
        "channel_err_all": ch_all,
        "channel_err_polygon_edge_excluded": ch_ne,
        "compared_px": compared,
        "excluded_polygon_edge_px": excluded,
        "predicate_pass": pass,
    })
}

// --------------------------------------------------------------- entry ----

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(data);
    let out = h.finalize();
    let mut s = String::with_capacity(64);
    for b in out {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn write_png_if(path: Option<&str>, w: u32, h: u32, rgba: &[u8]) -> Result<Option<Value>, String> {
    let Some(p) = path else {
        return Ok(None);
    };
    crate::write_png(p, w, h, rgba)?;
    let bytes = std::fs::read(p).map_err(|e| format!("{p}: {e}"))?;
    Ok(Some(json!({ "path": p, "bytes": bytes.len(), "sha256": sha256_hex(&bytes) })))
}

/// `scarpa_viewer_bench` mode "linework" (RQ-172).
pub fn run_linework_bench(spec: &Value) -> Result<Value, String> {
    let start = Instant::now();
    let adapter_want = spec.get("adapter").and_then(|v| v.as_str()).unwrap_or("cpu");
    let with_controls = spec.get("controls").and_then(|v| v.as_bool()).unwrap_or(true);
    let n = spec.get("supersample").and_then(|v| v.as_u64()).map(|v| v.max(1) as u32).unwrap_or(SUPERSAMPLE_N);

    let card = build_card();
    let gprim: Vec<GpuPrim> = card.iter().map(to_gpu_prim).collect();
    let disjoint = boxes_disjoint(&card);

    let t_ref = Instant::now();
    let reference = compute_reference(&card, n);
    let reference_ms = t_ref.elapsed().as_secs_f64() * 1000.0;

    let t_gpu = Instant::now();
    let rendered = render_card(&card, &gprim, adapter_want, with_controls)?;
    let gpu_ms = t_gpu.elapsed().as_secs_f64() * 1000.0;

    let rows = measure(&rendered.good, &reference);
    let good_pass = predicate_pass(&rows);
    let good_overall = overall_json(&rows, good_pass);

    // PNGs (optional, requested by the harness for evidence and the golden).
    let get_path = |k: &str| spec.get(k).and_then(|v| v.as_str()).map(|s| s.to_string());
    let png_good = write_png_if(get_path("png").as_deref(), CARD_W, CARD_H, &rendered.good)?;
    let png_ref = {
        let rgba: Vec<u8> = (0..(CARD_W * CARD_H) as usize)
            .flat_map(|i| [reference.rgb[i * 3], reference.rgb[i * 3 + 1], reference.rgb[i * 3 + 2], 255u8])
            .collect();
        write_png_if(get_path("png_reference").as_deref(), CARD_W, CARD_H, &rgba)?
    };

    let mut controls = serde_json::Map::new();
    if with_controls {
        if let Some(defect) = &rendered.defect {
            let d_rows = measure(defect, &reference);
            let d_pass = predicate_pass(&d_rows);
            let _ = write_png_if(get_path("png_defect").as_deref(), CARD_W, CARD_H, defect)?;
            controls.insert(
                "defect".to_string(),
                json!({
                    "description": "analytic coverage quantised to 1 bit (cov >= 0.5 -> 1, else 0), sample_count 1",
                    "sample_count": 1,
                    "flagged": !d_pass,
                    "predicate_pass": d_pass,
                    "overall": overall_json(&d_rows, d_pass),
                    "per_weight": rows_json(&d_rows),
                }),
            );
        }
        if let Some(msaa) = &rendered.msaa_only {
            let m_rows = measure(msaa, &reference);
            let m_pass = predicate_pass(&m_rows);
            let _ = write_png_if(get_path("png_msaa_only").as_deref(), CARD_W, CARD_H, msaa)?;
            controls.insert(
                "msaa_only".to_string(),
                json!({
                    "description": "the same card geometry tessellated into triangles, 4x hardware MSAA, flat alpha 1 inside the geometry (no analytic coverage in the fragment shader), resolved to a 1-sample target",
                    "sample_count": 4,
                    "msaa_vertices": rendered.msaa_vertices,
                    "msaa_triangles": rendered.msaa_triangles,
                    "flagged": !m_pass,
                    "predicate_pass": m_pass,
                    "overall": overall_json(&m_rows, m_pass),
                    "per_weight": rows_json(&m_rows),
                }),
            );
        }
    }

    // Primitive list (the card's geometry, declared).
    let prims_json: Vec<Value> = card
        .iter()
        .map(|p| {
            let kind = match p.shape {
                Shape::Segment { .. } => "segment",
                Shape::Arc { .. } => "arc",
                Shape::Hatch { .. } => "hatch",
            };
            json!({
                "label": p.label,
                "kind": kind,
                "paper_mm": WEIGHTS_MM[p.weight],
                "bbox_px": [r6(p.bbox[0]), r6(p.bbox[1]), r6(p.bbox[2]), r6(p.bbox[3])],
            })
        })
        .collect();
    let n_seg = card.iter().filter(|p| matches!(p.shape, Shape::Segment { .. })).count();
    let n_arc = card.iter().filter(|p| matches!(p.shape, Shape::Arc { .. })).count();
    let n_hatch = card.iter().filter(|p| matches!(p.shape, Shape::Hatch { .. })).count();

    let weights_json: Vec<Value> = WEIGHTS_MM
        .iter()
        .map(|&w| json!({ "paper_mm": w, "px": r6(weight_px(w)), "model_mm_at_1_100": r6(weight_model_mm(w)) }))
        .collect();

    Ok(json!({
        "schema": "scarpa.view.bench/1",
        "mode": "linework",
        "requirement": "RQ-172 linework-card-v1",
        "adapter": {
            "name": rendered.info.name,
            "backend": crate::render::backend_name(rendered.info.backend),
            "kind": crate::render::adapter_kind_name(rendered.info.device_type),
            "device_type": crate::render::device_type_name(rendered.info.device_type),
            "driver": rendered.info.driver,
            "requested": adapter_want,
        },
        "card": {
            "name": "linework-card-v1",
            "resolution_px": [CARD_W, CARD_H],
            "dpr": 1,
            "paper_mapping": {
                "dpi": 96,
                "px_per_paper_mm": PX_PER_MM_PAPER,
                "scale": "1:100",
                "model_mm_per_paper_mm": SCALE_DENOMINATOR,
                "note": "96 dpi at DPR 1: 3.779528 px per paper mm; at 1:100 a 0.25 mm pen draws a 25 mm wide line in the model",
            },
            "weights": weights_json,
            "supersample_n": n,
            "samples_per_pixel": n * n,
            "colours": {
                "field": "#F7F5EF",
                "ink": "#1B2126",
                "hatch_face": "#E4DED0",
                "field_rgb": FIELD_RGB,
                "ink_rgb": INK_RGB,
                "face_rgb": FACE_RGB,
                "recovery_channel": RECOVERY_CHANNEL,
                "recovery_rule": "cov = (base - pixel) / (base - ink) on the R channel; base = field for strokes and arcs, base = hatch_face inside a hatch polygon",
            },
            "hatch": {
                "spacing_px": HATCH_SPACING_PX,
                "pen_mm": HATCH_PEN_MM,
                "pen_px": r6(weight_px(HATCH_PEN_MM)),
                "families": [
                    { "region": "hatch-45", "angles_deg": [45], "spacing_px": HATCH_SPACING_PX },
                    { "region": "hatch-cross-90", "angles_deg": [45, 135], "spacing_px": HATCH_SPACING_PX },
                ],
                "face_edge": "hard-edged: polygon inside test at the pixel centre, 0 or 1, no AA (stated limit)",
            },
            "primitives": {
                "total": card.len(),
                "segments": n_seg,
                "arcs": n_arc,
                "hatch_regions": n_hatch,
                "boxes_disjoint": disjoint,
                "box_margin_px": BOX_MARGIN_PX,
                "list": prims_json,
            },
        },
        "metrics": {
            "compared_px_rule": "a pixel is compared for weight w when its centre lies in the 2 px-expanded geometry bounding box of one of weight w's primitives; the expanded boxes are pairwise disjoint",
            "coverage_rule": "|cov_gpu - cov_ref| * line_width_px per pixel; cov_gpu recovered from the rendered image on the R channel; cov_ref = fraction of the N*N samples of the pixel that lie in the ink set (distance to the true centreline/arc <= half_px, hatch line distance <= half_px inside the hard-edged polygon), computed in f64",
            "coverage_headline": "coverage_err_all_px: maximum over ALL compared pixels, AA edge pixels and polygon-boundary pixels included",
            "channel_rule": "max per-channel |gpu - cpu_rendered| in 0..255 units, rendered image vs CPU reference rendered to the same colours",
            "channel_headline": "channel_err_polygon_edge_excluded: pixels whose centre is within 1.0 px of a hard-edged polygon boundary are excluded",
            "violation_exclusion_rule": "pixels whose centre is within 1.0 px of a hard-edged polygon (hatch face) boundary",
            "limits": { "coverage_px": COVERAGE_LIMIT_PX, "channel": CHANNEL_LIMIT },
            "good": {
                "sample_count": 1,
                "draw_calls": rendered.good_draw_calls,
                "draw_calls_with_controls": rendered.draw_calls,
                "overall": good_overall,
                "per_weight": rows_json(&rows),
            },
        },
        "predicate": {
            "pass": good_pass,
            "rule": "every ISO weight: coverage_err_all_px <= 0.5 px AND channel_err_polygon_edge_excluded <= 2/255",
            "controls_flagged": controls.values().all(|c| c.get("flagged").and_then(|v| v.as_bool()).unwrap_or(false)) && controls.len() == 2,
        },
        "controls": Value::Object(controls),
        "png": png_good,
        "png_reference": png_ref,
        "timings_ms": {
            "reference": r6(reference_ms),
            "gpu": r6(gpu_ms),
            "total": r6(start.elapsed().as_secs_f64() * 1000.0),
        },
    }))
}
