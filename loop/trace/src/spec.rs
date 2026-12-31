//! `scarpa.trace/1` spec parsing: op, image, calibration, model, seed, entity, options.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::calib::{num, point, rect, Calibration};
use crate::curve::{
    Curve, ModelKind, ANGLE_LIMIT_MDEG, COORD_LIMIT_UM, MAX_FIT_SPLINE_CONTROL_POINTS,
    MAX_SPLINE_POINTS,
};
use crate::geom::{dist, Pt};

/// Default maximum number of ink pixels measured per run (`options.max_ink_points`).
pub const DEFAULT_MAX_INK_POINTS: usize = 100_000;
/// Hard ceiling for `options.max_ink_points` (raising the option above this is a spec error).
pub const HARD_MAX_INK_POINTS: usize = 1_000_000;
/// Hard ceiling for `options.min_support_px`.
pub const HARD_MAX_MIN_SUPPORT_PX: usize = 10_000_000;
/// Hard ceiling for `options.max_residual_px`.
pub const HARD_MAX_RESIDUAL_PX: f64 = 1_000_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Fit,
    Check,
}

impl Op {
    pub fn name(self) -> &'static str {
        match self {
            Op::Fit => "fit",
            Op::Check => "check",
        }
    }
}

/// Measurement and tolerance options (`options` object).
#[derive(Clone, Debug)]
pub struct Options {
    pub sagitta_um: f64,
    pub max_residual_px: f64,
    pub min_support_px: usize,
    /// `None` → default `max(3.0 px, 0.5 mm)` computed once the calibration is known.
    pub assoc_radius_px: Option<f64>,
    pub min_coverage: f64,
    /// `None` → Otsu; `Some(t)` → ink = luma ≤ t.
    pub ink_threshold: Option<u8>,
    /// Maximum ink pixels measured per run (default 100 000, hard ceiling 1 000 000). A
    /// denser ROI is refused with the typed reason `too_many_ink_points`.
    pub max_ink_points: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            sagitta_um: 50.0,
            max_residual_px: 2.0,
            min_support_px: 40,
            assoc_radius_px: None,
            min_coverage: 0.8,
            ink_threshold: None,
            max_ink_points: DEFAULT_MAX_INK_POINTS,
        }
    }
}

impl Options {
    /// Effective association radius in pixels for a given calibration: explicit option, or
    /// `max(3.0 px, 0.5 mm)`.
    pub fn assoc_radius_px(&self, calib: &Calibration) -> f64 {
        match self.assoc_radius_px {
            Some(v) => v,
            None => {
                let half_mm_px = calib.um_to_px(500.0);
                half_mm_px.max(3.0)
            }
        }
    }
}

/// Model-specific fit seed in paper coordinates (µm, millidegrees).
#[derive(Clone, Debug)]
pub enum Seed {
    Line {
        a: Pt,
        b: Pt,
    },
    Circle {
        center: Pt,
        radius: f64,
    },
    CirclePoints {
        points: Vec<Pt>,
    },
    Arc {
        center: Pt,
        radius: f64,
        start_mdeg: f64,
        sweep_mdeg: f64,
    },
    ArcPoints {
        points: Vec<Pt>,
    },
    Ellipse {
        center: Pt,
        major: f64,
        minor: f64,
        rotation_mdeg: f64,
        start_mdeg: f64,
        sweep_mdeg: f64,
    },
    EllipseBbox {
        bbox_um: [f64; 4],
        rotation_mdeg: f64,
    },
    Bezier {
        control: [Pt; 4],
    },
    BSpline {
        control: Vec<Pt>,
        degree: u8,
        closed: bool,
    },
}

/// Why a seed cannot be turned into an initial curve.
#[derive(Clone, Debug)]
pub struct SeedFailure {
    /// Typed result reason (`degenerate_seed` or `full_turn_arc`).
    pub reason: &'static str,
    pub message: String,
}

