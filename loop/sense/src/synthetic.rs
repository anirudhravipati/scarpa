//! Deterministic synthetic sheet generator (§3 of the sensor brief).
//!
//! The built-in test plan is an A4 landscape (297×210 mm) sheet:
//! * room rectangle drawn as four wall lines (2 mm gaps at the corners so the v0 raster
//!   sensor, which never splits a closed loop, recovers each wall as a line);
//! * a vertical partition at x = 148 mm with a 20 mm doorway gap (y = 90..110 mm) — both
//!   partition lines touch the bottom/top walls (T-junctions);
//! * an open L-shaped polyline in the left room;
//! * an arc (r = 40 mm, 30°..140°) and a circle (r = 20 mm) in the right room;
//! * a border frame and corner registration marks inside the outer 14 mm band that the
//!   raster sensor ignores.
//!
//! The paper is rendered as a bright quad on a dark canvas through a homography
//! (`--skew` adds rotation plus a small perspective trapezoid), with optional fixed-seed
//! speckle (`--noise`). The truth JSON is `scarpa.sensed/1` with the exact primitives,
//! `residual_um = 0`, `confidence = 1`, `source.kind = "synthetic"`.

use std::f64::consts::FRAC_1_SQRT_2;

use crate::geom::{homography_apply, homography_from_quads, homography_invert, point_segment_distance, Pt};
use crate::schema::{Calibration, Entity, Paper, SensedDrawing, Source, SourceKind};
use crate::{fmt_mm_f64, image_err, sha256_hex, SenseError};

pub const CANVAS_W: u32 = 1600;
pub const CANVAS_H: u32 = 1200;
pub const DEFAULT_PAPER_W_MM: f64 = 297.0;
pub const DEFAULT_PAPER_H_MM: f64 = 210.0;
pub const DESIGN_W_MM: f64 = 297.0;
pub const DESIGN_H_MM: f64 = 210.0;
/// Stroke width of plan geometry in paper millimetres.
pub const STROKE_WIDTH_MM: f64 = 0.9;
/// Distance of the sheet border frame from the paper edge.
pub const BORDER_INSET_MM: f64 = 7.0;
/// Stroke width of the decorative border frame.
pub const BORDER_WIDTH_MM: f64 = 0.5;
/// Maximum absolute skew (degrees) accepted by the generator.
pub const MAX_SKEW_DEG: f64 = 10.0;

const BG_RGB: [u8; 3] = [28, 32, 38];
const PAPER_RGB: [u8; 3] = [246, 246, 242];
const INK_RGB: [u8; 3] = [18, 18, 18];

/// Options for [`generate`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntheticOptions {
    pub paper_w_mm: f64,
    pub paper_h_mm: f64,
    pub skew_deg: f64,
    pub noise: u8,
}

impl Default for SyntheticOptions {
    fn default() -> Self {
        Self {
            paper_w_mm: DEFAULT_PAPER_W_MM,
            paper_h_mm: DEFAULT_PAPER_H_MM,
            skew_deg: 0.0,
            noise: 0,
        }
    }
}

/// In-memory result of [`generate`].
#[derive(Clone, Debug)]
pub struct SyntheticOutput {
    pub png_bytes: Vec<u8>,
    pub truth: SensedDrawing,
    pub truth_json: String,
}

/// A plan primitive in paper millimetres, +Y up.
#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    Line { a: Pt, b: Pt },
    Polyline { points: Vec<Pt>, closed: bool },
    Arc { center: Pt, radius: f64, start_deg: f64, sweep_deg: f64 },
    Circle { center: Pt, radius: f64 },
}

fn validate(opts: &SyntheticOptions) -> Result<(), SenseError> {
    if !opts.paper_w_mm.is_finite() || !opts.paper_h_mm.is_finite() {
        return Err(SenseError::Usage("paper size must be finite".into()));
    }
    if opts.paper_w_mm < 10.0 || opts.paper_h_mm < 10.0 || opts.paper_w_mm > 5000.0 || opts.paper_h_mm > 5000.0 {
        return Err(SenseError::Usage(format!(
            "synthetic paper size must be within 10..5000 mm, got {}x{} mm",
            opts.paper_w_mm, opts.paper_h_mm
        )));
    }
    if !opts.skew_deg.is_finite() || opts.skew_deg.abs() > MAX_SKEW_DEG {
        return Err(SenseError::Usage(format!(
            "--skew must be within -{MAX_SKEW_DEG}..{MAX_SKEW_DEG} degrees, got {}",
            opts.skew_deg
        )));
    }
    Ok(())
}

