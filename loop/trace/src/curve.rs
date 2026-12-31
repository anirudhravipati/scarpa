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
use crate::geom::{
    dist, nearest_on_segment, point_segment_distance, wrap_mdeg_i64, PolylineIndex, Pt, Sampled,
};

pub const COORD_LIMIT_UM: f64 = 1e15;
/// Upper bound on angles (millidegrees) accepted in specs and entities. Angles are
/// validated against this bound before any trigonometry so huge values cannot degrade
/// precision silently.
pub const ANGLE_LIMIT_MDEG: f64 = 1e9;
pub const MAX_SPLINE_POINTS: usize = 1024;
/// Hard cap on chords produced by a single flattening. A curve that would need more chords
/// to meet the requested sagitta is refused with a typed error (`flatten_tolerance_exceeded`),
/// never silently flattened beyond the tolerance.
pub const MAX_FLATTEN_SEGMENTS: usize = 65_536;
/// Hard cap on Bézier subdivision depth for spline flattening (a chord accepted at any
/// depth has a proven sagitta ≤ requested tolerance; the cap only bounds work).
const MAX_FLATTEN_DEPTH: usize = 64;
/// Maximum control points accepted for a `bspline` fit seed: the dense least-squares and
/// geometric stages stay bounded. `check` still evaluates spline entities up to
/// [`MAX_SPLINE_POINTS`] control points.
pub const MAX_FIT_SPLINE_CONTROL_POINTS: usize = 64;

/// Typed flattening refusal. A curve is never flattened with a silent tolerance overrun:
/// either every emitted chord's sagitta is bounded by the requested tolerance (proved
/// analytically for circles/arcs/ellipses and by the Bézier convex-hull bound for splines)
/// or flattening returns this error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlattenError {
    /// Typed result reason (`flatten_tolerance_exceeded` or, defensively, `invalid_curve`).
    pub reason: &'static str,
    pub message: String,
}

impl FlattenError {
    pub fn tolerance(message: String) -> Self {
        Self {
            reason: "flatten_tolerance_exceeded",
            message,
        }
    }
    pub fn invalid(message: String) -> Self {
        Self {
            reason: "invalid_curve",
            message,
        }
    }
}