impl SeedFailure {
    fn degenerate(msg: impl Into<String>) -> Self {
        Self {
            reason: "degenerate_seed",
            message: msg.into(),
        }
    }
}

impl Seed {
    pub fn model(&self) -> ModelKind {
        match self {
            Seed::Line { .. } => ModelKind::Line,
            Seed::Circle { .. } | Seed::CirclePoints { .. } => ModelKind::Circle,
            Seed::Arc { .. } | Seed::ArcPoints { .. } => ModelKind::Arc,
            Seed::Ellipse { .. } | Seed::EllipseBbox { .. } => ModelKind::Ellipse,
            Seed::Bezier { .. } => ModelKind::Bezier,
            Seed::BSpline { .. } => ModelKind::BSpline,
        }
    }

    /// Build the initial curve in paper space from the seed.
    pub fn initial_curve(&self) -> Result<Curve, SeedFailure> {
        match self {
            Seed::Line { a, b } => {
                if dist(*a, *b) <= 1e-6 {
                    return Err(SeedFailure::degenerate("line seed endpoints coincide"));
                }
                Ok(Curve::Line { a: *a, b: *b })
            }
            Seed::Circle { center, radius } => Ok(Curve::Circle {
                center: *center,
                radius: *radius,
            }),
            Seed::CirclePoints { points } => {
                let n = points.len();
                let (center, radius) = crate::fitcore::circumcircle(points[0], points[n / 2], points[n - 1])
                    .ok_or_else(|| {
                        SeedFailure::degenerate(
                            "circle seed points are collinear (no circumcircle)",
                        )
                    })?;
                Ok(Curve::Circle { center, radius })
            }
            Seed::Arc {
                center,
                radius,
                start_mdeg,
                sweep_mdeg,
            } => Ok(Curve::Arc {
                center: *center,
                radius: *radius,
                start_mdeg: *start_mdeg,
                sweep_mdeg: *sweep_mdeg,
            }),
            Seed::ArcPoints { points } => arc_from_points(points),
            Seed::Ellipse {
                center,
                major,
                minor,
                rotation_mdeg,
                start_mdeg,
                sweep_mdeg,
            } => Ok(Curve::Ellipse {
                center: *center,
                major: *major,
                minor: *minor,
                rotation_mdeg: *rotation_mdeg,
                start_mdeg: *start_mdeg,
                sweep_mdeg: *sweep_mdeg,
            }),
            Seed::EllipseBbox {
                bbox_um,
                rotation_mdeg,
            } => ellipse_from_bbox(*bbox_um, *rotation_mdeg),
            Seed::Bezier { control } => Ok(Curve::Spline {
                control: control.to_vec(),
                degree: 3,
                closed: false,
            }),
            Seed::BSpline {
                control,
                degree,
                closed,
            } => Ok(Curve::Spline {
                control: control.clone(),
                degree: *degree,
                closed: *closed,
            }),
        }
    }

    /// Notes that explain seed interpretation choices.
    pub fn notes(&self) -> Vec<String> {
        match self {
            Seed::EllipseBbox { .. } => vec![
                "ellipse seed bbox_um was interpreted as the axis-aligned bounding box of the rotated ellipse in paper coordinates (depends on rotation_mdeg)".to_string(),
            ],
            Seed::Bezier { .. } => vec![
                "cubic bezier seed: fitted curve is emitted as a spline entity, degree 3, 4 control points (a cubic Bezier is exactly a degree-3 clamped uniform B-spline, knots [0,0,0,0,1,1,1,1])".to_string(),
            ],
            Seed::BSpline { closed: true, .. } => vec![
                "closed spline seed: sampled as a periodic uniform B-spline over the wrapping control polygon, parameter t in [0, n)".to_string(),
            ],
            _ => Vec::new(),
        }
    }
}