/// Built-in A4 landscape test plan in design millimetres (297×210, origin bottom-left).
pub fn design_plan() -> Vec<Prim> {
    let mut plan = Vec::new();
    // Room rectangle (30,30)–(267,180) as four wall lines with 2 mm corner gaps.
    plan.push(Prim::Line { a: Pt::new(32.0, 30.0), b: Pt::new(265.0, 30.0) }); // bottom
    plan.push(Prim::Line { a: Pt::new(267.0, 32.0), b: Pt::new(267.0, 178.0) }); // right
    plan.push(Prim::Line { a: Pt::new(265.0, 180.0), b: Pt::new(32.0, 180.0) }); // top
    plan.push(Prim::Line { a: Pt::new(30.0, 178.0), b: Pt::new(30.0, 32.0) }); // left
    // Partition with a 20 mm doorway gap (y = 90..110), touching the bottom/top walls.
    plan.push(Prim::Line { a: Pt::new(148.0, 30.0), b: Pt::new(148.0, 90.0) });
    plan.push(Prim::Line { a: Pt::new(148.0, 110.0), b: Pt::new(148.0, 180.0) });
    // Open L-shaped polyline (counter) in the left room.
    plan.push(Prim::Polyline {
        points: vec![
            Pt::new(40.0, 155.0),
            Pt::new(100.0, 155.0),
            Pt::new(100.0, 125.0),
            Pt::new(65.0, 125.0),
        ],
        closed: false,
    });
    // Arc (door swing) in the right room.
    plan.push(Prim::Arc {
        center: Pt::new(210.0, 110.0),
        radius: 40.0,
        start_deg: 30.0,
        sweep_deg: 110.0,
    });
    // Circle (table) in the right room.
    plan.push(Prim::Circle { center: Pt::new(185.0, 62.0), radius: 20.0 });
    plan
}

/// Fit the 297×210 design frame into the requested paper size (uniform scale, centred).
fn transform_plan(plan: &[Prim], paper_w_mm: f64, paper_h_mm: f64) -> Vec<Prim> {
    let s = (paper_w_mm / DESIGN_W_MM).min(paper_h_mm / DESIGN_H_MM);
    let dx = (paper_w_mm - DESIGN_W_MM * s) / 2.0;
    let dy = (paper_h_mm - DESIGN_H_MM * s) / 2.0;
    let m = |p: Pt| Pt::new(dx + s * p.x, dy + s * p.y);
    plan.iter()
        .map(|prim| match prim {
            Prim::Line { a, b } => Prim::Line { a: m(*a), b: m(*b) },
            Prim::Polyline { points, closed } => {
                Prim::Polyline { points: points.iter().map(|p| m(*p)).collect(), closed: *closed }
            }
            Prim::Arc { center, radius, start_deg, sweep_deg } => Prim::Arc {
                center: m(*center),
                radius: radius * s,
                start_deg: *start_deg,
                sweep_deg: *sweep_deg,
            },
            Prim::Circle { center, radius } => Prim::Circle { center: m(*center), radius: radius * s },
        })
        .collect()
}

/// Render-space primitive: paper millimetres with y measured from the top edge.
#[derive(Clone, Debug)]
enum RPrim {
    Line { a: Pt, b: Pt },
    Polyline { points: Vec<Pt>, closed: bool },
    Arc { center: Pt, radius: f64, start_deg: f64, sweep_deg: f64 },
    Circle { center: Pt, radius: f64 },
}

#[derive(Clone, Debug)]
struct Stroke {
    prim: RPrim,
    half_width: f64,
    bbox: [f64; 4], // min_x, min_y, max_x, max_y (render mm, already expanded)
}

fn to_render(prim: &Prim, paper_h_mm: f64) -> RPrim {
    let f = |p: Pt| Pt::new(p.x, paper_h_mm - p.y);
    match prim {
        Prim::Line { a, b } => RPrim::Line { a: f(*a), b: f(*b) },
        Prim::Polyline { points, closed } => {
            RPrim::Polyline { points: points.iter().map(|p| f(*p)).collect(), closed: *closed }
        }
        Prim::Arc { center, radius, start_deg, sweep_deg } => RPrim::Arc {
            center: f(*center),
            radius: *radius,
            start_deg: *start_deg,
            sweep_deg: *sweep_deg,
        },
        Prim::Circle { center, radius } => RPrim::Circle { center: f(*center), radius: *radius },
    }
}