impl std::fmt::Display for FlattenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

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
        let chk_angle = |v: f64, what: &str| -> Result<(), String> {
            if !v.is_finite() {
                return Err(format!("{what} is not finite"));
            }
            if v.abs() > ANGLE_LIMIT_MDEG {
                return Err(format!(
                    "{what} exceeds the angle domain (+-{} mdeg)",
                    fmt_num(ANGLE_LIMIT_MDEG)
                ));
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
                chk_angle(*start_mdeg, "arc start_mdeg")?;
                chk_angle(*sweep_mdeg, "arc sweep_mdeg")?;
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
                chk_angle(*rotation_mdeg, "ellipse rotation_mdeg")?;
                chk_angle(*start_mdeg, "ellipse start_mdeg")?;
                chk_angle(*sweep_mdeg, "ellipse sweep_mdeg")?;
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

    /// Flatten the curve in paper space so that **every** emitted chord's sagitta is at
    /// most `sagitta_um`, or refuse with a typed [`FlattenError`] (`flatten_tolerance_exceeded`)
    /// when the chord/depth budget cannot achieve the requested tolerance. Nothing is ever
    /// flattened with a silent tolerance overrun.
    ///
    /// * line — exact (two points).
    /// * circle / arc — chord angle `Δ = 2·acos(1 − sag/r)` (capped at π/2 when `sag ≥ r`);
    ///   a chord subtending `Δ` has sagitta `r(1 − cos(Δ/2)) ≤ sag`.
    /// * ellipse — parametric step `h = sqrt(8·sag/a)` (`|E''| ≤ a`, so the deviation of the
    ///   chord from the curve over a parameter interval `h` is at most `(1/8)·h²·a = sag`).
    /// * spline — each knot span is converted exactly to a Bézier piece (Boehm knot
    ///   insertion) and subdivided with de Casteljau until every Bézier control point lies
    ///   within `sag` of the chord segment. Since the curve lies in the convex hull of its
    ///   Bézier control points and distance to the chord segment is convex, every curve
    ///   point of the accepted chord is then within `sag` of the chord (rigorous bound).
    ///
    /// Closed curves carry `closed = true` and their closing edge is the final curve step
    /// (circle, full ellipse) or a zero-length edge back to the start (periodic spline,
    /// whose flattening naturally ends on its start point). No endpoint is ever overwritten
    /// to force closure, so no shortcut chord is introduced.
    pub fn flatten(&self, sagitta_um: f64) -> Result<Sampled, FlattenError> {
        if !(sagitta_um.is_finite() && sagitta_um > 0.0) {
            return Err(FlattenError::invalid(format!(
                "invalid_curve: sagitta_um must be a positive finite number (got {sagitta_um})"
            )));
        }
        let sag = sagitta_um;
        match self {
            Curve::Line { a, b } => Ok(Sampled::from_polyline(vec![*a, *b], false)),
            Curve::Circle { center, radius } => {
                if !(radius.is_finite() && *radius > 0.0) {
                    return Err(FlattenError::invalid(
                        "invalid_curve: circle radius must be positive and finite".to_string(),
                    ));
                }
                let r = *radius;
                let step = if sag >= r {
                    std::f64::consts::FRAC_PI_2
                } else {
                    2.0 * (1.0 - sag / r).acos()
                };
                let what = format!("circle radius {} um", fmt_num(r));
                let n = analytic_chord_count(&what, std::f64::consts::TAU, step, 8, sag)?;
                let pts = (0..n)
                    .map(|i| {
                        let t = std::f64::consts::TAU * i as f64 / n as f64;
                        Pt::new(center.x + r * t.cos(), center.y + r * t.sin())
                    })
                    .collect();
                Ok(Sampled::from_polyline(pts, true))
            }
            Curve::Arc {
                center,
                radius,
                start_mdeg,
                sweep_mdeg,
            } => {
                if !(radius.is_finite() && *radius > 0.0)
                    || !start_mdeg.is_finite()
                    || !sweep_mdeg.is_finite()
                {
                    return Err(FlattenError::invalid(
                        "invalid_curve: arc radius and angles must be finite with a positive radius"
                            .to_string(),
                    ));
                }
                let r = *radius;
                let step = if sag >= r {
                    std::f64::consts::FRAC_PI_2
                } else {
                    2.0 * (1.0 - sag / r).acos()
                };
                let sweep_rad = sweep_mdeg * std::f64::consts::PI / 180_000.0;
                let what = format!("arc radius {} um sweep {} mdeg", fmt_num(r), fmt_num(*sweep_mdeg));
                let n = analytic_chord_count(&what, sweep_rad.abs(), step, 2, sag)?;
                let start_rad = start_mdeg * std::f64::consts::PI / 180_000.0;
                let pts = (0..=n)
                    .map(|i| {
                        let t = start_rad + sweep_rad * i as f64 / n as f64;
                        Pt::new(center.x + r * t.cos(), center.y + r * t.sin())
                    })
                    .collect();
                Ok(Sampled::from_polyline(pts, false))
            }
            Curve::Ellipse {
                center,
                major,
                minor,
                rotation_mdeg,
                start_mdeg,
                sweep_mdeg,
            } => {
                if !(major.is_finite()
                    && minor.is_finite()
                    && *major > 0.0
                    && *minor > 0.0
                    && *minor <= *major)
                    || !rotation_mdeg.is_finite()
                    || !start_mdeg.is_finite()
                    || !sweep_mdeg.is_finite()
                {
                    return Err(FlattenError::invalid(
                        "invalid_curve: ellipse radii and angles must be finite with 0 < minor <= major"
                            .to_string(),
                    ));
                }
                let a = *major;
                let b = *minor;
                // |E''(t)| <= a on the ellipse, so the chord over a parameter interval of
                // length h deviates from the curve by at most (1/8) h^2 a. With
                // h = sqrt(8 sag / a) this is at most sag (sag >= a uses h = pi/2, where the
                // bound is 0.308 a <= sag).
                let max_step = if sag >= a {
                    std::f64::consts::FRAC_PI_2
                } else {
                    (8.0 * sag / a).sqrt()
                };
                let full = sweep_mdeg.abs() >= 360_000.0 - 1e-9;
                let sweep_rad = if full {
                    if *sweep_mdeg < 0.0 {
                        -std::f64::consts::TAU
                    } else {
                        std::f64::consts::TAU
                    }
                } else {
                    sweep_mdeg * std::f64::consts::PI / 180_000.0
                };
                let what = format!(
                    "ellipse major {} um minor {} um sweep {} mdeg",
                    fmt_num(a), fmt_num(b), fmt_num(*sweep_mdeg)
                );
                let n = analytic_chord_count(&what, sweep_rad.abs(), max_step, if full { 8 } else { 2 }, sag)?;
                let start_rad = start_mdeg * std::f64::consts::PI / 180_000.0;
                let rot = rotation_mdeg * std::f64::consts::PI / 180_000.0;
                let (sr, cr) = rot.sin_cos();
                // For a full ellipse the closing edge is the analytic step from the last
                // sample back to the first; the start point is not repeated in `pts`.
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
                Ok(Sampled::from_polyline(pts, full))
            }
            Curve::Spline {
                control,
                degree,
                closed,
            } => flatten_spline(control, *degree as usize, *closed, sag),
        }
    }

    /// Flatten and map to pixel space in one step (convenience; `check`/`fit` reuse the
    /// paper flattening and map it with [`map_sampled_to_px`] instead of sampling twice).
    pub fn sample_px(
        &self,
        sagitta_um: f64,
        calib: &crate::calib::Calibration,
    ) -> Result<Sampled, FlattenError> {
        let paper = self.flatten(sagitta_um)?;
        Ok(map_sampled_to_px(&paper, calib))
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

    /// Same as [`Curve::distance_paper`] but uses the segment index (`index` built from
    /// `sampled`) for the flattened ellipse/spline distance instead of a linear scan.
    pub fn distance_paper_indexed(&self, p: Pt, sampled: &Sampled, index: &PolylineIndex) -> f64 {
        match self {
            Curve::Ellipse { .. } | Curve::Spline { .. } => index.nearest(sampled, p).dist,
            _ => self.distance_paper(p, sampled),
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

/// Chord count for an analytic curve: `ceil(sweep / step)` (at least `min_chords`), refused
/// with `flatten_tolerance_exceeded` when it exceeds [`MAX_FLATTEN_SEGMENTS`].
fn analytic_chord_count(
    what: &str,
    sweep_rad: f64,
    step_rad: f64,
    min_chords: usize,
    sag: f64,
) -> Result<usize, FlattenError> {
    let ratio = (sweep_rad / step_rad).ceil();
    let n_f = ratio.max(min_chords as f64);
    if !n_f.is_finite() || n_f > MAX_FLATTEN_SEGMENTS as f64 {
        return Err(FlattenError::tolerance(format!(
            "flatten_tolerance_exceeded: {what} needs {:.0} chords for sagitta_um {} (limit {} chords); increase options.sagitta_um",
            n_f,
            fmt_num(sag),
            MAX_FLATTEN_SEGMENTS
        )));
    }
    Ok(n_f as usize)
}

/// Map a paper-space flattening to pixel space through the calibration, recomputing the
/// cumulative lengths in pixels (arc fractions, coverage sampling and whiskers are all
/// measured in pixels). The paper flattening is not recomputed.
pub fn map_sampled_to_px(paper: &Sampled, calib: &crate::calib::Calibration) -> Sampled {
    let pts: Vec<Pt> = paper.pts.iter().map(|p| calib.paper_to_px(*p)).collect();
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
        params: paper.params.clone(),
        cum,
    }
}

/// Insert knot `t` into a B-spline control polygon and knot vector (Boehm's algorithm).
/// The curve is unchanged by the insertion. Returns `false` when `t` is outside the
/// spline's valid span range or the inputs are malformed.
fn insert_knot(ctrl: &mut Vec<Pt>, knots: &mut Vec<f64>, p: usize, t: f64) -> bool {
    let n = ctrl.len();
    if p == 0 || n < p + 1 || knots.len() != n + p + 1 {
        return false;
    }
    // Span k with knots[k] <= t < knots[k+1]. For t equal to the upper domain endpoint
    // knots[n] the span index can exceed n-1 (up to the last knot equal to t); the Boehm
    // coefficients for indices >= n then have alpha = 0 and simply copy the last control.
    let mut span = None;
    for k in p..knots.len() - 1 {
        if knots[k] <= t && t < knots[k + 1] {
            span = Some(k);
            break;
        }
    }
    let Some(k) = span else {
        return false;
    };
    let mut new_ctrl = Vec::with_capacity(n + 1);
    for i in 0..=n {
        if i <= k.saturating_sub(p) {
            new_ctrl.push(ctrl[i]);
        } else if i >= k + 1 {
            new_ctrl.push(ctrl[i - 1]);
        } else {
            let alpha = if i >= n {
                0.0
            } else {
                let denom = knots[i + p] - knots[i];
                if denom.abs() < 1e-300 {
                    0.0
                } else {
                    (t - knots[i]) / denom
                }
            };
            let ci = if i < n { ctrl[i] } else { ctrl[n - 1] };
            new_ctrl.push(Pt::new(
                alpha * ci.x + (1.0 - alpha) * ctrl[i - 1].x,
                alpha * ci.y + (1.0 - alpha) * ctrl[i - 1].y,
            ));
        }
    }
    knots.insert(k + 1, t);
    *ctrl = new_ctrl;
    true
}

/// Exact Bézier pieces of an open clamped uniform B-spline: every interior knot is raised
/// to multiplicity `p` by knot insertion, which splits the control polygon into
/// `n - p` Bézier pieces of `p + 1` control points each. Piece `j` covers the parameter
/// interval `[j/(n-p), (j+1)/(n-p)]`.
fn open_clamped_bezier_pieces(ctrl: &[Pt], p: usize) -> Option<Vec<Vec<Pt>>> {
    let n = ctrl.len();
    if p == 0 || p > 3 || n < p + 1 {
        return None;
    }
    let mut c = ctrl.to_vec();
    let mut knots = clamped_knots(n, p);
    let interior: Vec<f64> = (p + 1..n).map(|i| knots[i]).collect();
    for t in interior {
        // Interior knots are simple in the clamped uniform vector; raise to multiplicity p
        // (p == 1 needs no insertion: simple interior knots already delimit linear pieces).
        for _ in 1..p {
            if !insert_knot(&mut c, &mut knots, p, t) {
                return None;
            }
        }
    }
    let pieces = n - p;
    // After refinement every interior knot has multiplicity p; the non-empty spans are
    // exactly p*(n-p)+1 control points grouped into pieces sharing endpoints.
    if c.len() != pieces * p + 1 {
        return None;
    }
    let mut out = Vec::with_capacity(pieces);
    for j in 0..pieces {
        out.push(c[j * p..=j * p + p].to_vec());
    }
    Some(out)
}

/// Exact Bézier piece of the closed periodic uniform B-spline segment on parameter
/// interval `[seg, seg+1]`: the local window of `p+1` control points (wrapping) with
/// uniform knots `0..=2p+1` is refined at the single interior span `[p, p+1]` by knot
/// insertion until both boundary knots have multiplicity `p`.
fn closed_periodic_bezier_piece(ctrl: &[Pt], p: usize, seg: usize) -> Option<Vec<Pt>> {
    let n = ctrl.len();
    if p == 0 || p > 3 || n < p + 1 || seg >= n {
        return None;
    }
    let mut c: Vec<Pt> = (0..=p).map(|j| ctrl[(seg + j) % n]).collect();
    let mut knots: Vec<f64> = (0..=(2 * p + 1)).map(|k| k as f64).collect();
    for _ in 1..p {
        if !insert_knot(&mut c, &mut knots, p, p as f64) {
            return None;
        }
    }
    for _ in 1..p {
        if !insert_knot(&mut c, &mut knots, p, (p + 1) as f64) {
            return None;
        }
    }
    let mut span = None;
    for k in p..c.len() {
        if knots[k] == p as f64 && knots[k + 1] == (p + 1) as f64 {
            span = Some(k);
            break;
        }
    }
    let k = span?;
    Some(c[k - p..=k].to_vec())
}

/// Split a Bézier control polygon at its midpoint with de Casteljau's algorithm.
fn split_bezier(q: &[Pt], p: usize) -> (Vec<Pt>, Vec<Pt>) {
    let mut left = vec![q[0]; p + 1];
    let mut right = vec![q[p]; p + 1];
    let mut tmp: Vec<Pt> = q.to_vec();
    for r in 1..=p {
        for i in 0..=(p - r) {
            tmp[i] = Pt::new(0.5 * (tmp[i].x + tmp[i + 1].x), 0.5 * (tmp[i].y + tmp[i + 1].y));
        }
        left[r] = tmp[0];
        right[p - r] = tmp[p - r];
    }
    (left, right)
}

/// Rigorous flatness test: all interior Bézier control points within `sag` of the chord
/// segment `q[0]–q[p]`. Because the curve lies in the convex hull of `q` and distance to
/// the (convex) chord segment is convex, every point of the curve is then within `sag`
/// of the chord. Accepted chords consume one unit of `budget`; exceeding the budget or the
/// depth guard returns `flatten_tolerance_exceeded` instead of accepting a coarse chord.
#[allow(clippy::too_many_arguments)]
fn flatten_bezier_piece(
    q: &[Pt],
    p: usize,
    sag: f64,
    depth: usize,
    t0: f64,
    t1: f64,
    pts: &mut Vec<Pt>,
    params: &mut Vec<f64>,
    budget: &mut usize,
) -> Result<(), FlattenError> {
    let mut dev = 0.0f64;
    for qi in q.iter().take(p).skip(1) {
        let d = point_segment_distance(*qi, q[0], q[p]);
        if d > dev {
            dev = d;
        }
    }
    if dev <= sag {
        if *budget == 0 {
            return Err(FlattenError::tolerance(format!(
                "flatten_tolerance_exceeded: sagitta_um {} not achievable within {} chords (limit {} chords); increase options.sagitta_um",
                fmt_num(sag),
                MAX_FLATTEN_SEGMENTS,
                MAX_FLATTEN_SEGMENTS
            )));
        }
        *budget -= 1;
        pts.push(q[p]);
        params.push(t1);
        return Ok(());
    }
    if depth >= MAX_FLATTEN_DEPTH {
        return Err(FlattenError::tolerance(format!(
            "flatten_tolerance_exceeded: sagitta_um {} not achievable within subdivision depth {} (limit {} chords); increase options.sagitta_um",
            fmt_num(sag),
            MAX_FLATTEN_DEPTH,
            MAX_FLATTEN_SEGMENTS
        )));
    }
    let (l, r) = split_bezier(q, p);
    let tm = 0.5 * (t0 + t1);
    flatten_bezier_piece(&l, p, sag, depth + 1, t0, tm, pts, params, budget)?;
    flatten_bezier_piece(&r, p, sag, depth + 1, tm, t1, pts, params, budget)?;
    Ok(())
}

/// Flatten a spline (clamped open or periodic closed, degree 1..3) with a proved sagitta
/// bound per chord; refuses with `flatten_tolerance_exceeded` when the chord budget cannot
/// achieve `sag`. Closed periodic splines naturally end on their start point (parameter
/// `n`); the endpoint is never overwritten, so no closing shortcut chord is ever added.
fn flatten_spline(control: &[Pt], p: usize, closed: bool, sag: f64) -> Result<Sampled, FlattenError> {
    let n = control.len();
    if p == 0 || p > 3 || n < 2 || n < p + 1 {
        return Err(FlattenError::invalid(format!(
            "invalid_curve: cannot flatten spline with degree {p} and {n} control points"
        )));
    }
    let pieces: Vec<Vec<Pt>> = if closed {
        let mut v = Vec::with_capacity(n);
        for seg in 0..n {
            match closed_periodic_bezier_piece(control, p, seg) {
                Some(piece) => v.push(piece),
                None => {
                    return Err(FlattenError::invalid(
                        "invalid_curve: closed spline could not be converted to Bezier pieces"
                            .to_string(),
                    ))
                }
            }
        }
        v
    } else {
        match open_clamped_bezier_pieces(control, p) {
            Some(v) => v,
            None => {
                return Err(FlattenError::invalid(
                    "invalid_curve: spline could not be converted to Bezier pieces".to_string(),
                ))
            }
        }
    };
    // Native parameter intervals: [0, n] for closed periodic segments; [0, 1] split evenly
    // across the n - p spans of the clamped open spline.
    let intervals: Vec<(f64, f64)> = if closed {
        (0..n).map(|i| (i as f64, (i + 1) as f64)).collect()
    } else {
        let m = (n - p) as f64;
        (0..n - p).map(|j| (j as f64 / m, (j + 1) as f64 / m)).collect()
    };
    let mut pts: Vec<Pt> = Vec::new();
    let mut params: Vec<f64> = Vec::new();
    pts.push(pieces[0][0]);
    params.push(0.0);
    let mut budget = MAX_FLATTEN_SEGMENTS;
    for (piece, &(t0, t1)) in pieces.iter().zip(intervals.iter()) {
        flatten_bezier_piece(piece, p, sag, 0, t0, t1, &mut pts, &mut params, &mut budget)?;
    }
    let mut cum = Vec::with_capacity(pts.len());
    let mut acc = 0.0;
    for (i, q) in pts.iter().enumerate() {
        if i > 0 {
            acc += dist(pts[i - 1], *q);
        }
        cum.push(acc);
    }
    Ok(Sampled {
        pts,
        closed,
        params,
        cum,
    })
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
        if obj.contains_key("name") {
            // A named command object must declare `version: 1` explicitly.
            match obj.get("version").and_then(|x| x.as_i64()) {
                Some(1) => {}
                _ => {
                    return Err(
                        "entity.version must be 1 (required for a named command object)".to_string(),
                    )
                }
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

    fn flatten_ok(c: &Curve, sag: f64) -> Sampled {
        c.flatten(sag).expect("flattening should succeed")
    }

    /// Evaluate a Bézier control polygon at `u` with de Casteljau's algorithm.
    fn bez_eval(q: &[Pt], u: f64) -> Pt {
        let p = q.len() - 1;
        let mut tmp = q.to_vec();
        for r in 1..=p {
            for i in 0..=(p - r) {
                tmp[i] = Pt::new(
                    tmp[i].x * (1.0 - u) + tmp[i + 1].x * u,
                    tmp[i].y * (1.0 - u) + tmp[i + 1].y * u,
                );
            }
        }
        tmp[0]
    }

    /// Max distance of dense true-curve points (over a chord's parameter interval) to the
    /// chord segment.
    fn max_chord_dev(a: Pt, b: Pt, dense: &[Pt]) -> f64 {
        dense
            .iter()
            .map(|q| point_segment_distance(*q, a, b))
            .fold(0.0f64, f64::max)
    }

    fn circle_point(c: Pt, r: f64, t: f64) -> Pt {
        Pt::new(c.x + r * t.cos(), c.y + r * t.sin())
    }

    fn ellipse_point(c: Pt, a: f64, b: f64, rot_rad: f64, t: f64) -> Pt {
        let (st, ct) = t.sin_cos();
        let (sr, cr) = rot_rad.sin_cos();
        Pt::new(c.x + cr * a * ct - sr * b * st, c.y + sr * a * ct + cr * b * st)
    }

    /// Check the sagitta bound chord by chord for an analytic arc-like curve whose
    /// flattened vertices sit at `t = start + sweep * i / n` (closed: n chords wrapping).
    fn assert_analytic_bound(s: &Sampled, n: usize, start: f64, sweep: f64, sag: f64, f: impl Fn(f64) -> Pt) {
        for i in 0..n {
            let t0 = start + sweep * i as f64 / n as f64;
            let t1 = start + sweep * (i + 1) as f64 / n as f64;
            let a = s.pts[i];
            let b = if i + 1 < s.pts.len() { s.pts[i + 1] } else { s.pts[0] };
            let dense: Vec<Pt> = (0..=24).map(|k| f(t0 + (t1 - t0) * k as f64 / 24.0)).collect();
            let dev = max_chord_dev(a, b, &dense);
            assert!(
                dev <= sag * (1.0 + 1e-9) + 1e-7,
                "chord {i}: deviation {dev} um exceeds sagitta {sag} um"
            );
        }
    }

    /// Check the sagitta bound chord by chord for splines using the native parameters
    /// recorded on the flattened vertices. The zero-length closing segment of a closed
    /// periodic spline covers no parameter interval and is checked to be zero-length.
    fn assert_spline_bound(c: &Curve, s: &Sampled, sag: f64) {
        let Curve::Spline { control, degree, closed } = c else { panic!("spline expected") };
        let p = *degree as usize;
        let n = control.len();
        let segs = s.segment_count();
        assert_eq!(s.params.len(), s.pts.len());
        for i in 0..segs {
            let (a, b) = s.segment(i);
            let t0 = s.params[i];
            let t1 = if i + 1 < s.params.len() {
                s.params[i + 1]
            } else if *closed {
                n as f64
            } else {
                1.0
            };
            if dist(a, b) == 0.0 {
                assert!(*closed && i + 1 == segs, "zero-length chord {i} in a non-closed position");
                continue;
            }
            assert!(t1 > t0, "params must increase along chords: chord {i} [{t0}, {t1}]");
            let dense: Vec<Pt> = (0..=24)
                .map(|k| spline_eval(control, p, *closed, t0 + (t1 - t0) * k as f64 / 24.0))
                .collect();
            let dev = max_chord_dev(a, b, &dense);
            assert!(
                dev <= sag * (1.0 + 1e-9) + 1e-6,
                "chord {i} [{t0}, {t1}]: deviation {dev} um exceeds sagitta {sag} um"
            );
        }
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
        let c = Curve::Spline {
            control: ctrl.clone(),
            degree: 2,
            closed: true,
        };
        let s = flatten_ok(&c, 50.0);
        assert!(s.closed);
        // closed periodic flattening naturally starts and ends on the same point
        assert!(dist(s.pts[0], *s.pts.last().unwrap()) < 1e-6);
        assert!(s.total_length() > 40_000.0, "len {}", s.total_length());
        assert_spline_bound(&c, &s, 50.0);
    }

    #[test]
    fn spline_sagitta_bound_holds_for_high_curvature_curves() {
        // Strongly curved open cubic with uneven control spacing.
        let open_ctrl = vec![
            Pt::new(0.0, 0.0),
            Pt::new(30_000.0, 80_000.0),
            Pt::new(90_000.0, 80_000.0),
            Pt::new(120_000.0, 0.0),
        ];
        let open = Curve::Spline { control: open_ctrl.clone(), degree: 3, closed: false };
        for sag in [5000.0, 500.0, 50.0, 5.0, 0.5] {
            let s = flatten_ok(&open, sag);
            assert_spline_bound(&open, &s, sag);
            // every vertex must lie on the true curve at its recorded parameter
            for (q, &t) in s.pts.iter().zip(s.params.iter()) {
                let truth = spline_eval(&open_ctrl, 3, false, t);
                approx(q.x, truth.x, 1e-6);
                approx(q.y, truth.y, 1e-6);
            }
            assert_eq!(s.params.first().copied(), Some(0.0));
            assert_eq!(s.params.last().copied(), Some(1.0));
        }
        // Tighter sagitta gives more chords.
        assert!(flatten_ok(&open, 5.0).pts.len() > flatten_ok(&open, 500.0).pts.len());

        // High-curvature closed cubic: a small loop with cusps and varying control distances.
        let closed_ctrl = vec![
            Pt::new(0.0, 0.0),
            Pt::new(60_000.0, 5_000.0),
            Pt::new(-20_000.0, 40_000.0),
            Pt::new(40_000.0, 2_000.0),
            Pt::new(10_000.0, 55_000.0),
        ];
        let closed = Curve::Spline { control: closed_ctrl.clone(), degree: 3, closed: true };
        for sag in [200.0, 50.0, 2.0] {
            let s = flatten_ok(&closed, sag);
            assert!(s.closed);
            assert_spline_bound(&closed, &s, sag);
            // dense true-curve samples lie within `sag` of the flattened polygon (periodic
            // locus agreement + tolerance), including near the wrap point.
            for k in 0..=500 {
                let t = 5.0 * k as f64 / 500.0;
                let q = spline_eval(&closed_ctrl, 3, true, t);
                let d = s.nearest(q).dist;
                assert!(d <= sag * (1.0 + 1e-9) + 1e-6, "t={t}: nearest flattened vertex distance {d} > {sag}");
            }
        }
        // Degree-2 closed and degree-1 open/closed.
        let d2 = Curve::Spline {
            control: vec![
                Pt::new(0.0, 0.0),
                Pt::new(22_000.0, 2_000.0),
                Pt::new(5_000.0, 18_000.0),
                Pt::new(-8_000.0, 9_000.0),
            ],
            degree: 2,
            closed: true,
        };
        let s = flatten_ok(&d2, 10.0);
        assert_spline_bound(&d2, &s, 10.0);
        let d1 = Curve::Spline {
            control: vec![Pt::new(0.0, 0.0), Pt::new(10_000.0, 0.0), Pt::new(10_000.0, 10_000.0)],
            degree: 1,
            closed: false,
        };
        let s1 = flatten_ok(&d1, 50.0);
        // degree 1 is exact: the control polygon itself, 3 points / 2 chords
        assert_eq!(s1.pts.len(), 3);
        assert_eq!(s1.pts[1], Pt::new(10_000.0, 0.0));
        assert_eq!(s1.params, vec![0.0, 0.5, 1.0]);
        assert_spline_bound(&d1, &s1, 50.0);
        let d1c = Curve::Spline {
            control: vec![Pt::new(0.0, 0.0), Pt::new(10_000.0, 0.0), Pt::new(5_000.0, 8_000.0)],
            degree: 1,
            closed: true,
        };
        let s1c = flatten_ok(&d1c, 50.0);
        assert_eq!(s1c.pts.len(), 4);
        assert!(dist(s1c.pts[0], *s1c.pts.last().unwrap()) < 1e-9);
        assert_spline_bound(&d1c, &s1c, 50.0);
    }

    #[test]
    fn analytic_curves_satisfy_the_declared_sagitta_bound() {
        // Circle r = 24 mm, arc r = 28 mm, rotated full ellipse 32/17 mm, elliptical arc.
        for sag in [500.0, 50.0, 5.0, 0.5] {
            let c = Pt::new(1000.0, 2000.0);
            let r = 24_000.0;
            let circle = Curve::Circle { center: c, radius: r };
            let s = flatten_ok(&circle, sag);
            assert!(s.closed);
            let n = s.pts.len();
            assert!(n >= 8);
            // respect the same rounding the implementation uses: reconstruct n from length
            let n_actual = s.pts.len();
            let _ = n;
            assert_analytic_bound(&s, n_actual, 0.0, std::f64::consts::TAU, sag, |t| circle_point(c, r, t));

            let arc = Curve::Arc { center: c, radius: 28_000.0, start_mdeg: 30_000.0, sweep_mdeg: 110_000.0 };
            let sa = flatten_ok(&arc, sag);
            assert!(!sa.closed);
            let n_arc = sa.pts.len() - 1;
            let start = 30_000.0 * std::f64::consts::PI / 180_000.0;
            let sweep = 110_000.0 * std::f64::consts::PI / 180_000.0;
            assert_analytic_bound(&sa, n_arc, start, sweep, sag, |t| circle_point(c, 28_000.0, t));

            let ell = Curve::Ellipse {
                center: c,
                major: 32_000.0,
                minor: 17_000.0,
                rotation_mdeg: 30_000.0,
                start_mdeg: 0.0,
                sweep_mdeg: 360_000.0,
            };
            let se = flatten_ok(&ell, sag);
            assert!(se.closed);
            let n_ell = se.pts.len();
            let rot = 30_000.0 * std::f64::consts::PI / 180_000.0;
            assert_analytic_bound(&se, n_ell, 0.0, std::f64::consts::TAU, sag, |t| {
                ellipse_point(c, 32_000.0, 17_000.0, rot, t)
            });

            let earc = Curve::Ellipse {
                center: c,
                major: 30_000.0,
                minor: 18_000.0,
                rotation_mdeg: 20_000.0,
                start_mdeg: 30_000.0,
                sweep_mdeg: 220_000.0,
            };
            let sea = flatten_ok(&earc, sag);
            let n_ea = sea.pts.len() - 1;
            let rot2 = 20_000.0 * std::f64::consts::PI / 180_000.0;
            let start2 = 30_000.0 * std::f64::consts::PI / 180_000.0;
            let sweep2 = 220_000.0 * std::f64::consts::PI / 180_000.0;
            assert_analytic_bound(&sea, n_ea, start2, sweep2, sag, |t| {
                ellipse_point(c, 30_000.0, 18_000.0, rot2, t)
            });
        }
        // Line is exact.
        let line = Curve::Line { a: Pt::new(0.0, 0.0), b: Pt::new(100.0, 50.0) };
        let s = flatten_ok(&line, 0.001);
        assert_eq!(s.pts.len(), 2);
    }

    #[test]
    fn flattening_refuses_instead_of_exceeding_the_tolerance() {
        // Allowed entity coordinates (1e15 um) at 50 um sagitta would need ~3e8 chords.
        let huge_circle = Curve::Circle { center: Pt::new(0.0, 0.0), radius: 1e15 };
        let err = huge_circle.flatten(50.0).unwrap_err();
        assert_eq!(err.reason, "flatten_tolerance_exceeded");
        assert!(err.message.contains("limit 65536 chords"), "{}", err.message);
        let huge_ellipse = Curve::Ellipse {
            center: Pt::new(0.0, 0.0),
            major: 1e15,
            minor: 5e14,
            rotation_mdeg: 0.0,
            start_mdeg: 0.0,
            sweep_mdeg: 360_000.0,
        };
        let err = huge_ellipse.flatten(50.0).unwrap_err();
        assert_eq!(err.reason, "flatten_tolerance_exceeded");
        assert!(err.message.contains("ellipse"));
        // Huge arc as well.
        let huge_arc = Curve::Arc {
            center: Pt::new(0.0, 0.0),
            radius: 1e14,
            start_mdeg: 0.0,
            sweep_mdeg: 90_000.0,
        };
        assert_eq!(huge_arc.flatten(50.0).unwrap_err().reason, "flatten_tolerance_exceeded");
        // Absurdly small sagitta on an ordinary circle is refused too (needs ~1e7 chords).
        let circle = Curve::Circle { center: Pt::new(0.0, 0.0), radius: 20_000.0 };
        let err = circle.flatten(1e-12).unwrap_err();
        assert_eq!(err.reason, "flatten_tolerance_exceeded");
        // A huge spline (full coordinate domain) cannot meet 50 um within the chord budget.
        let huge_spline = Curve::Spline {
            control: vec![
                Pt::new(-1e15, 0.0),
                Pt::new(1e15, 1e15),
                Pt::new(-1e15, -1e15),
                Pt::new(1e15, 0.0),
            ],
            degree: 3,
            closed: false,
        };
        let err = huge_spline.flatten(50.0).unwrap_err();
        assert_eq!(err.reason, "flatten_tolerance_exceeded");
        assert!(err.message.contains("flatten_tolerance_exceeded"), "{}", err.message);
        // Very tight sagitta on an ordinary spline is refused once the budget is exhausted.
        let spline = Curve::Spline {
            control: vec![
                Pt::new(0.0, 0.0),
                Pt::new(30_000.0, 80_000.0),
                Pt::new(90_000.0, 80_000.0),
                Pt::new(120_000.0, 0.0),
            ],
            degree: 3,
            closed: false,
        };
        assert_eq!(spline.flatten(1e-9).unwrap_err().reason, "flatten_tolerance_exceeded");
        // Invalid sagitta / malformed spline are typed errors, not panics.
        assert_eq!(circle.flatten(0.0).unwrap_err().reason, "invalid_curve");
        assert_eq!(circle.flatten(f64::NAN).unwrap_err().reason, "invalid_curve");
        let bad = Curve::Spline { control: vec![Pt::new(0.0, 0.0)], degree: 3, closed: false };
        assert_eq!(bad.flatten(50.0).unwrap_err().reason, "invalid_curve");
    }

    #[test]
    fn closed_curves_have_no_spurious_closing_chord() {
        // Closed periodic cubic: the flattened polygon ends on its start point, so the
        // implied closing edge is zero-length (not a shortcut chord), and the endpoint is
        // never overwritten (it equals the true curve at t = n up to rounding).
        let ctrl = vec![
            Pt::new(0.0, 0.0),
            Pt::new(40_000.0, 0.0),
            Pt::new(40_000.0, 40_000.0),
            Pt::new(0.0, 40_000.0),
            Pt::new(-10_000.0, 20_000.0),
        ];
        let closed = Curve::Spline { control: ctrl.clone(), degree: 3, closed: true };
        let s = flatten_ok(&closed, 50.0);
        assert!(s.closed);
        let first = s.pts[0];
        let last = *s.pts.last().unwrap();
        let end_truth = spline_eval(&ctrl, 3, true, 5.0);
        // The last vertex is the true periodic end point, which equals the start point.
        assert!(dist(last, end_truth) <= 1e-6, "last vertex not on the curve end: {}", dist(last, end_truth));
        assert!(dist(last, first) <= 1e-6, "closing edge is zero-length (no spurious chord): {}", dist(last, first));
        assert_eq!(s.segment_count(), s.pts.len());
        let (a, b) = s.segment(s.pts.len() - 1);
        assert!(dist(a, b) <= 1e-6);
        // Open-length equals total length (closing edge contributes nothing).
        approx(s.total_length(), s.cum[s.cum.len() - 1], 1e-6);
        // Parameter list is monotone 0..n and the vertex count is far above piece count.
        assert_eq!(s.params[0], 0.0);
        assert_eq!(*s.params.last().unwrap(), 5.0);
        assert!(s.params.windows(2).all(|w| w[1] > w[0]));

        // Closed full ellipse: `pts` holds unique samples; the implied closing edge is the
        // final regular analytic step (never a straight shortcut across the shape).
        let ell = Curve::Ellipse {
            center: Pt::new(0.0, 0.0),
            major: 30_000.0,
            minor: 15_000.0,
            rotation_mdeg: 0.0,
            start_mdeg: 0.0,
            sweep_mdeg: 360_000.0,
        };
        let se = flatten_ok(&ell, 50.0);
        assert!(se.closed);
        let n = se.pts.len();
        approx(se.pts[0].x, 30_000.0, 1e-9);
        approx(se.pts[0].y, 0.0, 1e-9);
        // Last sample sits one step before the start point, not on it.
        assert!(dist(se.pts[0], se.pts[n - 1]) > 1.0);
        // The closing edge's endpoints lie on the curve at angles 2pi*(n-1)/n and 2pi.
        let t_last = std::f64::consts::TAU * (n - 1) as f64 / n as f64;
        let truth_last = ellipse_point(Pt::new(0.0, 0.0), 30_000.0, 15_000.0, 0.0, t_last);
        assert!(dist(se.pts[n - 1], truth_last) <= 1e-6);
        // Closing edge length is about one perimeter step, far below a diameter-ish chord.
        let close_len = dist(se.pts[n - 1], se.pts[0]);
        assert!(close_len < 0.6 * 2.0 * 15_000.0, "closing edge {close_len} um looks like a shortcut");
        assert!(close_len > 0.0);
        // Full circle likewise keeps unique points and a regular closing step.
        let circle = Curve::Circle { center: Pt::new(0.0, 0.0), radius: 24_000.0 };
        let sc = flatten_ok(&circle, 50.0);
        assert!(sc.closed);
        let nc = sc.pts.len();
        assert!(dist(sc.pts[0], sc.pts[nc - 1]) > 100.0);
        let step = std::f64::consts::TAU / nc as f64;
        approx(dist(sc.pts[0], sc.pts[nc - 1]), 2.0 * 24_000.0 * (step * 0.5).sin(), 1e-6);
    }

    #[test]
    fn bezier_pieces_from_knot_insertion_match_the_spline() {
        let open_cases: Vec<(Vec<Pt>, usize)> = vec![
            (vec![Pt::new(0.0, 0.0), Pt::new(10_000.0, 30_000.0), Pt::new(40_000.0, 25_000.0), Pt::new(55_000.0, -5_000.0)], 3),
            (vec![Pt::new(0.0, 0.0), Pt::new(10_000.0, 30_000.0), Pt::new(25_000.0, -10_000.0), Pt::new(40_000.0, 25_000.0), Pt::new(55_000.0, 0.0), Pt::new(70_000.0, 15_000.0)], 3),
            (vec![Pt::new(0.0, 0.0), Pt::new(12_000.0, 20_000.0), Pt::new(30_000.0, -6_000.0), Pt::new(48_000.0, 14_000.0), Pt::new(62_000.0, 2_000.0)], 2),
            (vec![Pt::new(0.0, 0.0), Pt::new(9_000.0, 4_000.0), Pt::new(20_000.0, 2_000.0), Pt::new(31_000.0, 9_000.0), Pt::new(44_000.0, 1_000.0)], 1),
        ];
        for (ctrl, p) in &open_cases {
            let n = ctrl.len();
            let pieces = open_clamped_bezier_pieces(ctrl, *p).expect("pieces");
            assert_eq!(pieces.len(), n - *p);
            let m = (n - *p) as f64;
            for (j, piece) in pieces.iter().enumerate() {
                assert_eq!(piece.len(), *p + 1);
                for k in 0..=10 {
                    let u = k as f64 / 10.0;
                    let got = bez_eval(piece, u);
                    let t = (j as f64 + u) / m;
                    let want = spline_eval(ctrl, *p, false, t);
                    assert!(dist(got, want) <= 1e-7, "open p={p} n={n} piece {j} u={u}: {got:?} vs {want:?}");
                }
            }
        }
        let closed_cases: Vec<(Vec<Pt>, usize)> = vec![
            (vec![Pt::new(0.0, 0.0), Pt::new(20_000.0, 0.0), Pt::new(20_000.0, 20_000.0), Pt::new(0.0, 20_000.0)], 2),
            (vec![Pt::new(0.0, 0.0), Pt::new(40_000.0, 2_000.0), Pt::new(10_000.0, 35_000.0), Pt::new(-15_000.0, 12_000.0), Pt::new(8_000.0, -8_000.0)], 3),
            (vec![Pt::new(0.0, 0.0), Pt::new(12_000.0, 5_000.0), Pt::new(22_000.0, -3_000.0), Pt::new(35_000.0, 8_000.0), Pt::new(48_000.0, 0.0)], 1),
        ];
        for (ctrl, p) in &closed_cases {
            let n = ctrl.len();
            for seg in 0..n {
                let piece = closed_periodic_bezier_piece(ctrl, *p, seg).expect("closed piece");
                assert_eq!(piece.len(), *p + 1);
                for k in 0..=10 {
                    let u = k as f64 / 10.0;
                    let got = bez_eval(&piece, u);
                    // periodic curve is continuous across the wrap: parameter n == 0
                    let want = spline_eval(ctrl, *p, true, seg as f64 + u);
                    assert!(dist(got, want) <= 1e-7, "closed p={p} n={n} seg {seg} u={u}: {got:?} vs {want:?}");
                }
            }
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
        let s = flatten_ok(&full, 50.0);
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
        let sa = flatten_ok(&arc, 50.0);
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
        let s = flatten_ok(&arc, 10.0);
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
        let sa = flatten_ok(&a, 20.0);
        let sq = flatten_ok(&qa, 20.0);
        assert_eq!(sa.pts.len(), sq.pts.len());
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

    #[test]
    fn validation_bounds_and_entity_command_version() {
        // Angles outside +-1e9 mdeg are refused (trig precision / typo guard).
        let bad_arc = Curve::Arc {
            center: Pt::new(0.0, 0.0),
            radius: 1000.0,
            start_mdeg: 1.0e10,
            sweep_mdeg: 90_000.0,
        };
        assert!(bad_arc.validate().unwrap_err().contains("angle domain"));
        let bad_ell = Curve::Ellipse {
            center: Pt::new(0.0, 0.0),
            major: 2000.0,
            minor: 1000.0,
            rotation_mdeg: -2.0e9,
            start_mdeg: 0.0,
            sweep_mdeg: 360_000.0,
        };
        assert!(bad_ell.validate().unwrap_err().contains("angle domain"));
        // Coordinates outside +-1e15 um are refused.
        let bad_line = Curve::Line { a: Pt::new(0.0, 0.0), b: Pt::new(2.0e15, 0.0) };
        assert!(bad_line.validate().unwrap_err().contains("coordinate domain"));
        let bad_spline = Curve::Spline {
            control: vec![Pt::new(0.0, 0.0), Pt::new(0.0, f64::INFINITY)],
            degree: 1,
            closed: false,
        };
        assert!(bad_spline.validate().is_err());
        // A named command object must carry version 1.
        let no_version = json!({"name": "drawing.line.create", "args": {"layer": "0", "a_um": [0, 0], "b_um": [10, 0]}});
        let err = parse_entity_json(&no_version, None).unwrap_err();
        assert!(err.contains("version"), "{err}");
        let bad_version = json!({"name": "drawing.line.create", "version": 2, "args": {"layer": "0", "a_um": [0, 0], "b_um": [10, 0]}});
        assert!(parse_entity_json(&bad_version, None).unwrap_err().contains("version"));
        // Kind-tagged entity without a command name needs no version.
        let tagged = json!({"kind": "line", "a_um": [0, 0], "b_um": [10, 0]});
        assert!(parse_entity_json(&tagged, None).is_ok());
        // Huge coordinates/angles in entity JSON are typed errors, not panics.
        let huge = json!({"kind": "arc", "center_um": [0, 0], "radius_um": 1000, "start_mdeg": 1e12, "sweep_mdeg": 90000});
        assert!(parse_entity_json(&huge, None).unwrap_err().contains("angle domain"));
    }
}