fn arc_from_points(points: &[Pt]) -> Result<Curve, SeedFailure> {
    let n = points.len();
    let scale = points
        .iter()
        .map(|p| p.x.abs().max(p.y.abs()))
        .fold(1.0f64, f64::max);
    if dist(points[0], points[n - 1]) <= 1e-6 * scale {
        return Err(SeedFailure {
            reason: "full_turn_arc",
            message: "arc seed start and end points coincide: the seed spans a full turn; use the circle model".to_string(),
        });
    }
    let (center, radius) = crate::fitcore::circumcircle(points[0], points[n / 2], points[n - 1])
        .ok_or_else(|| SeedFailure::degenerate("arc seed points are collinear (no circumcircle)"))?;
    let ang = |p: Pt| (p.y - center.y).atan2(p.x - center.x);
    let two_pi = std::f64::consts::TAU;
    let a0 = ang(points[0]);
    let am = ang(points[n / 2]);
    let al = ang(points[n - 1]);
    let d_mid = (am - a0).rem_euclid(two_pi);
    let d_end = (al - a0).rem_euclid(two_pi);
    if d_end < 1e-9 {
        return Err(SeedFailure {
            reason: "full_turn_arc",
            message: "arc seed start and end points coincide: the seed spans a full turn; use the circle model".to_string(),
        });
    }
    let sweep_rad = if d_mid <= d_end + 1e-12 && d_mid > 1e-12 {
        // CCW from start passes through the middle seed point and ends at the last point.
        d_end
    } else if d_mid > d_end {
        // CW from start passes through the middle seed point.
        -(two_pi - d_end)
    } else {
        // Middle seed point sits at the start or beyond the end; take the CCW direct sweep.
        d_end
    };
    if sweep_rad.abs() < 1e-6 {
        return Err(SeedFailure::degenerate("arc seed sweep is zero"));
    }
    let to_mdeg = 180_000.0 / std::f64::consts::PI;
    let start_mdeg = (a0 * to_mdeg).rem_euclid(360_000.0);
    Ok(Curve::Arc {
        center,
        radius,
        start_mdeg,
        sweep_mdeg: sweep_rad * to_mdeg,
    })
}

fn ellipse_from_bbox(bbox: [f64; 4], rotation_mdeg: f64) -> Result<Curve, SeedFailure> {
    let [x0, y0, x1, y1] = bbox;
    if !(x0 < x1 && y0 < y1) {
        return Err(SeedFailure::degenerate("bbox_um must satisfy x0 < x1 and y0 < y1"));
    }
    let center = Pt::new(0.5 * (x0 + x1), 0.5 * (y0 + y1));
    let hx = 0.5 * (x1 - x0);
    let hy = 0.5 * (y1 - y0);
    let theta = rotation_mdeg * std::f64::consts::PI / 180_000.0;
    let (s, c) = theta.sin_cos();
    let (c2, s2) = (c * c, s * s);
    let (major, minor, rot_deg);
    if s.abs() < 1e-9 {
        major = hx;
        minor = hy;
        rot_deg = 0.0;
    } else if c.abs() < 1e-9 {
        major = hy;
        minor = hx;
        rot_deg = 90_000.0;
    } else {
        let denom = c2 - s2;
        if denom.abs() < 1e-6 {
            return Err(SeedFailure::degenerate(
                "ellipse seed bbox_um with rotation at 45/135 degrees does not determine an ellipse (bounding-box inversion is singular); give center_um, major_radius_um, minor_radius_um and rotation_mdeg instead",
            ));
        }
        let a2 = (hx * hx * c2 - hy * hy * s2) / denom;
        let b2 = (hy * hy * c2 - hx * hx * s2) / denom;
        if !(a2 > 0.0 && b2 > 0.0) {
            return Err(SeedFailure::degenerate(
                "ellipse seed bbox_um is not the bounding box of any ellipse at this rotation",
            ));
        }
        let a = a2.sqrt();
        let b = b2.sqrt();
        if a >= b {
            major = a;
            minor = b;
            rot_deg = rotation_mdeg;
        } else {
            major = b;
            minor = a;
            rot_deg = rotation_mdeg + 90_000.0;
        }
    }
    Ok(Curve::Ellipse {
        center,
        major,
        minor,
        rotation_mdeg: rot_deg.rem_euclid(360_000.0),
        start_mdeg: 0.0,
        sweep_mdeg: 360_000.0,
    })
}