fn rprim_bbox(prim: &RPrim) -> [f64; 4] {
    match prim {
        RPrim::Line { a, b } => [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)],
        RPrim::Polyline { points, .. } => {
            let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            for p in points {
                b[0] = b[0].min(p.x);
                b[1] = b[1].min(p.y);
                b[2] = b[2].max(p.x);
                b[3] = b[3].max(p.y);
            }
            b
        }
        RPrim::Arc { center, radius, .. } | RPrim::Circle { center, radius } => {
            [center.x - radius, center.y - radius, center.x + radius, center.y + radius]
        }
    }
}

fn make_stroke(prim: RPrim, half_width: f64) -> Stroke {
    let mut bbox = rprim_bbox(&prim);
    bbox[0] -= half_width;
    bbox[1] -= half_width;
    bbox[2] += half_width;
    bbox[3] += half_width;
    Stroke { prim, half_width, bbox }
}

fn rprim_distance(prim: &RPrim, p: Pt) -> f64 {
    match prim {
        RPrim::Line { a, b } => point_segment_distance(p, *a, *b),
        RPrim::Polyline { points, closed } => {
            let mut best = f64::INFINITY;
            for w in points.windows(2) {
                best = best.min(point_segment_distance(p, w[0], w[1]));
            }
            if *closed && points.len() >= 2 {
                best = best.min(point_segment_distance(p, points[points.len() - 1], points[0]));
            }
            best
        }
        RPrim::Arc { center, radius, start_deg, sweep_deg } => {
            // Angles are measured in the y-up paper frame; the render frame has y down.
            let dx = p.x - center.x;
            let dy_up = center.y - p.y;
            let d = dx.hypot(dy_up);
            let ang = dy_up.atan2(dx).to_degrees();
            let delta = (ang - start_deg).rem_euclid(360.0);
            if *sweep_deg >= 360.0 || delta <= *sweep_deg {
                (d - radius).abs()
            } else {
                let e = |deg: f64| {
                    let r = deg.to_radians();
                    Pt::new(center.x + radius * r.cos(), center.y - radius * r.sin())
                };
                let p0 = e(*start_deg);
                let p1 = e(start_deg + sweep_deg);
                crate::geom::dist(p, p0).min(crate::geom::dist(p, p1))
            }
        }
        RPrim::Circle { center, radius } => ((p.x - center.x).hypot(p.y - center.y) - radius).abs(),
    }
}

fn stroke_covers(s: &Stroke, p: Pt) -> bool {
    if p.x < s.bbox[0] || p.x > s.bbox[2] || p.y < s.bbox[1] || p.y > s.bbox[3] {
        return false;
    }
    rprim_distance(&s.prim, p) <= s.half_width
}

fn build_strokes(plan: &[Prim], paper_w_mm: f64, paper_h_mm: f64) -> Vec<Stroke> {
    let mut strokes: Vec<Stroke> = plan
        .iter()
        .map(|prim| make_stroke(to_render(prim, paper_h_mm), STROKE_WIDTH_MM / 2.0))
        .collect();

    // Decorative border frame (inside the 14 mm band the sensor ignores).
    let inset = BORDER_INSET_MM;
    let frame = [
        (Pt::new(inset, inset), Pt::new(paper_w_mm - inset, inset)),
        (Pt::new(paper_w_mm - inset, inset), Pt::new(paper_w_mm - inset, paper_h_mm - inset)),
        (Pt::new(paper_w_mm - inset, paper_h_mm - inset), Pt::new(inset, paper_h_mm - inset)),
        (Pt::new(inset, paper_h_mm - inset), Pt::new(inset, inset)),
    ];
    for (a, b) in frame {
        strokes.push(make_stroke(RPrim::Line { a, b }, BORDER_WIDTH_MM / 2.0));
    }
    // Corner registration crosses centred at 11 mm, 11 mm from each corner.
    let c = 11.0f64;
    let h = 1.3 * FRAC_1_SQRT_2;
    let centres = [
        Pt::new(c, c),
        Pt::new(paper_w_mm - c, c),
        Pt::new(paper_w_mm - c, paper_h_mm - c),
        Pt::new(c, paper_h_mm - c),
    ];
    for m in centres {
        for (sx, sy) in [(1.0, 1.0), (1.0, -1.0)] {
            let a = Pt::new(m.x - sx * h, m.y - sy * h);
            let b = Pt::new(m.x + sx * h, m.y + sy * h);
            strokes.push(make_stroke(RPrim::Line { a, b }, BORDER_WIDTH_MM / 2.0));
        }
    }
    strokes
}

