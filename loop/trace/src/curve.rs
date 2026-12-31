//! Scarpa curve entities in paper space (µm, angles in millidegrees CCW) and their
//! pixel-space sampling.
//!
//! * `line` — segment `a_um → b_um`.
//! * `circle` — `center_um`, `radius_um`.
//! * `arc` — `center_um`, `radius_um`, `start_mdeg`, `sweep_mdeg` (0 < |sweep| < 360000).
//! * `ellipse` — `center_um`, `major_radius_um`, `minor_radius_um`, `rotation_mdeg`,
//!   `start_mdeg`, `sweep_mdeg` (full ellipse: start 0, sweep 360000). Point at parameter
//!   `t`: `center + R(rotation)·(a cos t, b sin t)`.
//! * `spline` — clamped uniform B-spline over `control_points_um` of `degree` 1..3; when
//!   `closed`, the control polygon wraps (periodic uniform B-spline evaluated over the
//!   wrap, parameter `t` in `[0, n)`).
//!
//! A cubic Bézier with four control points is exactly a degree-3 clamped uniform B-spline
//! with four control points (knots `[0,0,0,0,1,1,1,1]`), so `bezier` fits emit a `spline`
//! entity with `degree = 3` and four control points.

use serde_json::{json, Value};

use crate::calib::{fmt_num, num, point};
use crate::geom::{dist, nearest_on_segment, wrap_mdeg_i64, Pt, Sampled};

pub const COORD_LIMIT_UM: f64 = 1e15;
pub const MAX_SPLINE_POINTS: usize = 1024;
/// Hard cap on samples per curve for a single flattening (pathological sagitta guards).
const MAX_SAMPLES: usize = 65_536;

/// The curve models accepted by `fit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelKind {
    Line,
    Circle,
    Arc,
    Ellipse,
    Bezier,
    BSpline,
}

impl ModelKind {
    pub fn parse(s: &str) -> Option<ModelKind> {
        match s {
            "line" => Some(ModelKind::Line),
            "circle" => Some(ModelKind::Circle),
            "arc" => Some(ModelKind::Arc),
            "ellipse" => Some(ModelKind::Ellipse),
            "bezier" => Some(ModelKind::Bezier),
            "bspline" => Some(ModelKind::BSpline),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            ModelKind::Line => "line",
            ModelKind::Circle => "circle",
            ModelKind::Arc => "arc",
            ModelKind::Ellipse => "ellipse",
            ModelKind::Bezier => "bezier",
            ModelKind::BSpline => "bspline",
        }
    }
    /// Command name emitted for a fitted curve of this model.
    pub fn command_name(self) -> &'static str {
        match self {
            ModelKind::Line => "drawing.line.create",
            ModelKind::Circle => "drawing.circle.create",
            ModelKind::Arc => "drawing.arc.create",
            ModelKind::Ellipse => "drawing.ellipse.create",
            ModelKind::Bezier | ModelKind::BSpline => "drawing.spline.create",
        }
    }
    /// Entity `kind` tag corresponding to this model.
    pub fn entity_kind(self) -> &'static str {
        match self {
            ModelKind::Line => "line",
            ModelKind::Circle => "circle",
            ModelKind::Arc => "arc",
            ModelKind::Ellipse => "ellipse",
            ModelKind::Bezier | ModelKind::BSpline => "spline",
        }
    }
}

/// Map a `drawing.*.create` command name to an entity kind.
pub fn kind_from_command(name: &str) -> Option<&'static str> {
    match name {
        "drawing.line.create" => Some("line"),
        "drawing.circle.create" => Some("circle"),
        "drawing.arc.create" => Some("arc"),
        "drawing.ellipse.create" => Some("ellipse"),
        "drawing.spline.create" => Some("spline"),
        _ => None,
    }
}

/// Map an entity kind or model name to its canonical entity kind.
pub fn canonical_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "line" => Some("line"),
        "circle" => Some("circle"),
        "arc" => Some("arc"),
        "ellipse" => Some("ellipse"),
        "bezier" | "bspline" | "spline" => Some("spline"),
        _ => None,
    }
}

/// A curve in paper space: µm and millidegrees (stored as `f64`, quantised when emitted).
#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Line {
        a: Pt,
        b: Pt,
    },
    Circle {
        center: Pt,
        radius: f64,
    },
    Arc {
        center: Pt,
        radius: f64,
        start_mdeg: f64,
        sweep_mdeg: f64,
    },
    Ellipse {
        center: Pt,
        major: f64,
        minor: f64,
        rotation_mdeg: f64,
        start_mdeg: f64,
        sweep_mdeg: f64,
    },
    Spline {
        control: Vec<Pt>,
        degree: u8,
        closed: bool,
    },
}