/// Fully parsed `scarpa.trace/1` spec.
#[derive(Clone, Debug)]
pub struct Spec {
    pub op: Op,
    pub image_path: PathBuf,
    pub roi_px: [f64; 4],
    pub calibration: Calibration,
    pub model: Option<ModelKind>,
    pub layer: String,
    pub seed: Option<Seed>,
    pub entity: Option<Value>,
    pub options: Options,
}

/// Parse a spec file; returns `(spec, raw_json)`.
pub fn load_spec(path: &Path, cli_op: Op) -> Result<Spec, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read spec {}: {e}", path.display()))?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("spec {} is not valid JSON: {e}", path.display()))?;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    parse_spec(&v, cli_op, base_dir)
}

pub fn parse_spec(v: &Value, cli_op: Op, base_dir: &Path) -> Result<Spec, String> {
    let obj = v
        .as_object()
        .ok_or_else(|| "spec must be a JSON object".to_string())?;
    let schema = obj
        .get("schema")
        .and_then(|s| s.as_str())
        .ok_or_else(|| "spec.schema must be \"scarpa.trace/1\"".to_string())?;
    if schema != "scarpa.trace/1" {
        return Err(format!(
            "unsupported spec schema {schema:?} (expected \"scarpa.trace/1\")"
        ));
    }
    let op = match obj.get("op").and_then(|o| o.as_str()) {
        Some("fit") => Op::Fit,
        Some("check") => Op::Check,
        Some(other) => return Err(format!("spec.op {other:?} is not \"fit\" or \"check\"")),
        None => return Err("spec.op is required (\"fit\" or \"check\")".to_string()),
    };
    if op != cli_op {
        return Err(format!(
            "spec.op {:?} does not match the subcommand {:?}",
            op.name(),
            cli_op.name()
        ));
    }

    // image
    let image = obj
        .get("image")
        .and_then(|i| i.as_object())
        .ok_or_else(|| "spec.image must be an object with path and roi_px".to_string())?;
    let image_rel = image
        .get("path")
        .and_then(|p| p.as_str())
        .ok_or_else(|| "spec.image.path must be a string".to_string())?;
    if image_rel.is_empty() {
        return Err("spec.image.path must not be empty".to_string());
    }
    let raw_path = Path::new(image_rel);
    let image_path = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else {
        base_dir.join(raw_path)
    };
    let roi_px = rect(image.get("roi_px"), "image.roi_px")?;
    if !(roi_px[0] < roi_px[2] && roi_px[1] < roi_px[3]) {
        return Err("image.roi_px must satisfy x0 < x1 and y0 < y1".to_string());
    }

    // calibration: required for both operations (typed refusal "calibration required").
    let calibration = Calibration::from_json(obj.get("calibration"))?;

    // layer (command args): optional, default "0".
    let layer = match obj.get("layer") {
        None | Some(Value::Null) => "0".to_string(),
        Some(Value::String(s)) => {
            if s.is_empty() || s.len() > 128 || s.chars().any(|c| c.is_control()) {
                return Err("spec.layer must be a non-empty string of at most 128 bytes without control characters".to_string());
            }
            s.clone()
        }
        Some(_) => return Err("spec.layer must be a string".to_string()),
    };

    // model
    let model = match obj.get("model") {
        None | Some(Value::Null) => None,
        Some(Value::String(m)) => Some(ModelKind::parse(m).ok_or_else(|| {
            format!("unknown model {m:?} (expected line|circle|arc|ellipse|bezier|bspline)")
        })?),
        Some(_) => return Err("spec.model must be a string".to_string()),
    };
    if op == Op::Fit && model.is_none() {
        return Err("spec.model is required for op \"fit\"".to_string());
    }

    // options
    let options = match obj.get("options") {
        None | Some(Value::Null) => Options::default(),
        Some(Value::Object(o)) => parse_options(o)?,
        Some(_) => return Err("spec.options must be an object".to_string()),
    };

    // seed (fit) / entity (check)
    let seed = if op == Op::Fit {
        let Some(m) = model else {
            return Err("spec.model is required for op \"fit\"".to_string());
        };
        let sv = obj
            .get("seed")
            .ok_or_else(|| format!("spec.seed is required for model {:?}", m.name()))?;
        Some(parse_seed(m, sv)?)
    } else {
        None
    };
    let entity = if op == Op::Check {
        match obj.get("entity") {
            Some(e) if !e.is_null() => Some(e.clone()),
            _ => return Err("spec.entity is required for op \"check\"".to_string()),
        }
    } else {
        None
    };

    Ok(Spec {
        op,
        image_path,
        roi_px,
        calibration,
        model,
        layer,
        seed,
        entity,
        options,
    })
}