/// Image-space paper quad (tl, tr, br, bl continuous pixel coordinates) for the canvas.
fn canvas_quad(paper_w_mm: f64, paper_h_mm: f64, skew_deg: f64) -> [Pt; 4] {
    let box_w = 1320.0;
    let box_h = 960.0;
    let s = (box_w / paper_w_mm).min(box_h / paper_h_mm);
    let pw = paper_w_mm * s;
    let ph = paper_h_mm * s;
    let cx = CANVAS_W as f64 / 2.0;
    let cy = CANVAS_H as f64 / 2.0;
    let base = [
        Pt::new(cx - pw / 2.0, cy - ph / 2.0),
        Pt::new(cx + pw / 2.0, cy - ph / 2.0),
        Pt::new(cx + pw / 2.0, cy + ph / 2.0),
        Pt::new(cx - pw / 2.0, cy + ph / 2.0),
    ];
    let (sin, cos) = skew_deg.to_radians().sin_cos();
    let persp = 0.003 * skew_deg;
    let mut out = [Pt::new(0.0, 0.0); 4];
    for i in 0..4 {
        let dx = base[i].x - cx;
        let dy = base[i].y - cy;
        let xr = cx + dx * cos - dy * sin;
        let yr = cy + dx * sin + dy * cos;
        let f = 1.0 + persp * (yr - cy) / (ph / 2.0);
        out[i] = Pt::new(cx + (xr - cx) * f, yr);
    }
    out
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Fixed-seed salt-and-pepper-style speckle: each pixel is replaced by a random grey with
/// probability `(noise / 255) * 0.03` (so 255 ≈ 3 % of all canvas pixels).
fn apply_noise(rgb: &mut [u8], noise: u8) {
    if noise == 0 {
        return;
    }
    let p = (noise as f64 / 255.0) * 0.03;
    let threshold = (p * 1_000_000.0) as u64;
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    for px in rgb.chunks_exact_mut(3) {
        let r = splitmix64(&mut state);
        let v = splitmix64(&mut state);
        if (r & 0xFFFF_FFFF) % 1_000_000 < threshold {
            let g = (v & 0xFF) as u8;
            px[0] = g;
            px[1] = g;
            px[2] = g;
        }
    }
}

fn encode_png(rgb: &[u8], w: u32, h: u32) -> Result<Vec<u8>, SenseError> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc
            .write_header()
            .map_err(|e| SenseError::Png(format!("cannot write PNG header: {e}")))?;
        writer
            .write_image_data(rgb)
            .map_err(|e| SenseError::Png(format!("cannot write PNG data: {e}")))?;
        writer
            .finish()
            .map_err(|e| SenseError::Png(format!("cannot finish PNG: {e}")))?;
    }
    Ok(out)
}

fn mm_to_um(mm: f64) -> i64 {
    (mm * 1000.0).round() as i64
}

fn pt_to_um(p: Pt) -> [i64; 2] {
    [mm_to_um(p.x), mm_to_um(p.y)]
}

fn truth_entities(plan: &[Prim]) -> Vec<Entity> {
    plan.iter()
        .map(|prim| match prim {
            Prim::Line { a, b } => Entity::line("0", pt_to_um(*a), pt_to_um(*b)),
            Prim::Polyline { points, closed } => {
                Entity::polyline("0", points.iter().map(|p| pt_to_um(*p)).collect(), *closed)
            }
            Prim::Arc { center, radius, start_deg, sweep_deg } => Entity::arc(
                "0",
                pt_to_um(*center),
                mm_to_um(*radius),
                (*start_deg * 1000.0).round() as i64,
                (*sweep_deg * 1000.0).round() as i64,
            ),
            Prim::Circle { center, radius } => Entity::circle("0", pt_to_um(*center), mm_to_um(*radius)),
        })
        .collect()
}