impl Curve {
    /// Entity kind tag (`line|circle|arc|ellipse|spline`).
    pub fn kind(&self) -> &'static str {
        match self {
            Curve::Line { .. } => "line",
            Curve::Circle { .. } => "circle",
            Curve::Arc { .. } => "arc",
            Curve::Ellipse { .. } => "ellipse",
            Curve::Spline { .. } => "spline",
        }
    }

    /// `drawing.*.create` command name for this curve.
    pub fn command_name(&self) -> &'static str {
        match self {
            Curve::Line { .. } => "drawing.line.create",
            Curve::Circle { .. } => "drawing.circle.create",
            Curve::Arc { .. } => "drawing.arc.create",
            Curve::Ellipse { .. } => "drawing.ellipse.create",
            Curve::Spline { .. } => "drawing.spline.create",
        }
    }

    /// Whether the curve is a closed loop (circle, full ellipse, closed spline).
    pub fn is_closed(&self) -> bool {
        match self {
            Curve::Circle { .. } => true,
            Curve::Ellipse { sweep_mdeg, .. } => sweep_mdeg.abs() >= 360_000.0 - 1e-9,
            Curve::Spline { closed, .. } => *closed,
            _ => false,
        }
    }

    /// Whether the curve is a full ellipse (sweep 360000).
    pub fn is_full_ellipse(&self) -> bool {
        matches!(self, Curve::Ellipse { sweep_mdeg, .. } if sweep_mdeg.abs() >= 360_000.0 - 1e-9)
    }

    /// Validate the entity contract (finite, in-domain, shapes admissible).
    pub fn validate(&self) -> Result<(), String> {
        let chk_pt = |p: Pt, what: &str| -> Result<(), String> {
            if !p.is_finite() {
                return Err(format!("{what} is not finite"));
            }
            if p.x.abs() > COORD_LIMIT_UM || p.y.abs() > COORD_LIMIT_UM {
                return Err(format!("{what} exceeds the coordinate domain (+-1e15 um)"));
            }
            Ok(())
        };
        let chk_len = |v: f64, what: &str| -> Result<(), String> {
            if !v.is_finite() {
                return Err(format!("{what} is not finite"));
            }
            if v <= 0.0 {
                return Err(format!("{what} must be positive"));
            }
            if v > COORD_LIMIT_UM {
                return Err(format!("{what} exceeds the coordinate domain"));
            }
            Ok(())
        };
        match self {
            Curve::Line { a, b } => {
                chk_pt(*a, "a_um")?;
                chk_pt(*b, "b_um")?;
                if dist(*a, *b) <= 1e-9 {
                    return Err("degenerate line: a_um equals b_um".to_string());
                }
            }
            Curve::Circle { center, radius } => {
                chk_pt(*center, "center_um")?;
                chk_len(*radius, "radius_um")?;
            }
            Curve::Arc {
                center,
                radius,
                start_mdeg,
                sweep_mdeg,
            } => {
                chk_pt(*center, "center_um")?;
                chk_len(*radius, "radius_um")?;
                if !start_mdeg.is_finite() || !sweep_mdeg.is_finite() {
                    return Err("arc angles must be finite".to_string());
                }
                if *sweep_mdeg == 0.0 || sweep_mdeg.abs() >= 360_000.0 {
                    return Err(
                        "arc sweep_mdeg must be nonzero and strictly less than a full turn (360000)"
                            .to_string(),
                    );
                }
            }
            Curve::Ellipse {
                center,
                major,
                minor,
                rotation_mdeg,
                start_mdeg,
                sweep_mdeg,
            } => {
                chk_pt(*center, "center_um")?;
                chk_len(*major, "major_radius_um")?;
                chk_len(*minor, "minor_radius_um")?;
                if minor > major {
                    return Err("ellipse minor_radius_um must not exceed major_radius_um".to_string());
                }
                if !rotation_mdeg.is_finite() || !start_mdeg.is_finite() || !sweep_mdeg.is_finite() {
                    return Err("ellipse angles must be finite".to_string());
                }
                if *sweep_mdeg == 0.0 || sweep_mdeg.abs() > 360_000.0 {
                    return Err(
                        "ellipse sweep_mdeg must be nonzero with |sweep_mdeg| <= 360000".to_string(),
                    );
                }
            }
            Curve::Spline {
                control,
                degree,
                ..
            } => {
                if control.len() < 2 || control.len() > MAX_SPLINE_POINTS {
                    return Err(format!(
                        "spline control_points_um must have 2..{MAX_SPLINE_POINTS} points"
                    ));
                }
                if !(1..=3).contains(degree) {
                    return Err("spline degree must be 1, 2 or 3".to_string());
                }
                if (*degree as usize) > control.len() - 1 {
                    return Err(format!(
                        "spline degree {} exceeds control_points_um.len()-1 ({})",
                        degree,
                        control.len() - 1
                    ));
                }
                for (i, p) in control.iter().enumerate() {
                    chk_pt(*p, &format!("control_points_um[{i}]"))?;
                }
            }
        }
        Ok(())
    }

    /// Quantise to the integer entity domain (µm, millidegrees) per the Scarpa entity
    /// contract: centres/radii/control points rounded to integer µm, angles rounded to
    /// integer mdeg, `rotation_mdeg` canonical in `[0, 180000)`, `start_mdeg` wrapped into
    /// `[0, 360000)`, full ellipses canonical `start = 0, sweep = 360000`.
    pub fn quantize(&self) -> Curve {
        let rp = |p: Pt| Pt::new(p.x.round(), p.y.round());
        match self {
            Curve::Line { a, b } => Curve::Line {
                a: rp(*a),
                b: rp(*b),
            },
            Curve::Circle { center, radius } => Curve::Circle {
                center: rp(*center),
                radius: radius.round().max(1.0),
            },
            Curve::Arc {
                center,
                radius,
                start_mdeg,
                sweep_mdeg,
            } => {
                let sweep_abs = sweep_mdeg.abs().round();
                let sign = if *sweep_mdeg < 0.0 { -1.0 } else { 1.0 };
                Curve::Arc {
                    center: rp(*center),
                    radius: radius.round().max(1.0),
                    start_mdeg: wrap_mdeg_i64(start_mdeg.round() as i64) as f64,
                    sweep_mdeg: sign * sweep_abs,
                }
            }
            Curve::Ellipse {
                center,
                major,
                minor,
                rotation_mdeg,
                start_mdeg,
                sweep_mdeg,
            } => {
                let mut maj = major.round().max(1.0);
                let mut min = minor.round().max(1.0);
                let mut rot = rotation_mdeg.round();
                let mut start = start_mdeg.round();
                if min > maj {
                    std::mem::swap(&mut maj, &mut min);
                    rot += 90_000.0;
                }
                let k = (rot / 180_000.0).floor();
                rot -= k * 180_000.0;
                start -= k * 180_000.0;
                let mut rot_i = rot.round() as i64;
                rot_i = rot_i.rem_euclid(180_000);
                let sweep_abs = sweep_mdeg.abs().round();
                let (start_i, sweep_i) = if sweep_abs >= 360_000.0 {
                    (0i64, 360_000i64)
                } else {
                    let s = wrap_mdeg_i64(start.round() as i64);
                    let sign = if *sweep_mdeg < 0.0 { -1i64 } else { 1i64 };
                    (s, sign * sweep_abs as i64)
                };
                Curve::Ellipse {
                    center: rp(*center),
                    major: maj,
                    minor: min,
                    rotation_mdeg: rot_i as f64,
                    start_mdeg: start_i as f64,
                    sweep_mdeg: sweep_i as f64,
                }
            }
            Curve::Spline {
                control,
                degree,
                closed,
            } => Curve::Spline {
                control: control.iter().map(|p| rp(*p)).collect(),
                degree: *degree,
                closed: *closed,
            },
        }
    }

    /// Scalar scales used for notes (e.g. "fitted radius 20001 um").
    pub fn command_args(&self, layer: &str) -> Value {
        let pt = |p: Pt| json!([p.x.round() as i64, p.y.round() as i64]);
        match self {
            Curve::Line { a, b } => json!({"layer": layer, "a_um": pt(*a), "b_um": pt(*b)}),
            Curve::Circle { center, radius } => json!({
                "layer": layer,
                "center_um": pt(*center),
                "radius_um": radius.round() as i64
            }),
            Curve::Arc {
                center,
                radius,
                start_mdeg,
                sweep_mdeg,
            } => json!({
                "layer": layer,
                "center_um": pt(*center),
                "radius_um": radius.round() as i64,
                "start_mdeg": start_mdeg.round() as i64,
                "sweep_mdeg": sweep_mdeg.round() as i64
            }),
            Curve::Ellipse {
                center,
                major,
                minor,
                rotation_mdeg,
                start_mdeg,
                sweep_mdeg,
            } => json!({
                "layer": layer,
                "center_um": pt(*center),
                "major_radius_um": major.round() as i64,
                "minor_radius_um": minor.round() as i64,
                "rotation_mdeg": rotation_mdeg.round() as i64,
                "start_mdeg": start_mdeg.round() as i64,
                "sweep_mdeg": sweep_mdeg.round() as i64
            }),
            Curve::Spline {
                control,
                degree,
                closed,
            } => json!({
                "layer": layer,
                "control_points_um": control.iter().map(|p| json!([p.x.round() as i64, p.y.round() as i64])).collect::<Vec<_>>(),
                "degree": degree,
                "closed": closed
            }),
        }
    }

    /// Flatten the curve in paper space so every chord's sagitta is ≤ `sagitta_um`.
    pub fn sample(&self, sagitta_um: f64) -> Sampled {
        let sag = sagitta_um.max(1e-6);
        match self {
            Curve::Line { a, b } => Sampled::from_polyline(vec![*a, *b], false),
            Curve::Circle { center, radius } => {
                let r = radius.max(1e-9);
                let step = if sag >= r {
                    std::f64::consts::FRAC_PI_2
                } else {
                    2.0 * (1.0 - sag / r).clamp(-1.0, 1.0).acos()
                };
                let n = ((std::f64::consts::TAU / step.max(1e-9)).ceil() as usize).clamp(8, MAX_SAMPLES);
                let pts = (0..n)
                    .map(|i| {
                        let t = std::f64::consts::TAU * i as f64 / n as f64;
                        Pt::new(center.x + r * t.cos(), center.y + r * t.sin())
                    })
                    .collect();
                Sampled::from_polyline(pts, true)
            }
            Curve::Arc {
                center,
                radius,
                start_mdeg,
                sweep_mdeg,
            } => {
                let r = radius.max(1e-9);
                let step = if sag >= r {
                    std::f64::consts::FRAC_PI_2
                } else {
                    2.0 * (1.0 - sag / r).clamp(-1.0, 1.0).acos()
                };
                let sweep_rad = sweep_mdeg * std::f64::consts::PI / 180_000.0;
                let n = ((sweep_rad.abs() / step.max(1e-9)).ceil() as usize).clamp(2, MAX_SAMPLES);
                let start_rad = start_mdeg * std::f64::consts::PI / 180_000.0;
                let pts = (0..=n)
                    .map(|i| {
                        let t = start_rad + sweep_rad * i as f64 / n as f64;
                        Pt::new(center.x + r * t.cos(), center.y + r * t.sin())
                    })
                    .collect();
                Sampled::from_polyline(pts, false)
            }
            Curve::Ellipse {
                center,
                major,
                minor,
                rotation_mdeg,
                start_mdeg,
                sweep_mdeg,
            } => {
                let a = major.max(1e-9);
                let b = minor.max(1e-9);
                let max_step = if sag >= a { std::f64::consts::FRAC_PI_2 } else { (8.0 * sag / a).sqrt() };
                let step = max_step.clamp(1e-5, std::f64::consts::FRAC_PI_2 * 0.999);
                let full = sweep_mdeg.abs() >= 360_000.0 - 1e-9;
                let sweep_rad = if full {
                    if *sweep_mdeg < 0.0 { -std::f64::consts::TAU } else { std::f64::consts::TAU }
                } else {
                    sweep_mdeg * std::f64::consts::PI / 180_000.0
                };
                let n = ((sweep_rad.abs() / step).ceil() as usize)
                    .clamp(if full { 8 } else { 2 }, MAX_SAMPLES);
                let start_rad = start_mdeg * std::f64::consts::PI / 180_000.0;
                let rot = rotation_mdeg * std::f64::consts::PI / 180_000.0;
                let (sr, cr) = rot.sin_cos();
                let count = if full { n } else { n + 1 };
                let pts = (0..count)
                    .map(|i| {
                        let t = start_rad + sweep_rad * i as f64 / n as f64;
                        let (st, ct) = t.sin_cos();
                        let lx = a * ct;
                        let ly = b * st;
                        Pt::new(center.x + cr * lx - sr * ly, center.y + sr * lx + cr * ly)
                    })
                    .collect();
                Sampled::from_polyline(pts, full)
            }
            Curve::Spline {
                control,
                degree,
                closed,
            } => flatten_spline(control, *degree as usize, *closed, sag),
        }
    }

    /// Map paper-space samples to pixel space through the calibration.
    pub fn sample_px(&self, sagitta_um: f64, calib: &crate::calib::Calibration) -> Sampled {
        let paper = self.sample(sagitta_um);
        let pts: Vec<Pt> = paper.pts.iter().map(|p| calib.paper_to_px(*p)).collect();
        // Cumulative lengths must be recomputed in pixel space (arc fractions, coverage
        // sampling and whiskers are all measured in pixels).
        let mut cum = Vec::with_capacity(pts.len());
        let mut acc = 0.0;
        for (i, p) in pts.iter().enumerate() {
            if i > 0 {
                acc += dist(pts[i - 1], *p);
            }
            cum.push(acc);
        }
        Sampled {
            pts,
            closed: paper.closed,
            params: paper.params,
            cum,
        }
    }

    /// Distance (paper µm) from `p` to this curve, exact for line/circle/arc and measured
    /// against the flattened `sampled` curve for ellipse/spline.
    pub fn distance_paper(&self, p: Pt, sampled: &Sampled) -> f64 {
        match self {
            Curve::Line { a, b } => nearest_on_segment(p, *a, *b).1,
            Curve::Circle { center, radius } => ((dist(p, *center)) - radius).abs(),
            Curve::Arc {
                center,
                radius,
                start_mdeg,
                sweep_mdeg,
            } => {
                let d = dist(p, *center);
                let theta = (p.y - center.y).atan2(p.x - center.x);
                let start = start_mdeg * std::f64::consts::PI / 180_000.0;
                let sweep = sweep_mdeg * std::f64::consts::PI / 180_000.0;
                if angle_in_sweep(theta, start, sweep) {
                    (d - radius).abs()
                } else {
                    let n = sampled.pts.len();
                    let p0 = sampled.pts[0];
                    let p1 = sampled.pts[n - 1];
                    dist(p, p0).min(dist(p, p1))
                }
            }
            Curve::Ellipse { .. } | Curve::Spline { .. } => sampled.nearest(p).dist,
        }
    }

    /// Endpoints of an open arc in paper space (start, end).
    pub fn arc_endpoints(center: Pt, radius: f64, start_mdeg: f64, sweep_mdeg: f64) -> (Pt, Pt) {
        let s = start_mdeg * std::f64::consts::PI / 180_000.0;
        let e = (start_mdeg + sweep_mdeg) * std::f64::consts::PI / 180_000.0;
        (
            Pt::new(center.x + radius * s.cos(), center.y + radius * s.sin()),
            Pt::new(center.x + radius * e.cos(), center.y + radius * e.sin()),
        )
    }
}