fn parse_options(o: &Map<String, Value>) -> Result<Options, String> {
    const ALLOWED: [&str; 7] = [
        "sagitta_um",
        "max_residual_px",
        "min_support_px",
        "assoc_radius_px",
        "min_coverage",
        "ink_threshold",
        "max_ink_points",
    ];
    for k in o.keys() {
        if !ALLOWED.contains(&k.as_str()) {
            return Err(format!(
                "unknown options key {k:?} (allowed: {})",
                ALLOWED.join(", ")
            ));
        }
    }
    let mut opt = Options::default();
    if let Some(v) = o.get("sagitta_um") {
        if !v.is_null() {
            let x = num(Some(v), "options.sagitta_um")?;
            if !(x > 0.0 && x <= 1_000_000.0) {
                return Err("options.sagitta_um must be > 0 and <= 1000000 um".to_string());
            }
            opt.sagitta_um = x;
        }
    }
    if let Some(v) = o.get("max_residual_px") {
        if !v.is_null() {
            let x = num(Some(v), "options.max_residual_px")?;
            if !(x > 0.0 && x <= HARD_MAX_RESIDUAL_PX) {
                return Err(format!(
                    "options.max_residual_px must be > 0 and <= {HARD_MAX_RESIDUAL_PX}"
                ));
            }
            opt.max_residual_px = x;
        }
    }
    if let Some(v) = o.get("min_support_px") {
        if !v.is_null() {
            let x = v
                .as_u64()
                .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0).map(|f| f as u64))
                .ok_or_else(|| "options.min_support_px must be a non-negative integer".to_string())?;
            if x == 0 {
                return Err("options.min_support_px must be at least 1".to_string());
            }
            if x > HARD_MAX_MIN_SUPPORT_PX as u64 {
                return Err(format!(
                    "options.min_support_px must be <= {HARD_MAX_MIN_SUPPORT_PX}"
                ));
            }
            opt.min_support_px = x as usize;
        }
    }
    if let Some(v) = o.get("assoc_radius_px") {
        if !v.is_null() {
            let x = num(Some(v), "options.assoc_radius_px")?;
            if !(x > 0.0 && x <= 1000.0) {
                return Err("options.assoc_radius_px must be > 0 and <= 1000 px".to_string());
            }
            opt.assoc_radius_px = Some(x);
        }
    }
    if let Some(v) = o.get("min_coverage") {
        if !v.is_null() {
            let x = num(Some(v), "options.min_coverage")?;
            if !(0.0..=1.0).contains(&x) {
                return Err("options.min_coverage must be within 0..=1".to_string());
            }
            opt.min_coverage = x;
        }
    }
    if let Some(v) = o.get("ink_threshold") {
        if !v.is_null() {
            let x = v
                .as_u64()
                .ok_or_else(|| "options.ink_threshold must be an integer 0..=255".to_string())?;
            if x > 255 {
                return Err("options.ink_threshold must be an integer 0..=255".to_string());
            }
            opt.ink_threshold = Some(x as u8);
        }
    }
    if let Some(v) = o.get("max_ink_points") {
        if !v.is_null() {
            let x = v
                .as_u64()
                .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0).map(|f| f as u64))
                .ok_or_else(|| "options.max_ink_points must be an integer".to_string())?;
            if x == 0 || x > HARD_MAX_INK_POINTS as u64 {
                return Err(format!(
                    "options.max_ink_points must be within 1..={HARD_MAX_INK_POINTS}"
                ));
            }
            opt.max_ink_points = x as usize;
        }
    }
    Ok(opt)
}