/// Render the synthetic sheet and build its ground-truth drawing.
/// `png_name` becomes `source.name` in the truth JSON.
pub fn generate(opts: &SyntheticOptions, png_name: &str) -> Result<SyntheticOutput, SenseError> {
    validate(opts)?;
    let w_mm = opts.paper_w_mm;
    let h_mm = opts.paper_h_mm;
    let plan = transform_plan(&design_plan(), w_mm, h_mm);
    let strokes = build_strokes(&plan, w_mm, h_mm);

    let src = [Pt::new(0.0, 0.0), Pt::new(w_mm, 0.0), Pt::new(w_mm, h_mm), Pt::new(0.0, h_mm)];
    let dst = canvas_quad(w_mm, h_mm, opts.skew_deg);
    let h = homography_from_quads(src, dst)
        .ok_or_else(|| image_err("internal error: synthetic paper homography is singular"))?;
    let h_inv = homography_invert(&h)
        .ok_or_else(|| image_err("internal error: synthetic paper homography cannot be inverted"))?;

    let (cw, ch) = (CANVAS_W as usize, CANVAS_H as usize);
    let mut rgb = vec![0u8; cw * ch * 3];
    for py in 0..ch {
        for px in 0..cw {
            let o = (py * cw + px) * 3;
            let p = homography_apply(&h_inv, Pt::new(px as f64 + 0.5, py as f64 + 0.5));
            let c = match p {
                Some(q) if q.x >= 0.0 && q.x <= w_mm && q.y >= 0.0 && q.y <= h_mm => {
                    if strokes.iter().any(|s| stroke_covers(s, q)) {
                        INK_RGB
                    } else {
                        PAPER_RGB
                    }
                }
                _ => BG_RGB,
            };
            rgb[o] = c[0];
            rgb[o + 1] = c[1];
            rgb[o + 2] = c[2];
        }
    }
    apply_noise(&mut rgb, opts.noise);
    let png_bytes = encode_png(&rgb, CANVAS_W, CANVAS_H)?;
    let sha = sha256_hex(&png_bytes);

    let paper = Paper::new(
        mm_to_um(w_mm),
        mm_to_um(h_mm),
        Calibration::Known,
        format!(
            "synthetic sheet: declared paper {}x{} mm; ground truth from generator (residual 0, confidence 1 by construction); skew {} deg, noise {}",
            fmt_mm_f64(w_mm),
            fmt_mm_f64(h_mm),
            fmt_mm_f64(opts.skew_deg),
            opts.noise
        ),
    );
    let source = Source { kind: SourceKind::Synthetic, name: png_name.to_string(), sha256: sha };
    let truth = SensedDrawing::new(source, paper, truth_entities(&plan));
    let truth_json = truth.to_json().map_err(|e| image_err(format!("cannot serialise truth JSON: {e}")))?;
    Ok(SyntheticOutput { png_bytes, truth, truth_json })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_plan_has_expected_primitives() {
        let plan = design_plan();
        assert_eq!(plan.len(), 9);
        let lines = plan.iter().filter(|p| matches!(p, Prim::Line { .. })).count();
        assert_eq!(lines, 6);
    }

    #[test]
    fn truth_uses_integer_micrometres() {
        let plan = design_plan();
        let ents = truth_entities(&plan);
        assert_eq!(ents[0].a_um, Some([32_000, 30_000]));
        assert_eq!(ents[0].b_um, Some([265_000, 30_000]));
        assert_eq!(ents[6].points_um.as_ref().unwrap().len(), 4);
        assert_eq!(ents[7].center_um, Some([210_000, 110_000]));
        assert_eq!(ents[7].radius_um, Some(40_000));
        assert_eq!(ents[7].start_mdeg, Some(30_000));
        assert_eq!(ents[7].sweep_mdeg, Some(110_000));
        assert_eq!(ents[8].radius_um, Some(20_000));
    }

    #[test]
    fn noise_is_deterministic_and_bounded() {
        let mut a = vec![128u8; 3 * 1000];
        let mut b = a.clone();
        apply_noise(&mut a, 120);
        apply_noise(&mut b, 120);
        assert_eq!(a, b);
        let changed = a.chunks_exact(3).filter(|p| p[0] != 128).count();
        // p ≈ 120/255*0.03 ≈ 1.4 % of 1000 pixels; expect a handful, allow a wide band.
        assert!(changed > 0 && changed < 80, "changed={changed}");
        let mut c = vec![128u8; 3 * 1000];
        let orig = c.clone();
        apply_noise(&mut c, 0);
        assert_eq!(c, orig);
    }

    #[test]
    fn rejects_out_of_range_options() {
        let mut o = SyntheticOptions::default();
        o.skew_deg = 11.0;
        assert!(matches!(generate(&o, "x.png"), Err(SenseError::Usage(_))));
        let mut o = SyntheticOptions::default();
        o.paper_w_mm = 5.0;
        assert!(matches!(generate(&o, "x.png"), Err(SenseError::Usage(_))));
    }

    #[test]
    fn canvas_quad_stays_inside_canvas_for_max_skew() {
        for skew in [-10.0, 0.0, 10.0] {
            let q = canvas_quad(297.0, 210.0, skew);
            for p in q {
                assert!(p.x > 0.0 && p.x < CANVAS_W as f64, "{p:?}");
                assert!(p.y > 0.0 && p.y < CANVAS_H as f64, "{p:?}");
            }
        }
    }
}