/// True when polar angle `theta` (rad) lies within the sweep starting at `start` (rad)
/// with signed `sweep` (rad, |sweep| < 2π).
pub fn angle_in_sweep(theta: f64, start: f64, sweep: f64) -> bool {
    let two_pi = std::f64::consts::TAU;
    let dir = if sweep >= 0.0 { 1.0 } else { -1.0 };
    let off = (dir * (theta - start)).rem_euclid(two_pi);
    off <= sweep.abs() + 1e-12
}

// ---------------------------------------------------------------------------------------
// B-spline evaluation
// ---------------------------------------------------------------------------------------

/// Clamped uniform knot vector for `n` control points of degree `p` over `[0, 1]`
/// (requires `n >= p + 1`).
pub fn clamped_knots(n: usize, p: usize) -> Vec<f64> {
    let m = n + p + 1;
    let mut k = vec![0.0; m];
    for i in 0..=p {
        k[i] = 0.0;
        k[m - 1 - i] = 1.0;
    }
    let interior = n - p - 1;
    for j in 1..=interior {
        k[p + j] = j as f64 / (interior + 1) as f64;
    }
    k
}

/// Sparse B-spline basis row: `len` (`= degree + 1`) control-point indices and weights.
#[derive(Clone, Copy, Debug)]
pub struct Basis {
    pub idx: [usize; 4],
    pub w: [f64; 4],
    pub len: usize,
}