/// Reject keys in a seed object that are not part of the chosen seed shape. Seeds are
/// strict (typos like `radius_mm` are errors, not silently ignored defaults).
fn check_seed_keys(obj: &Map<String, Value>, allowed: &[&str], shape: &str) -> Result<(), String> {
    for k in obj.keys() {
        if !allowed.contains(&k.as_str()) {
            return Err(format!(
                "invalid seed: unknown key {k:?} for the {shape} seed (allowed: {})",
                allowed.join(", ")
            ));
        }
    }
    Ok(())
}

fn seed_coord(p: Pt, what: &str) -> Result<Pt, String> {
    if !p.is_finite() {
        return Err(format!("invalid seed: {what} must be finite"));
    }
    if p.x.abs() > COORD_LIMIT_UM || p.y.abs() > COORD_LIMIT_UM {
        return Err(format!(
            "invalid seed: {what} exceeds the coordinate domain (+-1e15 um)"
        ));
    }
    Ok(p)
}

fn seed_len(v: f64, what: &str) -> Result<f64, String> {
    if !v.is_finite() || v <= 0.0 {
        return Err(format!("invalid seed: {what} must be a positive finite number"));
    }
    if v > COORD_LIMIT_UM {
        return Err(format!("invalid seed: {what} exceeds the coordinate domain"));
    }
    Ok(v)
}

fn seed_angle(v: f64, what: &str) -> Result<f64, String> {
    if !v.is_finite() {
        return Err(format!("invalid seed: {what} must be finite"));
    }
    if v.abs() > ANGLE_LIMIT_MDEG {
        return Err(format!(
            "invalid seed: {what} exceeds the angle domain (+-1e9 mdeg)"
        ));
    }
    Ok(v)
}

fn points_array(
    v: Option<&Value>,
    what: &str,
    min_len: usize,
    max_len: usize,
) -> Result<Vec<Pt>, String> {
    let v = v.ok_or_else(|| format!("missing {what}"))?;
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{what} must be an array of [x, y] points"))?;
    if arr.len() < min_len {
        return Err(format!("{what} needs at least {min_len} points (got {})", arr.len()));
    }
    if arr.len() > max_len {
        return Err(format!(
            "{what} must have at most {max_len} points (got {})",
            arr.len()
        ));
    }
    let mut out = Vec::with_capacity(arr.len());
    for (i, p) in arr.iter().enumerate() {
        let pt = point(Some(p), &format!("{what}[{i}]"))?;
        out.push(seed_coord(pt, &format!("{what}[{i}]"))?);
    }
    Ok(out)
}