/// Nonzero B-spline basis functions (Piegl & Tiller, `BasisFuns`), returning `p + 1`
/// weights for control points `span-p ..= span`. `knots` holds the local knot window.
fn basis_funs(span: usize, t: f64, p: usize, knots: &[f64]) -> [f64; 4] {
    let mut n = [0.0f64; 4];
    let mut left = [0.0f64; 4];
    let mut right = [0.0f64; 4];
    n[0] = 1.0;
    for j in 1..=p {
        left[j] = t - knots[span + 1 - j];
        right[j] = knots[span + j] - t;
        let mut saved = 0.0;
        for r in 0..j {
            let denom = right[r + 1] + left[j - r];
            let temp = if denom.abs() < 1e-300 { 0.0 } else { n[r] / denom };
            n[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        n[j] = saved;
    }
    n
}

/// Knot `i` of the clamped uniform knot vector for `n` control points of degree `p`.
#[inline]
fn open_knot(i: usize, n: usize, p: usize) -> f64 {
    if i <= p {
        0.0
    } else if i >= n {
        1.0
    } else {
        (i - p) as f64 / (n - p) as f64
    }
}

/// Basis row for an open clamped uniform B-spline with `n` control points of degree `p`
/// at `t` in `[0, 1]`. Allocation-free; requires `n >= p + 1` and `p <= 3`.
pub fn open_basis_row(n: usize, p: usize, t: f64) -> Basis {
    let tt = t.clamp(0.0, 1.0);
    let span = if tt >= 1.0 {
        n - 1
    } else {
        // largest k in p..=n-1 with knot(k) <= tt (knot(k+1) > tt)
        let mut lo = p;
        let mut hi = n - 1;
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            if open_knot(mid, n, p) <= tt {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    };
    // Local knot window knots[span+1-p ..= span+p], re-indexed so that the generic
    // basis routine sees span' = p - 1.
    let base = span + 1 - p;
    let mut knots = [0.0f64; 8];
    for (j, slot) in knots.iter_mut().enumerate().take(2 * p + 1) {
        *slot = open_knot(base + j, n, p);
    }
    let w = basis_funs(p - 1, tt, p, &knots);
    let mut idx = [0usize; 4];
    for (j, slot) in idx.iter_mut().enumerate().take(p + 1) {
        *slot = span - p + j;
    }
    Basis { idx, w, len: p + 1 }
}

/// Basis row for a closed periodic uniform B-spline at parameter `t` (domain `[0, n)`):
/// control indices are `(i + j) mod n`. Allocation-free; requires `n >= p + 1`, `p <= 3`.
pub fn closed_basis_row(n: usize, p: usize, t: f64) -> Basis {
    let tt = t.rem_euclid(n as f64);
    let mut i = tt.floor() as usize;
    if i >= n {
        i = 0;
    }
    let u = tt - i as f64;
    let mut knots = [0.0f64; 8];
    for (j, slot) in knots.iter_mut().enumerate().take(2 * p + 1) {
        *slot = j as f64;
    }
    let w = basis_funs(p, p as f64 + u, p, &knots);
    let mut idx = [0usize; 4];
    for (j, slot) in idx.iter_mut().enumerate().take(p + 1) {
        *slot = (i + j) % n;
    }
    Basis { idx, w, len: p + 1 }
}

/// Evaluate a spline at parameter `t` (open clamped: `t` in `[0, 1]`; closed: `t` in
/// `[0, n]`, wrapped).
pub fn spline_eval(control: &[Pt], p: usize, closed: bool, t: f64) -> Pt {
    let n = control.len();
    if n == 0 {
        return Pt::new(0.0, 0.0);
    }
    if !closed && n == 1 {
        return control[0];
    }
    let b = if closed {
        closed_basis_row(n, p, t)
    } else {
        open_basis_row(n, p, t)
    };
    let mut x = 0.0;
    let mut y = 0.0;
    for j in 0..b.len {
        let c = control[b.idx[j]];
        x += b.w[j] * c.x;
        y += b.w[j] * c.y;
    }
    Pt::new(x, y)
}

fn flatten_spline(control: &[Pt], p: usize, closed: bool, sag: f64) -> Sampled {
    let n = control.len();
    if n < 2 {
        return Sampled::from_polyline(control.to_vec(), false);
    }
    let t_end = if closed { n as f64 } else { 1.0 };
    let mut pts = vec![spline_eval(control, p, closed, 0.0)];
    let mut params = vec![0.0];
    let p_end = spline_eval(control, p, closed, t_end);
    flatten_spline_rec(control, p, closed, 0.0, t_end, pts[0], p_end, sag, 0, &mut pts, &mut params);
    // For a closed periodic spline the flattening ends on its start point (parameter `n`
    // maps to parameter `0`); the duplicated final point is kept so `params` stays
    // monotone and the zero-length closing segment is harmless for distances.
    let mut cum = Vec::with_capacity(pts.len());
    let mut acc = 0.0;
    for (i, q) in pts.iter().enumerate() {
        if i > 0 {
            acc += dist(pts[i - 1], *q);
        }
        cum.push(acc);
    }
    Sampled {
        pts,
        closed,
        params,
        cum,
    }
}

#[allow(clippy::too_many_arguments)]
fn flatten_spline_rec(
    control: &[Pt],
    p: usize,
    closed: bool,
    t0: f64,
    t1: f64,
    p0: Pt,
    p1: Pt,
    sag: f64,
    depth: usize,
    pts: &mut Vec<Pt>,
    params: &mut Vec<f64>,
) {
    if pts.len() >= MAX_SAMPLES {
        pts.push(p1);
        params.push(t1);
        return;
    }
    let tm = 0.5 * (t0 + t1);
    let pm = spline_eval(control, p, closed, tm);
    let (_, d, _) = nearest_on_segment(pm, p0, p1);
    if d <= sag || depth >= 18 || (t1 - t0) <= 1e-12 {
        pts.push(p1);
        params.push(t1);
    } else {
        flatten_spline_rec(control, p, closed, t0, tm, p0, pm, sag, depth + 1, pts, params);
        flatten_spline_rec(control, p, closed, tm, t1, pm, p1, sag, depth + 1, pts, params);
    }
}

// ---------------------------------------------------------------------------------------
// Entity JSON parsing (for `check`)
// ---------------------------------------------------------------------------------------

/// Parse a checked entity from JSON. Accepted shapes:
/// * a command object `{"name":"drawing.arc.create","version":1,"args":{...}}`;
/// * a kind-tagged object `{"kind":"arc", ...fields...}` (or `{"kind":"arc","args":{...}}`);
/// * plain command args `{"layer":"0","center_um":[...],...}` — the kind then comes from
///   `model_hint` (the spec's `model` field).
///
/// Returns `(curve, entity_kind, source_description)`.
pub fn parse_entity_json(
    v: &Value,
    model_hint: Option<&str>,
) -> Result<(Curve, &'static str, String), String> {
    let obj = v
        .as_object()
        .ok_or_else(|| "entity must be a JSON object".to_string())?;
    let hint_kind = match model_hint {
        Some(h) => Some(
            canonical_kind(h)
                .ok_or_else(|| format!("unknown model {h:?} (expected line|circle|arc|ellipse|bezier|bspline)"))?,
        ),
        None => None,
    };

    let name_kind = match obj.get("name") {
        Some(Value::String(name)) => Some(
            kind_from_command(name).ok_or_else(|| {
                format!("command {name:?} is not a traceable curve command (drawing.line|circle|arc|ellipse|spline.create)")
            })?,
        ),
        Some(_) => return Err("entity.name must be a string".to_string()),
        None => None,
    };
    let tagged_kind = match obj.get("kind") {
        Some(Value::String(k)) => Some(canonical_kind(k).ok_or_else(|| {
            format!("entity kind {k:?} is not a traceable curve (line|circle|arc|ellipse|spline)")
        })?),
        Some(_) => return Err("entity.kind must be a string".to_string()),
        None => None,
    };

    // Check consistency of the kind sources.
    let mut kind: Option<&'static str> = None;
    for (label, k) in [
        ("entity.kind", tagged_kind),
        ("entity.name", name_kind),
        ("spec.model", hint_kind),
    ] {
        if let Some(k) = k {
            if let Some(prev) = kind {
                if prev != k {
                    return Err(format!(
                        "{label} kind {k:?} does not match {prev:?}"
                    ));
                }
            } else {
                kind = Some(k);
            }
        }
    }
    let Some(kind) = kind else {
        return Err(
            "entity kind is unknown: give spec.model, entity.kind or entity.name".to_string(),
        );
    };

    // Fields live under `args` for command envelopes, otherwise on the object itself.
    let fields: &serde_json::Map<String, Value> = if let Some(args) = obj.get("args") {
        let a = args
            .as_object()
            .ok_or_else(|| "entity.args must be an object".to_string())?;
        if obj.contains_key("name") && obj.contains_key("version") {
            match obj.get("version").and_then(|x| x.as_i64()) {
                Some(1) => {}
                _ => return Err("entity.version must be 1".to_string()),
            }
        }
        a
    } else {
        if obj.contains_key("name") {
            return Err("entity command object needs an args object".to_string());
        }
        obj
    };

    let curve = parse_args_fields(kind, fields)?;
    curve.validate()?;
    Ok((curve, kind, format!("entity kind {kind}")))
}

fn parse_args_fields(kind: &str, f: &serde_json::Map<String, Value>) -> Result<Curve, String> {
    match kind {
        "line" => {
            let a = point(f.get("a_um"), "a_um")?;
            let b = point(f.get("b_um"), "b_um")?;
            Ok(Curve::Line { a, b })
        }
        "circle" => {
            let center = point(f.get("center_um"), "center_um")?;
            let radius = num(f.get("radius_um"), "radius_um")?;
            Ok(Curve::Circle { center, radius })
        }
        "arc" => {
            let center = point(f.get("center_um"), "center_um")?;
            let radius = num(f.get("radius_um"), "radius_um")?;
            let start_mdeg = num(f.get("start_mdeg"), "start_mdeg")?;
            let sweep_mdeg = num(f.get("sweep_mdeg"), "sweep_mdeg")?;
            Ok(Curve::Arc {
                center,
                radius,
                start_mdeg,
                sweep_mdeg,
            })
        }
        "ellipse" => {
            let center = point(f.get("center_um"), "center_um")?;
            let major = num(f.get("major_radius_um"), "major_radius_um")?;
            let minor = num(f.get("minor_radius_um"), "minor_radius_um")?;
            let rotation_mdeg = match f.get("rotation_mdeg") {
                None | Some(Value::Null) => 0.0,
                _ => num(f.get("rotation_mdeg"), "rotation_mdeg")?,
            };
            let start_mdeg = match f.get("start_mdeg") {
                None | Some(Value::Null) => 0.0,
                _ => num(f.get("start_mdeg"), "start_mdeg")?,
            };
            let sweep_mdeg = match f.get("sweep_mdeg") {
                None | Some(Value::Null) => 360_000.0,
                _ => num(f.get("sweep_mdeg"), "sweep_mdeg")?,
            };
            Ok(Curve::Ellipse {
                center,
                major,
                minor,
                rotation_mdeg,
                start_mdeg,
                sweep_mdeg,
            })
        }
        "spline" => {
            let pts_v = f
                .get("control_points_um")
                .ok_or_else(|| "missing control_points_um".to_string())?;
            let arr = pts_v
                .as_array()
                .ok_or_else(|| "control_points_um must be an array of [x, y] points".to_string())?;
            if arr.len() < 2 || arr.len() > MAX_SPLINE_POINTS {
                return Err(format!(
                    "control_points_um must have 2..{MAX_SPLINE_POINTS} points (got {})",
                    arr.len()
                ));
            }
            let mut control = Vec::with_capacity(arr.len());
            for (i, p) in arr.iter().enumerate() {
                control.push(point(Some(p), &format!("control_points_um[{i}]"))?);
            }
            let degree = match f.get("degree") {
                None | Some(Value::Null) => 3u8,
                Some(d) => {
                    let di = d
                        .as_i64()
                        .ok_or_else(|| "degree must be an integer 1..=3".to_string())?;
                    if !(1..=3).contains(&di) {
                        return Err("degree must be 1, 2 or 3".to_string());
                    }
                    di as u8
                }
            };
            let closed = match f.get("closed") {
                None | Some(Value::Null) => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err("closed must be a boolean".to_string()),
            };
            Ok(Curve::Spline {
                control,
                degree,
                closed,
            })
        }
        other => Err(format!("unsupported entity kind {other:?}")),
    }
}

/// Short human description of a curve for notes.
pub fn describe_curve(c: &Curve) -> String {
    match c {
        Curve::Line { a, b } => format!(
            "line ({},{}) -> ({},{}) um",
            fmt_num(a.x), fmt_num(a.y), fmt_num(b.x), fmt_num(b.y)
        ),
        Curve::Circle { center, radius } => format!(
            "circle center ({},{}) um radius {} um",
            fmt_num(center.x), fmt_num(center.y), fmt_num(*radius)
        ),
        Curve::Arc {
            center,
            radius,
            start_mdeg,
            sweep_mdeg,
        } => format!(
            "arc center ({},{}) um radius {} um start {} mdeg sweep {} mdeg",
            fmt_num(center.x), fmt_num(center.y), fmt_num(*radius), fmt_num(*start_mdeg), fmt_num(*sweep_mdeg)
        ),
        Curve::Ellipse {
            center,
            major,
            minor,
            rotation_mdeg,
            start_mdeg,
            sweep_mdeg,
        } => format!(
            "ellipse center ({},{}) um major {} um minor {} um rotation {} mdeg start {} mdeg sweep {} mdeg",
            fmt_num(center.x), fmt_num(center.y), fmt_num(*major), fmt_num(*minor), fmt_num(*rotation_mdeg), fmt_num(*start_mdeg), fmt_num(*sweep_mdeg)
        ),
        Curve::Spline { control, degree, closed } => format!(
            "spline degree {} {} with {} control points",
            degree,
            if *closed { "closed" } else { "open" },
            control.len()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b} (tol {tol})");
    }

    #[test]
    fn cubic_bezier_equals_clamped_degree3_spline() {
        let ctrl = vec![
            Pt::new(0.0, 0.0),
            Pt::new(10.0, 30.0),
            Pt::new(40.0, 30.0),
            Pt::new(50.0, 0.0),
        ];
        for k in 0..=10 {
            let t = k as f64 / 10.0;
            let bez = ctrl[0].scale((1.0 - t).powi(3))
                .add(ctrl[1].scale(3.0 * t * (1.0 - t).powi(2)))
                .add(ctrl[2].scale(3.0 * t * t * (1.0 - t)))
                .add(ctrl[3].scale(t.powi(3)));
            let sp = spline_eval(&ctrl, 3, false, t);
            approx(bez.x, sp.x, 1e-9);
            approx(bez.y, sp.y, 1e-9);
        }
        // clamped knots for 4 control points of degree 3 are [0,0,0,0,1,1,1,1]
        assert_eq!(clamped_knots(4, 3), vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn open_degree1_spline_is_polyline() {
        let ctrl = vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 10.0)];
        let mid = spline_eval(&ctrl, 1, false, 0.25);
        approx(mid.x, 5.0, 1e-9);
        approx(mid.y, 0.0, 1e-9);
        let p = spline_eval(&ctrl, 1, false, 0.75);
        approx(p.x, 10.0, 1e-9);
        approx(p.y, 5.0, 1e-9);
    }

    #[test]
    fn closed_periodic_spline_passes_through_midpoints_of_control_polygon() {
        let ctrl = vec![
            Pt::new(0.0, 0.0),
            Pt::new(20_000.0, 0.0),
            Pt::new(20_000.0, 20_000.0),
            Pt::new(0.0, 20_000.0),
        ];
        // quadratic periodic B-spline: at integer parameters it sits at edge midpoints
        let at0 = spline_eval(&ctrl, 2, true, 0.0);
        approx(at0.x, 10_000.0, 1e-6);
        approx(at0.y, 0.0, 1e-6);
        let at1 = spline_eval(&ctrl, 2, true, 1.0);
        approx(at1.x, 20_000.0, 1e-6);
        approx(at1.y, 10_000.0, 1e-6);
        let wrap = spline_eval(&ctrl, 2, true, 4.0);
        approx(wrap.x, at0.x, 1e-6);
        approx(wrap.y, at0.y, 1e-6);
        let s = Curve::Spline {
            control: ctrl.clone(),
            degree: 2,
            closed: true,
        }
        .sample(50.0);
        assert!(s.closed);
        // closed periodic flattening starts and ends on the same point
        assert!(dist(s.pts[0], *s.pts.last().unwrap()) < 1e-6);
        assert!(s.total_length() > 40_000.0, "len {}", s.total_length());
    }

    #[test]
    fn spline_sampling_respects_sagitta() {
        let ctrl = vec![
            Pt::new(0.0, 0.0),
            Pt::new(30_000.0, 80_000.0),
            Pt::new(90_000.0, 80_000.0),
            Pt::new(120_000.0, 0.0),
        ];
        let coarse = Curve::Spline { control: ctrl.clone(), degree: 3, closed: false }.sample(5000.0);
        let fine = Curve::Spline { control: ctrl, degree: 3, closed: false }.sample(50.0);
        assert!(fine.pts.len() > coarse.pts.len());
        // every midpoint of the coarse flattening lies within sagitta of the fine polyline
        for w in coarse.pts.windows(2) {
            let mid = Pt::new((w[0].x + w[1].x) * 0.5, (w[0].y + w[1].y) * 0.5);
            let d = fine.nearest(mid).dist;
            assert!(d <= 5000.0 + 1e-6, "midpoint deviation {d}");
        }
    }

    #[test]
    fn ellipse_sampling_closed_and_arcs() {
        let full = Curve::Ellipse {
            center: Pt::new(0.0, 0.0),
            major: 30_000.0,
            minor: 15_000.0,
            rotation_mdeg: 0.0,
            start_mdeg: 0.0,
            sweep_mdeg: 360_000.0,
        };
        let s = full.sample(50.0);
        assert!(s.closed);
        assert!(s.pts.len() >= 40);
        let arc = Curve::Ellipse {
            center: Pt::new(0.0, 0.0),
            major: 30_000.0,
            minor: 15_000.0,
            rotation_mdeg: 0.0,
            start_mdeg: 30_000.0,
            sweep_mdeg: 120_000.0,
        };
        let sa = arc.sample(50.0);
        assert!(!sa.closed);
        approx(sa.pts[0].x, 30_000.0 * 30f64.to_radians().cos(), 1e-6);
        approx(sa.pts[0].y, 15_000.0 * 30f64.to_radians().sin(), 1e-6);
        let end_ang = 150f64.to_radians();
        approx(sa.pts.last().unwrap().x, 30_000.0 * end_ang.cos(), 1e-6);
        approx(sa.pts.last().unwrap().y, 15_000.0 * end_ang.sin(), 1e-6);
    }

    #[test]
    fn arc_distance_clamps_to_endpoints_outside_sweep() {
        let arc = Curve::Arc {
            center: Pt::new(0.0, 0.0),
            radius: 1000.0,
            start_mdeg: 0.0,
            sweep_mdeg: 90_000.0,
        };
        let s = arc.sample(10.0);
        approx(arc.distance_paper(Pt::new(1000.0, 0.0), &s), 0.0, 1e-6);
        approx(arc.distance_paper(Pt::new(0.0, 1500.0), &s), 500.0, 1e-6);
        // outside the sweep: nearest point is the endpoint (0, 1000)
        let d = arc.distance_paper(Pt::new(-300.0, 1000.0), &s);
        approx(d, 300.0, 1e-6);
    }

    #[test]
    fn quantize_wraps_and_canonicalises() {
        let e = Curve::Ellipse {
            center: Pt::new(10.4, -3.6),
            major: 20_000.4,
            minor: 10_000.2,
            rotation_mdeg: 200_000.0,
            start_mdeg: 10_000.0,
            sweep_mdeg: 360_000.0,
        };
        let q = e.quantize();
        match q {
            Curve::Ellipse { rotation_mdeg, start_mdeg, sweep_mdeg, .. } => {
                assert_eq!(rotation_mdeg, 20_000.0);
                assert_eq!(start_mdeg, 0.0);
                assert_eq!(sweep_mdeg, 360_000.0);
            }
            _ => panic!(),
        }
        // rotating by 180 and shifting start by 180 is the same arc
        let a = Curve::Ellipse {
            center: Pt::new(0.0, 0.0),
            major: 20_000.0,
            minor: 10_000.0,
            rotation_mdeg: 200_000.0,
            start_mdeg: 10_000.0,
            sweep_mdeg: 100_000.0,
        };
        let qa = a.quantize();
        let sa = a.sample(20.0);
        let sq = qa.sample(20.0);
        for (p, r) in sa.pts.iter().zip(sq.pts.iter()) {
            assert!((p.x - r.x).abs() < 1e-3 && (p.y - r.y).abs() < 1e-3);
        }
    }

    #[test]
    fn parse_entity_shapes_and_errors() {
        let v = json!({"name": "drawing.arc.create", "version": 1, "args": {"layer":"0","center_um":[1000,2000],"radius_um":5000,"start_mdeg":0,"sweep_mdeg":90000}});
        let (c, kind, _) = parse_entity_json(&v, None).unwrap();
        assert_eq!(kind, "arc");
        assert!(matches!(c, Curve::Arc { .. }));
        let v = json!({"kind":"circle","center_um":[0,0],"radius_um":100});
        let (_, kind, _) = parse_entity_json(&v, Some("circle")).unwrap();
        assert_eq!(kind, "circle");
        // mismatch
        assert!(parse_entity_json(&v, Some("arc")).is_err());
        // plain args with hint
        let v = json!({"a_um":[0,0],"b_um":[100,0]});
        assert!(parse_entity_json(&v, None).is_err());
        let (_, kind, _) = parse_entity_json(&v, Some("line")).unwrap();
        assert_eq!(kind, "line");
        // ellipse defaults
        let v = json!({"center_um":[0,0],"major_radius_um":200,"minor_radius_um":100});
        let (c, _, _) = parse_entity_json(&v, Some("ellipse")).unwrap();
        assert!(matches!(c, Curve::Ellipse { sweep_mdeg, start_mdeg, .. } if sweep_mdeg == 360000.0 && start_mdeg == 0.0));
        // invalid arc sweep
        let v = json!({"center_um":[0,0],"radius_um":100,"start_mdeg":0,"sweep_mdeg":360000});
        assert!(parse_entity_json(&v, Some("arc")).is_err());
        // ellipse minor > major refused
        let v = json!({"center_um":[0,0],"major_radius_um":100,"minor_radius_um":200});
        assert!(parse_entity_json(&v, Some("ellipse")).is_err());
        // spline degree > n-1 refused
        let v = json!({"control_points_um":[[0,0],[10,0],[20,0]],"degree":3});
        assert!(parse_entity_json(&v, Some("spline")).is_err());
        let v = json!({"control_points_um":[[0,0],[10,0],[20,10]],"degree":2,"closed":false});
        let (c, kind, _) = parse_entity_json(&v, Some("bspline")).unwrap();
        assert_eq!(kind, "spline");
        assert!(matches!(c, Curve::Spline { degree: 2, closed: false, .. }));
    }

    #[test]
    fn command_args_have_the_contract_fields() {
        let c = Curve::Ellipse {
            center: Pt::new(1000.4, 2000.6),
            major: 5000.0,
            minor: 3000.0,
            rotation_mdeg: 30_000.0,
            start_mdeg: 10_000.0,
            sweep_mdeg: 120_000.0,
        };
        let a = c.command_args("walls");
        assert_eq!(a["layer"], "walls");
        assert_eq!(a["center_um"], json!([1000, 2001]));
        assert_eq!(a["major_radius_um"], 5000);
        assert_eq!(a["minor_radius_um"], 3000);
        assert_eq!(a["rotation_mdeg"], 30000);
        assert_eq!(a["start_mdeg"], 10000);
        assert_eq!(a["sweep_mdeg"], 120000);
        let s = Curve::Spline {
            control: vec![Pt::new(0.0, 0.0), Pt::new(1.2, 0.4), Pt::new(2.6, 0.4), Pt::new(3.5, 0.0)],
            degree: 3,
            closed: false,
        };
        let a = s.command_args("0");
        assert_eq!(a["degree"], 3);
        assert_eq!(a["closed"], false);
        assert_eq!(a["control_points_um"], json!([[0, 0], [1, 0], [3, 0], [4, 0]]));
    }
}