fn parse_seed(model: ModelKind, sv: &Value) -> Result<Seed, String> {
    let obj = sv
        .as_object()
        .ok_or_else(|| format!("invalid seed: seed for model {:?} must be an object", model.name()))?;
    let err = |m: String| format!("invalid seed: {m}");
    match model {
        ModelKind::Line => {
            check_seed_keys(obj, &["a_um", "b_um"], "line")?;
            let a = seed_coord(point(obj.get("a_um"), "seed.a_um").map_err(err)?, "seed.a_um")?;
            let b = seed_coord(point(obj.get("b_um"), "seed.b_um").map_err(err)?, "seed.b_um")?;
            if dist(a, b) <= 1e-6 {
                return Err(err("seed.a_um equals seed.b_um".to_string()));
            }
            Ok(Seed::Line { a, b })
        }
        ModelKind::Circle => {
            if obj.contains_key("points_um") {
                check_seed_keys(obj, &["points_um"], "circle points")?;
                let points = points_array(
                    obj.get("points_um"),
                    "seed.points_um",
                    3,
                    MAX_SPLINE_POINTS,
                )
                .map_err(err)?;
                Ok(Seed::CirclePoints { points })
            } else {
                check_seed_keys(obj, &["center_um", "radius_um"], "circle center/radius")?;
                let center = seed_coord(
                    point(obj.get("center_um"), "seed.center_um").map_err(err)?,
                    "seed.center_um",
                )?;
                let radius = seed_len(
                    num(obj.get("radius_um"), "seed.radius_um").map_err(err)?,
                    "seed.radius_um",
                )?;
                Ok(Seed::Circle { center, radius })
            }
        }
        ModelKind::Arc => {
            if obj.contains_key("points_um") {
                check_seed_keys(obj, &["points_um"], "arc points")?;
                let points = points_array(
                    obj.get("points_um"),
                    "seed.points_um",
                    3,
                    MAX_SPLINE_POINTS,
                )
                .map_err(err)?;
                Ok(Seed::ArcPoints { points })
            } else {
                check_seed_keys(
                    obj,
                    &["center_um", "radius_um", "start_mdeg", "sweep_mdeg"],
                    "arc center/radius/angles",
                )?;
                let center = seed_coord(
                    point(obj.get("center_um"), "seed.center_um").map_err(err)?,
                    "seed.center_um",
                )?;
                let radius = seed_len(
                    num(obj.get("radius_um"), "seed.radius_um").map_err(err)?,
                    "seed.radius_um",
                )?;
                let start_mdeg = seed_angle(
                    num(obj.get("start_mdeg"), "seed.start_mdeg").map_err(err)?,
                    "seed.start_mdeg",
                )?;
                let sweep_mdeg = seed_angle(
                    num(obj.get("sweep_mdeg"), "seed.sweep_mdeg").map_err(err)?,
                    "seed.sweep_mdeg",
                )?;
                if sweep_mdeg == 0.0 || sweep_mdeg.abs() >= 360_000.0 {
                    return Err(err(
                        "seed.sweep_mdeg must be nonzero with |sweep_mdeg| < 360000".to_string(),
                    ));
                }
                Ok(Seed::Arc {
                    center,
                    radius,
                    start_mdeg,
                    sweep_mdeg,
                })
            }
        }
        ModelKind::Ellipse => {
            if obj.contains_key("bbox_um") {
                check_seed_keys(obj, &["bbox_um", "rotation_mdeg"], "ellipse bbox")?;
                let bbox = rect(obj.get("bbox_um"), "seed.bbox_um").map_err(err)?;
                for (v, name) in bbox.iter().zip(["bbox_um x0", "bbox_um y0", "bbox_um x1", "bbox_um y1"]) {
                    if !v.is_finite() {
                        return Err(err(format!("seed.{name} must be finite")));
                    }
                    if v.abs() > COORD_LIMIT_UM {
                        return Err(err(format!("seed.{name} exceeds the coordinate domain (+-1e15 um)")));
                    }
                }
                if !(bbox[0] < bbox[2] && bbox[1] < bbox[3]) {
                    return Err(err("seed.bbox_um must satisfy x0 < x1 and y0 < y1".to_string()));
                }
                let rotation_mdeg = match obj.get("rotation_mdeg") {
                    None | Some(Value::Null) => 0.0,
                    _ => seed_angle(
                        num(obj.get("rotation_mdeg"), "seed.rotation_mdeg").map_err(err)?,
                        "seed.rotation_mdeg",
                    )?,
                };
                Ok(Seed::EllipseBbox {
                    bbox_um: bbox,
                    rotation_mdeg,
                })
            } else {
                check_seed_keys(
                    obj,
                    &[
                        "center_um",
                        "major_radius_um",
                        "minor_radius_um",
                        "rotation_mdeg",
                        "start_mdeg",
                        "sweep_mdeg",
                    ],
                    "ellipse center/radii/angles",
                )?;
                let center = seed_coord(
                    point(obj.get("center_um"), "seed.center_um").map_err(err)?,
                    "seed.center_um",
                )?;
                let major = seed_len(
                    num(obj.get("major_radius_um"), "seed.major_radius_um").map_err(err)?,
                    "seed.major_radius_um",
                )?;
                let minor = seed_len(
                    num(obj.get("minor_radius_um"), "seed.minor_radius_um").map_err(err)?,
                    "seed.minor_radius_um",
                )?;
                let rotation_mdeg = match obj.get("rotation_mdeg") {
                    None | Some(Value::Null) => 0.0,
                    _ => seed_angle(
                        num(obj.get("rotation_mdeg"), "seed.rotation_mdeg").map_err(err)?,
                        "seed.rotation_mdeg",
                    )?,
                };
                let start_mdeg = match obj.get("start_mdeg") {
                    None | Some(Value::Null) => 0.0,
                    _ => seed_angle(
                        num(obj.get("start_mdeg"), "seed.start_mdeg").map_err(err)?,
                        "seed.start_mdeg",
                    )?,
                };
                let sweep_mdeg = match obj.get("sweep_mdeg") {
                    None | Some(Value::Null) => 360_000.0,
                    _ => seed_angle(
                        num(obj.get("sweep_mdeg"), "seed.sweep_mdeg").map_err(err)?,
                        "seed.sweep_mdeg",
                    )?,
                };
                if minor > major {
                    return Err(err("seed.minor_radius_um must not exceed seed.major_radius_um (swap the radii and add 90000 to rotation_mdeg)".to_string()));
                }
                if sweep_mdeg == 0.0 || sweep_mdeg.abs() > 360_000.0 {
                    return Err(err(
                        "seed.sweep_mdeg must be nonzero with |sweep_mdeg| <= 360000".to_string(),
                    ));
                }
                Ok(Seed::Ellipse {
                    center,
                    major,
                    minor,
                    rotation_mdeg,
                    start_mdeg,
                    sweep_mdeg,
                })
            }
        }
        ModelKind::Bezier => {
            check_seed_keys(obj, &["control_points_um"], "bezier")?;
            let pts = points_array(obj.get("control_points_um"), "seed.control_points_um", 4, 4)
                .map_err(err)?;
            Ok(Seed::Bezier {
                control: [pts[0], pts[1], pts[2], pts[3]],
            })
        }
        ModelKind::BSpline => {
            check_seed_keys(obj, &["control_points_um", "degree", "closed"], "bspline")?;
            let pts = points_array(
                obj.get("control_points_um"),
                "seed.control_points_um",
                2,
                MAX_SPLINE_POINTS,
            )
            .map_err(err)?;
            if pts.len() > MAX_FIT_SPLINE_CONTROL_POINTS {
                return Err(err(format!(
                    "bspline seed.control_points_um has {} points; fit supports at most {MAX_FIT_SPLINE_CONTROL_POINTS} control points (spline entities up to {MAX_SPLINE_POINTS} points can still be checked)",
                    pts.len()
                )));
            }
            let degree = match obj.get("degree") {
                None | Some(Value::Null) => 3u8,
                Some(d) => {
                    let di = d
                        .as_i64()
                        .ok_or_else(|| err("seed.degree must be an integer 1..=3".to_string()))?;
                    if !(1..=3).contains(&di) {
                        return Err(err("seed.degree must be 1, 2 or 3".to_string()));
                    }
                    di as u8
                }
            };
            let closed = match obj.get("closed") {
                None | Some(Value::Null) => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err(err("seed.closed must be a boolean".to_string())),
            };
            if degree as usize > pts.len() - 1 {
                return Err(err(format!(
                    "seed.degree {degree} exceeds control_points_um.len()-1 ({})",
                    pts.len() - 1
                )));
            }
            Ok(Seed::BSpline {
                control: pts,
                degree,
                closed,
            })
        }
    }
}
