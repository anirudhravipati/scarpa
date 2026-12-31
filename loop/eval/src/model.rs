//! Parsers and invariant checks for the contract JSON documents:
//! `scarpa.sensed/1`, `scarpa.plan/1`, and the synthetic truth file.
//!
//! Parsing is strict about required contract keys and kinds (so contract drift
//! fails loudly) and tolerant of extra keys (so additive evolution does not
//! break the harness).

use crate::geom::{LineSeg, PointUm};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

// ---------------------------------------------------------------------------
// JSON field helpers
// ---------------------------------------------------------------------------

pub fn read_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
    serde_json::from_str(&text).map_err(|e| format!("invalid JSON in {}: {}", path.display(), e))
}

fn req_object<'a>(v: &'a Value, what: &str) -> Result<&'a Value, String> {
    if v.is_object() {
        Ok(v)
    } else {
        Err(format!("{}: expected JSON object", what))
    }
}

fn req_field<'a>(obj: &'a Value, key: &str, what: &str) -> Result<&'a Value, String> {
    obj.get(key)
        .ok_or_else(|| format!("{}: missing key `{}`", what, key))
}

pub fn req_str(obj: &Value, key: &str, what: &str) -> Result<String, String> {
    let v = req_field(obj, key, what)?;
    v.as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| format!("{}: key `{}` must be a string", what, key))
}

pub fn req_f64(obj: &Value, key: &str, what: &str) -> Result<f64, String> {
    let v = req_field(obj, key, what)?;
    v.as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("{}: key `{}` must be a finite number", what, key))
}

pub fn req_i64(obj: &Value, key: &str, what: &str) -> Result<i64, String> {
    let v = req_field(obj, key, what)?;
    if let Some(i) = v.as_i64() {
        return Ok(i);
    }
    if let Some(f) = v.as_f64() {
        if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
            return Ok(f as i64);
        }
    }
    Err(format!("{}: key `{}` must be an integer", what, key))
}

pub fn req_bool(obj: &Value, key: &str, what: &str) -> Result<bool, String> {
    let v = req_field(obj, key, what)?;
    v.as_bool()
        .ok_or_else(|| format!("{}: key `{}` must be a boolean", what, key))
}

fn parse_point_value(v: &Value, what: &str) -> Result<PointUm, String> {
    if let Some(arr) = v.as_array() {
        if arr.len() != 2 {
            return Err(format!("{}: expected [x, y] pair, got {} elements", what, arr.len()));
        }
        let x = arr[0]
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("{}: x must be a finite number", what))?;
        let y = arr[1]
            .as_f64()
            .filter(|y| y.is_finite())
            .ok_or_else(|| format!("{}: y must be a finite number", what))?;
        return Ok(PointUm::new(x, y));
    }
    if let Some(obj) = v.as_object() {
        let x = obj
            .get("x")
            .and_then(|x| x.as_f64())
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("{}: x must be a finite number", what))?;
        let y = obj
            .get("y")
            .and_then(|y| y.as_f64())
            .filter(|y| y.is_finite())
            .ok_or_else(|| format!("{}: y must be a finite number", what))?;
        return Ok(PointUm::new(x, y));
    }
    Err(format!("{}: expected [x, y] pair", what))
}

pub fn req_point(obj: &Value, key: &str, what: &str) -> Result<PointUm, String> {
    let v = req_field(obj, key, what)?;
    parse_point_value(v, &format!("{}: key `{}`", what, key))
}

pub fn req_points(obj: &Value, key: &str, what: &str) -> Result<Vec<PointUm>, String> {
    let v = req_field(obj, key, what)?;
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{}: key `{}` must be an array", what, key))?;
    let mut pts = Vec::with_capacity(arr.len());
    for (i, p) in arr.iter().enumerate() {
        pts.push(parse_point_value(
            p,
            &format!("{}: key `{}`[{}]", what, key, i),
        )?);
    }
    Ok(pts)
}

/// Parse an optional array of integer millidegrees. Missing/empty => `[]`
/// (schema-9 `bulges_mdeg` default for straight polylines and old sensed JSON).
pub fn opt_i64_array(obj: &Value, key: &str, what: &str) -> Result<Vec<i64>, String> {
    let v = match obj.get(key) {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(v) => v,
    };
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{}: key `{}` must be an array", what, key))?;
    let mut out = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        if let Some(n) = item.as_i64() {
            out.push(n);
        } else if let Some(f) = item.as_f64() {
            if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
                out.push(f as i64);
            } else {
                return Err(format!(
                    "{}: key `{}`[{}] must be an integer",
                    what, key, i
                ));
            }
        } else {
            return Err(format!(
                "{}: key `{}`[{}] must be an integer",
                what, key, i
            ));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// scarpa.sensed/1
// ---------------------------------------------------------------------------

pub const SENSED_SCHEMA: &str = "scarpa.sensed/1";
pub const PLAN_SCHEMA: &str = "scarpa.plan/1";
pub const ALLOWED_KINDS: [&str; 7] = [
    "line", "polyline", "arc", "circle", "ellipse", "spline", "text",
];

#[derive(Debug, Clone, PartialEq)]
pub struct SensedDoc {
    pub schema: String,
    pub source_kind: String,
    pub source_name: String,
    pub source_sha256: String,
    pub paper_width_um: f64,
    pub paper_height_um: f64,
    pub calibration: String,
    pub paper_note: String,
    pub entities: Vec<SensedEntity>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SensedEntity {
    pub sensed_id: String,
    pub kind: String,
    pub layer: String,
    pub residual_um: f64,
    pub confidence: f64,
    pub a_um: Option<PointUm>,
    pub b_um: Option<PointUm>,
    pub points_um: Vec<PointUm>,
    pub bulges_mdeg: Vec<i64>,
    pub closed: Option<bool>,
    pub center_um: Option<PointUm>,
    pub radius_um: Option<f64>,
    pub major_radius_um: Option<f64>,
    pub minor_radius_um: Option<f64>,
    pub start_mdeg: Option<f64>,
    pub sweep_mdeg: Option<f64>,
    pub control_points_um: Vec<PointUm>,
    pub degree: Option<f64>,
    pub position_um: Option<PointUm>,
    pub height_um: Option<f64>,
    pub rotation_mdeg: Option<f64>,
    pub text: Option<String>,
}

impl SensedEntity {
    pub fn line_seg(&self) -> Option<LineSeg> {
        match (self.a_um, self.b_um) {
            (Some(a), Some(b)) => Some(LineSeg::new(a, b)),
            _ => None,
        }
    }
}

fn parse_sensed_entity(v: &Value, index: usize) -> Result<SensedEntity, String> {
    let what = format!("sensed.entities[{}]", index);
    req_object(v, &what)?;
    let sensed_id = req_str(v, "sensed_id", &what)?;
    let kind = req_str(v, "kind", &what)?;
    let layer = req_str(v, "layer", &what)?;
    let residual_um = req_f64(v, "residual_um", &what)?;
    let confidence = req_f64(v, "confidence", &what)?;

    let mut e = SensedEntity {
        sensed_id,
        kind: kind.clone(),
        layer,
        residual_um,
        confidence,
        a_um: None,
        b_um: None,
        points_um: Vec::new(),
        bulges_mdeg: Vec::new(),
        closed: None,
        center_um: None,
        radius_um: None,
        major_radius_um: None,
        minor_radius_um: None,
        start_mdeg: None,
        sweep_mdeg: None,
        control_points_um: Vec::new(),
        degree: None,
        position_um: None,
        height_um: None,
        rotation_mdeg: None,
        text: None,
    };
    match kind.as_str() {
        "line" => {
            e.a_um = Some(req_point(v, "a_um", &what)?);
            e.b_um = Some(req_point(v, "b_um", &what)?);
        }
        "polyline" => {
            e.points_um = req_points(v, "points_um", &what)?;
            e.closed = Some(req_bool(v, "closed", &what)?);
            e.bulges_mdeg = opt_i64_array(v, "bulges_mdeg", &what)?;
        }
        "arc" => {
            e.center_um = Some(req_point(v, "center_um", &what)?);
            e.radius_um = Some(req_f64(v, "radius_um", &what)?);
            e.start_mdeg = Some(req_f64(v, "start_mdeg", &what)?);
            e.sweep_mdeg = Some(req_f64(v, "sweep_mdeg", &what)?);
        }
        "circle" => {
            e.center_um = Some(req_point(v, "center_um", &what)?);
            e.radius_um = Some(req_f64(v, "radius_um", &what)?);
        }
        "ellipse" => {
            e.center_um = Some(req_point(v, "center_um", &what)?);
            e.major_radius_um = Some(req_f64(v, "major_radius_um", &what)?);
            e.minor_radius_um = Some(req_f64(v, "minor_radius_um", &what)?);
            e.rotation_mdeg = Some(req_f64(v, "rotation_mdeg", &what)?);
            e.start_mdeg = Some(req_f64(v, "start_mdeg", &what)?);
            e.sweep_mdeg = Some(req_f64(v, "sweep_mdeg", &what)?);
        }
        "spline" => {
            e.control_points_um = req_points(v, "control_points_um", &what)?;
            e.degree = Some(req_f64(v, "degree", &what)?);
            e.closed = Some(req_bool(v, "closed", &what)?);
        }
        "text" => {
            e.position_um = Some(req_point(v, "position_um", &what)?);
            e.height_um = Some(req_f64(v, "height_um", &what)?);
            e.rotation_mdeg = Some(req_f64(v, "rotation_mdeg", &what)?);
            e.text = Some(req_str(v, "text", &what)?);
        }
        other => {
            return Err(format!(
                "{}: unknown entity kind `{}` (allowed: {})",
                what,
                other,
                ALLOWED_KINDS.join("|")
            ));
        }
    }
    Ok(e)
}

pub fn parse_sensed_str(text: &str) -> Result<SensedDoc, String> {
    let root: Value =
        serde_json::from_str(text).map_err(|e| format!("invalid sensed JSON: {}", e))?;
    req_object(&root, "sensed")?;
    let schema = req_str(&root, "schema", "sensed")?;
    if schema != SENSED_SCHEMA {
        return Err(format!(
            "sensed: schema expected `{}`, got `{}`",
            SENSED_SCHEMA, schema
        ));
    }
    let source = req_field(&root, "source", "sensed")?;
    req_object(source, "sensed.source")?;
    let source_kind = req_str(source, "kind", "sensed.source")?;
    let source_name = req_str(source, "name", "sensed.source")?;
    let source_sha256 = req_str(source, "sha256", "sensed.source")?;
    let paper = req_field(&root, "paper", "sensed")?;
    req_object(paper, "sensed.paper")?;
    let paper_width_um = req_f64(paper, "width_um", "sensed.paper")?;
    let paper_height_um = req_f64(paper, "height_um", "sensed.paper")?;
    let calibration = req_str(paper, "calibration", "sensed.paper")?;
    let paper_note = req_str(paper, "note", "sensed.paper")?;
    let entities_v = req_field(&root, "entities", "sensed")?;
    let entities_arr = entities_v
        .as_array()
        .ok_or_else(|| "sensed: key `entities` must be an array".to_string())?;
    let mut entities = Vec::with_capacity(entities_arr.len());
    for (i, ev) in entities_arr.iter().enumerate() {
        entities.push(parse_sensed_entity(ev, i)?);
    }
    Ok(SensedDoc {
        schema,
        source_kind,
        source_name,
        source_sha256,
        paper_width_um,
        paper_height_um,
        calibration,
        paper_note,
        entities,
    })
}

pub fn parse_sensed_file(path: &Path) -> Result<SensedDoc, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
    parse_sensed_str(&text).map_err(|e| format!("{}: {}", path.display(), e))
}

fn check_bulges_mdeg(bulges: &[i64], points_len: usize, what: &str) -> Result<(), String> {
    if !bulges.is_empty() && bulges.len() != points_len {
        return Err(format!(
            "{}: bulges_mdeg has {} entries but polyline has {} points",
            what,
            bulges.len(),
            points_len
        ));
    }
    for (i, b) in bulges.iter().enumerate() {
        if b.unsigned_abs() >= 360_000 {
            return Err(format!(
                "{}: bulges_mdeg[{}] = {} must satisfy |angle| < 360000",
                what, i, b
            ));
        }
    }
    Ok(())
}

fn check_ellipse_geometry(
    major: f64,
    minor: f64,
    sweep: f64,
    what: &str,
) -> Result<(), String> {
    if !(major > 0.0) {
        return Err(format!("{}: major_radius_um must be > 0, got {}", what, major));
    }
    if !(minor > 0.0) {
        return Err(format!("{}: minor_radius_um must be > 0, got {}", what, minor));
    }
    if minor > major {
        return Err(format!(
            "{}: minor_radius_um {} exceeds major_radius_um {}",
            what, minor, major
        ));
    }
    if sweep == 0.0 || !(sweep.abs() <= 360_000.0) {
        return Err(format!(
            "{}: sweep_mdeg {} must be nonzero with |sweep| <= 360000",
            what, sweep
        ));
    }
    Ok(())
}

fn check_spline_geometry(points_len: usize, degree: f64, what: &str) -> Result<(), String> {
    if !(2..=1024).contains(&points_len) {
        return Err(format!(
            "{}: spline needs 2..1024 control points, got {}",
            what, points_len
        ));
    }
    if !degree.is_finite() || degree.fract() != 0.0 || !(1.0..=3.0).contains(&degree) {
        return Err(format!(
            "{}: spline degree must be 1, 2 or 3, got {}",
            what, degree
        ));
    }
    if degree > (points_len - 1) as f64 {
        return Err(format!(
            "{}: spline degree {} exceeds control points - 1 ({})",
            what,
            degree,
            points_len - 1
        ));
    }
    Ok(())
}

/// Validate honesty/consistency rules on a parsed sensed document.
pub fn validate_sensed_doc(doc: &SensedDoc) -> Result<(), String> {
    if !(doc.source_kind == "dxf" || doc.source_kind == "image" || doc.source_kind == "synthetic") {
        return Err(format!(
            "sensed.source.kind `{}` is not one of dxf|image|synthetic",
            doc.source_kind
        ));
    }
    if !(doc.paper_width_um > 0.0 && doc.paper_height_um > 0.0) {
        return Err(format!(
            "sensed.paper dimensions must be positive, got {}x{} µm",
            doc.paper_width_um, doc.paper_height_um
        ));
    }
    if !(doc.calibration == "known" || doc.calibration == "unclaimed") {
        return Err(format!(
            "sensed.paper.calibration `{}` is not known|unclaimed",
            doc.calibration
        ));
    }
    let mut seen = BTreeSet::new();
    for (i, e) in doc.entities.iter().enumerate() {
        let what = format!("sensed.entities[{}] ({})", i, e.sensed_id);
        if e.sensed_id.trim().is_empty() {
            return Err(format!("{}: sensed_id is empty", what));
        }
        if !seen.insert(e.sensed_id.clone()) {
            return Err(format!("{}: duplicate sensed_id", what));
        }
        if e.layer.trim().is_empty() {
            return Err(format!("{}: layer is empty", what));
        }
        if !(e.residual_um.is_finite() && e.residual_um >= 0.0) {
            return Err(format!(
                "{}: residual_um must be finite and >= 0, got {}",
                what, e.residual_um
            ));
        }
        if !(e.confidence.is_finite() && (0.0..=1.0).contains(&e.confidence)) {
            return Err(format!(
                "{}: confidence must be in [0,1], got {}",
                what, e.confidence
            ));
        }
        if let Some(r) = e.radius_um {
            if !(r > 0.0) {
                return Err(format!("{}: radius_um must be > 0, got {}", what, r));
            }
        }
        if e.kind == "polyline" && e.points_um.len() < 2 {
            return Err(format!(
                "{}: polyline needs at least 2 points, got {}",
                what,
                e.points_um.len()
            ));
        }
        if e.kind == "polyline" {
            check_bulges_mdeg(&e.bulges_mdeg, e.points_um.len(), &what)?;
        }
        if e.kind == "ellipse" {
            check_ellipse_geometry(
                e.major_radius_um.unwrap_or(0.0),
                e.minor_radius_um.unwrap_or(0.0),
                e.sweep_mdeg.unwrap_or(0.0),
                &what,
            )?;
        }
        if e.kind == "spline" {
            check_spline_geometry(
                e.control_points_um.len(),
                e.degree.unwrap_or(0.0),
                &what,
            )?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// scarpa.plan/1
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct PlanLayer {
    pub name: String,
    pub color: String,
    pub lineweight_mm: f64,
    pub linetype: String,
    pub visible: bool,
    pub locked: bool,
}

/// Schema-10 viewport placed on a sheet (paper µm, 1:N scale).
#[derive(Debug, Clone, PartialEq)]
pub struct PlanViewport {
    pub id: String,
    pub center_um: PointUm,
    pub width_um: f64,
    pub height_um: f64,
    pub model_center_um: PointUm,
    pub scale_denominator: i64,
    pub rotation_mdeg: i64,
    pub locked: bool,
}

/// Schema-10 sheet: paper page with paper-space entities and viewports.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanSheet {
    pub id: String,
    pub name: String,
    pub paper_width_um: f64,
    pub paper_height_um: f64,
    pub entities: Vec<PlanEntity>,
    pub viewports: Vec<PlanViewport>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlanEntity {
    pub id: String,
    pub kind: String,
    pub layer: String,
    pub state: String,
    pub provenance: String,
    pub sensed_id: String,
    pub residual_um: f64,
    pub confidence: f64,
    pub a_um: Option<PointUm>,
    pub b_um: Option<PointUm>,
    pub points_um: Vec<PointUm>,
    pub bulges_mdeg: Vec<i64>,
    pub closed: Option<bool>,
    pub center_um: Option<PointUm>,
    pub radius_um: Option<f64>,
    pub major_radius_um: Option<f64>,
    pub minor_radius_um: Option<f64>,
    pub start_mdeg: Option<f64>,
    pub sweep_mdeg: Option<f64>,
    pub control_points_um: Vec<PointUm>,
    pub degree: Option<f64>,
    pub position_um: Option<PointUm>,
    pub height_um: Option<f64>,
    pub rotation_mdeg: Option<f64>,
    pub text: Option<String>,
}

impl PlanEntity {
    pub fn line_seg(&self) -> Option<LineSeg> {
        match (self.a_um, self.b_um) {
            (Some(a), Some(b)) => Some(LineSeg::new(a, b)),
            _ => None,
        }
    }

    /// Kind-specific geometry equality (ignores state/provenance/metadata).
    pub fn geometry_eq(&self, other: &PlanEntity) -> bool {
        self.kind == other.kind
            && self.a_um == other.a_um
            && self.b_um == other.b_um
            && self.points_um == other.points_um
            && self.bulges_mdeg == other.bulges_mdeg
            && self.closed == other.closed
            && self.center_um == other.center_um
            && self.radius_um == other.radius_um
            && self.major_radius_um == other.major_radius_um
            && self.minor_radius_um == other.minor_radius_um
            && self.start_mdeg == other.start_mdeg
            && self.sweep_mdeg == other.sweep_mdeg
            && self.control_points_um == other.control_points_um
            && self.degree == other.degree
            && self.position_um == other.position_um
            && self.height_um == other.height_um
            && self.rotation_mdeg == other.rotation_mdeg
            && self.text == other.text
    }

    /// All non-state metadata equality (ids, layer, provenance, sensed data).
    pub fn metadata_eq(&self, other: &PlanEntity) -> bool {
        self.id == other.id
            && self.kind == other.kind
            && self.layer == other.layer
            && self.provenance == other.provenance
            && self.sensed_id == other.sensed_id
            && (self.residual_um - other.residual_um).abs() <= 1e-9
            && (self.confidence - other.confidence).abs() <= 1e-9
    }

    pub fn matches_sensed_geometry(&self, s: &SensedEntity) -> Result<(), String> {
        let what = format!("plan entity {} vs sensed {}", self.id, s.sensed_id);
        if self.kind != s.kind {
            return Err(format!("{}: kind `{}` != `{}`", what, self.kind, s.kind));
        }
        match s.kind.as_str() {
            "line" => {
                if self.a_um != s.a_um || self.b_um != s.b_um {
                    return Err(format!(
                        "{}: line endpoints {:?}->{:?} != sensed {:?}->{:?}",
                        what, self.a_um, self.b_um, s.a_um, s.b_um
                    ));
                }
            }
            "polyline" => {
                if self.points_um != s.points_um
                    || self.closed != s.closed
                    || self.bulges_mdeg != s.bulges_mdeg
                {
                    return Err(format!(
                        "{}: polyline points/closed/bulges differ from sensed",
                        what
                    ));
                }
            }
            "arc" => {
                if self.center_um != s.center_um
                    || self.radius_um != s.radius_um
                    || self.start_mdeg != s.start_mdeg
                    || self.sweep_mdeg != s.sweep_mdeg
                {
                    return Err(format!("{}: arc geometry differs from sensed", what));
                }
            }
            "circle" => {
                if self.center_um != s.center_um || self.radius_um != s.radius_um {
                    return Err(format!("{}: circle geometry differs from sensed", what));
                }
            }
            "ellipse" => {
                if self.center_um != s.center_um
                    || self.major_radius_um != s.major_radius_um
                    || self.minor_radius_um != s.minor_radius_um
                    || self.rotation_mdeg != s.rotation_mdeg
                    || self.start_mdeg != s.start_mdeg
                    || self.sweep_mdeg != s.sweep_mdeg
                {
                    return Err(format!("{}: ellipse geometry differs from sensed", what));
                }
            }
            "spline" => {
                if self.control_points_um != s.control_points_um
                    || self.degree != s.degree
                    || self.closed != s.closed
                {
                    return Err(format!("{}: spline geometry differs from sensed", what));
                }
            }
            "text" => {
                if self.position_um != s.position_um
                    || self.height_um != s.height_um
                    || self.rotation_mdeg != s.rotation_mdeg
                    || self.text != s.text
                {
                    return Err(format!("{}: text geometry differs from sensed", what));
                }
            }
            other => return Err(format!("{}: unsupported kind `{}`", what, other)),
        }
        Ok(())
    }

    /// Expected clone after a `move` by `(dx, dy)` µm, per contract:
    /// line shifts both endpoints, polyline all points, arc/circle center,
    /// text position. Returns Err for unsupported kinds.
    pub fn shifted_clone(&self, dx: f64, dy: f64) -> Result<PlanEntity, String> {
        let mut c = self.clone();
        match self.kind.as_str() {
            "line" => {
                c.a_um = self.a_um.map(|p| p.shifted(dx, dy));
                c.b_um = self.b_um.map(|p| p.shifted(dx, dy));
            }
            "polyline" => {
                c.points_um = self.points_um.iter().map(|p| p.shifted(dx, dy)).collect();
            }
            "arc" | "circle" | "ellipse" => {
                c.center_um = self.center_um.map(|p| p.shifted(dx, dy));
            }
            "spline" => {
                c.control_points_um = self
                    .control_points_um
                    .iter()
                    .map(|p| p.shifted(dx, dy))
                    .collect();
            }
            "text" => {
                c.position_um = self.position_um.map(|p| p.shifted(dx, dy));
            }
            other => return Err(format!("entity {} has unsupported kind `{}`", self.id, other)),
        }
        Ok(c)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlanDoc {
    pub schema: String,
    pub name: String,
    pub paper_width_um: f64,
    pub paper_height_um: f64,
    pub layers: Vec<PlanLayer>,
    /// Model-space entities (true building size, µm).
    pub entities: Vec<PlanEntity>,
    /// Schema-10 sheets (declaration order = tab/render order, at least 1).
    pub sheets: Vec<PlanSheet>,
    pub next_id: i64,
}

/// Contract token: ASCII letters, digits, `_ - . #`, length 1..=max.
pub fn is_contract_token(s: &str, max_len: usize) -> bool {
    !s.is_empty()
        && s.len() <= max_len
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'#'))
}

/// Transform a model-space point into paper space through an unlocked
/// viewport: `paper = center + R(rotation) * ((p - model_center) / N)`.
/// Angles are millidegrees CCW; µm throughout.
pub fn viewport_model_to_paper(vp: &PlanViewport, p: PointUm) -> PointUm {
    let dx = (p.x - vp.model_center_um.x) / vp.scale_denominator as f64;
    let dy = (p.y - vp.model_center_um.y) / vp.scale_denominator as f64;
    let theta = vp.rotation_mdeg as f64 * std::f64::consts::PI / 180_000.0;
    let (s, c) = theta.sin_cos();
    PointUm::new(
        vp.center_um.x + c * dx - s * dy,
        vp.center_um.y + s * dx + c * dy,
    )
}

/// Paper rectangle `(min_x, min_y, max_x, max_y)` of a viewport window.
pub fn viewport_rect_um(vp: &PlanViewport) -> (f64, f64, f64, f64) {
    (
        vp.center_um.x - vp.width_um / 2.0,
        vp.center_um.y - vp.height_um / 2.0,
        vp.center_um.x + vp.width_um / 2.0,
        vp.center_um.y + vp.height_um / 2.0,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanCounts {
    pub total: i64,
    pub confirmed: i64,
    pub proposed: i64,
    pub lines: i64,
    pub polylines: i64,
    pub arcs: i64,
    pub circles: i64,
    pub ellipses: i64,
    pub splines: i64,
    pub texts: i64,
}

impl PlanDoc {
    /// Model-space entity by id (schema-9 callers). Use `any_entity` for
    /// lookups across model space and all sheets.
    pub fn entity(&self, id: &str) -> Option<&PlanEntity> {
        self.entities.iter().find(|e| e.id == id)
    }

    pub fn any_entity(&self, id: &str) -> Option<&PlanEntity> {
        self.all_entities().find(|e| e.id == id)
    }

    pub fn all_entities(&self) -> impl Iterator<Item = &PlanEntity> {
        self.entities
            .iter()
            .chain(self.sheets.iter().flat_map(|s| s.entities.iter()))
    }

    pub fn sheet(&self, id: &str) -> Option<&PlanSheet> {
        self.sheets.iter().find(|s| s.id == id)
    }

    /// Counts over **all** entities (model + every sheet's paper entities),
    /// matching the schema-10 report aggregate rule.
    pub fn counts(&self) -> PlanCounts {
        let mut c = PlanCounts {
            total: 0,
            confirmed: 0,
            proposed: 0,
            lines: 0,
            polylines: 0,
            arcs: 0,
            circles: 0,
            ellipses: 0,
            splines: 0,
            texts: 0,
        };
        for e in self.all_entities() {
            c.total += 1;
            match e.state.as_str() {
                "confirmed" => c.confirmed += 1,
                "proposed" => c.proposed += 1,
                _ => {}
            }
            match e.kind.as_str() {
                "line" => c.lines += 1,
                "polyline" => c.polylines += 1,
                "arc" => c.arcs += 1,
                "circle" => c.circles += 1,
                "ellipse" => c.ellipses += 1,
                "spline" => c.splines += 1,
                "text" => c.texts += 1,
                _ => {}
            }
        }
        c
    }
}

fn parse_plan_layer(v: &Value, index: usize) -> Result<PlanLayer, String> {
    let what = format!("plan.layers[{}]", index);
    req_object(v, &what)?;
    Ok(PlanLayer {
        name: req_str(v, "name", &what)?,
        color: req_str(v, "color", &what)?,
        lineweight_mm: req_f64(v, "lineweight_mm", &what)?,
        linetype: req_str(v, "linetype", &what)?,
        visible: req_bool(v, "visible", &what)?,
        locked: req_bool(v, "locked", &what)?,
    })
}

fn parse_plan_entity_at(v: &Value, what: &str) -> Result<PlanEntity, String> {
    req_object(v, what)?;
    let id = req_str(v, "id", what)?;
    let kind = req_str(v, "kind", what)?;
    let layer = req_str(v, "layer", what)?;
    let state = req_str(v, "state", what)?;
    let provenance = req_str(v, "provenance", what)?;
    let sensed_id = req_str(v, "sensed_id", what)?;
    let residual_um = req_f64(v, "residual_um", what)?;
    let confidence = req_f64(v, "confidence", what)?;
    let mut e = PlanEntity {
        id,
        kind: kind.clone(),
        layer,
        state,
        provenance,
        sensed_id,
        residual_um,
        confidence,
        a_um: None,
        b_um: None,
        points_um: Vec::new(),
        bulges_mdeg: Vec::new(),
        closed: None,
        center_um: None,
        radius_um: None,
        major_radius_um: None,
        minor_radius_um: None,
        start_mdeg: None,
        sweep_mdeg: None,
        control_points_um: Vec::new(),
        degree: None,
        position_um: None,
        height_um: None,
        rotation_mdeg: None,
        text: None,
    };
    // The plan's entity struct is flat: every kind's fields are materialised
    // in the JSON. Require the kind-specific fields for the entity's kind.
    match kind.as_str() {
        "line" => {
            e.a_um = Some(req_point(v, "a_um", what)?);
            e.b_um = Some(req_point(v, "b_um", what)?);
        }
        "polyline" => {
            e.points_um = req_points(v, "points_um", what)?;
            e.bulges_mdeg = opt_i64_array(v, "bulges_mdeg", what)?;
            e.closed = Some(req_bool(v, "closed", what)?);
        }
        "arc" => {
            e.center_um = Some(req_point(v, "center_um", what)?);
            e.radius_um = Some(req_f64(v, "radius_um", what)?);
            e.start_mdeg = Some(req_f64(v, "start_mdeg", what)?);
            e.sweep_mdeg = Some(req_f64(v, "sweep_mdeg", what)?);
        }
        "circle" => {
            e.center_um = Some(req_point(v, "center_um", what)?);
            e.radius_um = Some(req_f64(v, "radius_um", what)?);
        }
        "ellipse" => {
            e.center_um = Some(req_point(v, "center_um", what)?);
            e.major_radius_um = Some(req_f64(v, "major_radius_um", what)?);
            e.minor_radius_um = Some(req_f64(v, "minor_radius_um", what)?);
            e.rotation_mdeg = Some(req_f64(v, "rotation_mdeg", what)?);
            e.start_mdeg = Some(req_f64(v, "start_mdeg", what)?);
            e.sweep_mdeg = Some(req_f64(v, "sweep_mdeg", what)?);
        }
        "spline" => {
            e.control_points_um = req_points(v, "control_points_um", what)?;
            e.degree = Some(req_f64(v, "degree", what)?);
            e.closed = Some(req_bool(v, "closed", what)?);
        }
        "text" => {
            e.position_um = Some(req_point(v, "position_um", what)?);
            e.height_um = Some(req_f64(v, "height_um", what)?);
            e.rotation_mdeg = Some(req_f64(v, "rotation_mdeg", what)?);
            e.text = Some(req_str(v, "text", what)?);
        }
        other => {
            return Err(format!(
                "{} ({}): unknown entity kind `{}` (allowed: {})",
                what,
                e.id,
                other,
                ALLOWED_KINDS.join("|")
            ));
        }
    }
    // Unused kind fields are materialised in the flat plan JSON as
    // zero/empty/default (e.g. `center_um: []`, `text: ""`). They are
    // ignored here; only the entity's own kind-specific fields are decoded.
    Ok(e)
}

fn opt_default_i64(v: &Value, key: &str, what: &str, default: i64) -> Result<i64, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(_) => req_i64(v, key, what),
    }
}

fn opt_default_bool(v: &Value, key: &str, what: &str, default: bool) -> Result<bool, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(_) => req_bool(v, key, what),
    }
}

fn parse_plan_viewport_at(v: &Value, what: &str) -> Result<PlanViewport, String> {
    req_object(v, what)?;
    Ok(PlanViewport {
        id: req_str(v, "id", what)?,
        center_um: req_point(v, "center_um", what)?,
        width_um: req_f64(v, "width_um", what)?,
        height_um: req_f64(v, "height_um", what)?,
        model_center_um: req_point(v, "model_center_um", what)?,
        scale_denominator: req_i64(v, "scale_denominator", what)?,
        rotation_mdeg: opt_default_i64(v, "rotation_mdeg", what, 0)?,
        locked: opt_default_bool(v, "locked", what, false)?,
    })
}

fn parse_plan_sheet_at(v: &Value, index: usize) -> Result<PlanSheet, String> {
    let what = format!("plan.sheets[{}]", index);
    req_object(v, &what)?;
    let id = req_str(v, "id", &what)?;
    let name = req_str(v, "name", &what)?;
    let paper = req_field(v, "paper", &what)?;
    let paper_what = format!("{}.paper", what);
    req_object(paper, &paper_what)?;
    let paper_width_um = req_f64(paper, "width_um", &paper_what)?;
    let paper_height_um = req_f64(paper, "height_um", &paper_what)?;
    let entities_v = req_field(v, "entities", &what)?;
    let entities_arr = entities_v
        .as_array()
        .ok_or_else(|| format!("{}: key `entities` must be an array", what))?;
    let mut entities = Vec::with_capacity(entities_arr.len());
    for (j, ev) in entities_arr.iter().enumerate() {
        entities.push(parse_plan_entity_at(
            ev,
            &format!("{}.entities[{}]", what, j),
        )?);
    }
    let viewports_v = req_field(v, "viewports", &what)?;
    let viewports_arr = viewports_v
        .as_array()
        .ok_or_else(|| format!("{}: key `viewports` must be an array", what))?;
    let mut viewports = Vec::with_capacity(viewports_arr.len());
    for (j, vv) in viewports_arr.iter().enumerate() {
        viewports.push(parse_plan_viewport_at(
            vv,
            &format!("{}.viewports[{}]", what, j),
        )?);
    }
    Ok(PlanSheet {
        id,
        name,
        paper_width_um,
        paper_height_um,
        entities,
        viewports,
    })
}

pub fn parse_plan_str(text: &str) -> Result<PlanDoc, String> {
    let root: Value = serde_json::from_str(text).map_err(|e| format!("invalid plan JSON: {}", e))?;
    req_object(&root, "plan")?;
    let schema = req_str(&root, "schema", "plan")?;
    if schema != PLAN_SCHEMA {
        return Err(format!(
            "plan: schema expected `{}`, got `{}`",
            PLAN_SCHEMA, schema
        ));
    }
    let name = req_str(&root, "name", "plan")?;
    let paper = req_field(&root, "paper", "plan")?;
    req_object(paper, "plan.paper")?;
    let paper_width_um = req_f64(paper, "width_um", "plan.paper")?;
    let paper_height_um = req_f64(paper, "height_um", "plan.paper")?;
    let layers_v = req_field(&root, "layers", "plan")?;
    let layers_arr = layers_v
        .as_array()
        .ok_or_else(|| "plan: key `layers` must be an array".to_string())?;
    let mut layers = Vec::with_capacity(layers_arr.len());
    for (i, lv) in layers_arr.iter().enumerate() {
        layers.push(parse_plan_layer(lv, i)?);
    }
    let entities_v = req_field(&root, "entities", "plan")?;
    let entities_arr = entities_v
        .as_array()
        .ok_or_else(|| "plan: key `entities` must be an array".to_string())?;
    let mut entities = Vec::with_capacity(entities_arr.len());
    for (i, ev) in entities_arr.iter().enumerate() {
        entities.push(parse_plan_entity_at(
            ev,
            &format!("plan.entities[{}]", i),
        )?);
    }
    let sheets_v = req_field(&root, "sheets", "plan")?;
    let sheets_arr = sheets_v
        .as_array()
        .ok_or_else(|| "plan: key `sheets` must be an array".to_string())?;
    let mut sheets = Vec::with_capacity(sheets_arr.len());
    for (i, sv) in sheets_arr.iter().enumerate() {
        sheets.push(parse_plan_sheet_at(sv, i)?);
    }
    let next_id = req_i64(&root, "next_id", "plan")?;
    Ok(PlanDoc {
        schema,
        name,
        paper_width_um,
        paper_height_um,
        layers,
        entities,
        sheets,
        next_id,
    })
}

pub fn parse_plan_file(path: &Path) -> Result<PlanDoc, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
    parse_plan_str(&text).map_err(|e| format!("{}: {}", path.display(), e))
}

/// Validate plan structure: states, unique ids/layers, layer references,
/// `next_id` equals max entity suffix + 1.
fn validate_entity_record(
    e: &PlanEntity,
    layer_names: &BTreeSet<String>,
    ids: &mut BTreeSet<String>,
    max_suffix: &mut i64,
    space: &str,
) -> Result<(), String> {
    if !(e.state == "confirmed" || e.state == "proposed") {
        return Err(format!(
            "entity {}: state `{}` is not confirmed|proposed",
            e.id, e.state
        ));
    }
    if !ids.insert(e.id.clone()) {
        return Err(format!("plan has duplicate entity id `{}`", e.id));
    }
    if !layer_names.contains(&e.layer) {
        return Err(format!(
            "entity {} references missing layer `{}`",
            e.id, e.layer
        ));
    }
    let ewhat = format!("{} entity {} ({})", space, e.id, e.kind);
    match e.kind.as_str() {
        "polyline" => {
            if e.points_um.len() < 2 {
                return Err(format!(
                    "{}: polyline needs at least 2 points, got {}",
                    ewhat,
                    e.points_um.len()
                ));
            }
            if e.closed == Some(true) && e.points_um.len() < 3 {
                return Err(format!(
                    "{}: closed polyline needs at least 3 points, got {}",
                    ewhat,
                    e.points_um.len()
                ));
            }
            check_bulges_mdeg(&e.bulges_mdeg, e.points_um.len(), &ewhat)?;
        }
        "ellipse" => {
            check_ellipse_geometry(
                e.major_radius_um.unwrap_or(0.0),
                e.minor_radius_um.unwrap_or(0.0),
                e.sweep_mdeg.unwrap_or(0.0),
                &ewhat,
            )?;
        }
        "spline" => {
            check_spline_geometry(
                e.control_points_um.len(),
                e.degree.unwrap_or(0.0),
                &ewhat,
            )?;
        }
        _ => {}
    }
    let suffix = e
        .id
        .strip_prefix('e')
        .and_then(|s| s.parse::<i64>().ok())
        .ok_or_else(|| format!("entity id `{}` is not of form e<integer>", e.id))?;
    if suffix <= 0 {
        return Err(format!("entity id `{}` suffix must be >= 1", e.id));
    }
    *max_suffix = (*max_suffix).max(suffix);
    Ok(())
}

fn point_in_page(p: PointUm, w: f64, h: f64) -> bool {
    const TOL: f64 = 1e-6;
    p.x >= -TOL && p.y >= -TOL && p.x <= w + TOL && p.y <= h + TOL
}

/// Validate a viewport: token id unique within the sheet, positive window,
/// valid 1:N scale and rotation, rectangle inside the sheet paper.
pub fn validate_viewport(sheet: &PlanSheet, vp: &PlanViewport) -> Result<(), String> {
    let what = format!("sheet {} viewport {}", sheet.id, vp.id);
    if !is_contract_token(&vp.id, 64) {
        return Err(format!("{}: viewport id is not a valid token", what));
    }
    if !(vp.width_um.is_finite() && vp.width_um > 0.0)
        || !(vp.height_um.is_finite() && vp.height_um > 0.0)
    {
        return Err(format!(
            "{}: viewport width/height must be > 0, got {}x{}",
            what, vp.width_um, vp.height_um
        ));
    }
    if vp.scale_denominator <= 0 || vp.scale_denominator > 1_000_000_000 {
        return Err(format!(
            "{}: scale_denominator {} must be in 1..=1000000000",
            what, vp.scale_denominator
        ));
    }
    if vp.rotation_mdeg.unsigned_abs() > 360_000 {
        return Err(format!(
            "{}: rotation_mdeg {} exceeds |360000|",
            what, vp.rotation_mdeg
        ));
    }
    let (min_x, min_y, max_x, max_y) = viewport_rect_um(vp);
    let tol = 1e-6;
    if min_x < -tol
        || min_y < -tol
        || max_x > sheet.paper_width_um + tol
        || max_y > sheet.paper_height_um + tol
    {
        return Err(format!(
            "{}: viewport rectangle ({:.3},{:.3})-({:.3},{:.3}) is outside sheet paper {}x{}",
            what, min_x, min_y, max_x, max_y, sheet.paper_width_um, sheet.paper_height_um
        ));
    }
    Ok(())
}

/// Sheet paper entities must lie within the sheet page (unlike model space).
pub fn validate_sheet_entity_inside_page(sheet: &PlanSheet, e: &PlanEntity) -> Result<(), String> {
    let w = sheet.paper_width_um;
    let h = sheet.paper_height_um;
    let what = format!("sheet {} entity {} ({})", sheet.id, e.id, e.kind);
    let inside = |p: PointUm| point_in_page(p, w, h);
    let mut ok = true;
    match e.kind.as_str() {
        "line" => {
            ok = e.a_um.map(inside).unwrap_or(false) && e.b_um.map(inside).unwrap_or(false);
        }
        "polyline" => {
            ok = !e.points_um.is_empty() && e.points_um.iter().all(|p| inside(*p));
        }
        "text" => {
            ok = e.position_um.map(inside).unwrap_or(false);
        }
        "arc" | "circle" => {
            if let (Some(c), Some(r)) = (e.center_um, e.radius_um) {
                ok = inside(PointUm::new(c.x - r, c.y - r))
                    && inside(PointUm::new(c.x + r, c.y + r));
            } else {
                ok = false;
            }
        }
        "ellipse" => {
            if let (Some(c), Some(r)) = (e.center_um, e.major_radius_um) {
                ok = inside(PointUm::new(c.x - r, c.y - r))
                    && inside(PointUm::new(c.x + r, c.y + r));
            } else {
                ok = false;
            }
        }
        "spline" => {
            ok = !e.control_points_um.is_empty()
                && e.control_points_um.iter().all(|p| inside(*p));
        }
        _ => {}
    }
    if !ok {
        return Err(format!("{}: sheet entity lies outside sheet paper", what));
    }
    Ok(())
}

/// Validate plan structure: states, unique ids/layers, layer references,
/// `next_id` equals max entity suffix + 1, schema-10 sheets/viewports, sheet
/// entity ids unique across model + all sheets and paper entities inside page.
pub fn validate_plan_doc(plan: &PlanDoc) -> Result<(), String> {
    if plan.schema != PLAN_SCHEMA {
        return Err(format!("plan schema `{}` != `{}`", plan.schema, PLAN_SCHEMA));
    }
    if plan.name.trim().is_empty() {
        return Err("plan name is empty".to_string());
    }
    if !(plan.paper_width_um > 0.0 && plan.paper_height_um > 0.0) {
        return Err(format!(
            "plan paper size must be positive, got {}x{} µm",
            plan.paper_width_um, plan.paper_height_um
        ));
    }
    let mut layer_names = BTreeSet::new();
    for l in &plan.layers {
        if l.name.trim().is_empty() {
            return Err("plan layer with empty name".to_string());
        }
        if !layer_names.insert(l.name.clone()) {
            return Err(format!("plan has duplicate layer `{}`", l.name));
        }
    }
    if plan.layers.is_empty() {
        return Err("plan has no layers (contract: always has layer `0` at least)".to_string());
    }
    if plan.sheets.is_empty() {
        return Err("plan has no sheets (contract: at least 1 sheet)".to_string());
    }
    let mut ids = BTreeSet::new();
    let mut max_suffix: i64 = 0;
    for e in &plan.entities {
        validate_entity_record(e, &layer_names, &mut ids, &mut max_suffix, "plan")?;
    }
    let mut sheet_ids = BTreeSet::new();
    for sheet in &plan.sheets {
        if !is_contract_token(&sheet.id, 64) {
            return Err(format!("sheet id `{}` is not a valid token", sheet.id));
        }
        if !sheet_ids.insert(sheet.id.clone()) {
            return Err(format!("plan has duplicate sheet id `{}`", sheet.id));
        }
        if !is_contract_token(&sheet.name, 64) {
            return Err(format!(
                "sheet {} name `{}` is not a valid token",
                sheet.id, sheet.name
            ));
        }
        if !(sheet.paper_width_um.is_finite()
            && sheet.paper_width_um > 0.0
            && sheet.paper_height_um.is_finite()
            && sheet.paper_height_um > 0.0)
        {
            return Err(format!(
                "sheet {} paper size must be positive, got {}x{} µm",
                sheet.id, sheet.paper_width_um, sheet.paper_height_um
            ));
        }
        let mut vp_ids = BTreeSet::new();
        for vp in &sheet.viewports {
            validate_viewport(sheet, vp)?;
            if !vp_ids.insert(vp.id.clone()) {
                return Err(format!(
                    "sheet {} has duplicate viewport id `{}`",
                    sheet.id, vp.id
                ));
            }
        }
        for e in &sheet.entities {
            validate_entity_record(
                e,
                &layer_names,
                &mut ids,
                &mut max_suffix,
                &format!("sheet {}", sheet.id),
            )?;
            validate_sheet_entity_inside_page(sheet, e)?;
        }
    }
    if plan.next_id != max_suffix + 1 {
        return Err(format!(
            "plan.next_id is {} but max entity id suffix is {} (expected {})",
            plan.next_id,
            max_suffix,
            max_suffix + 1
        ));
    }
    Ok(())
}

/// Import contract: every sensed entity becomes a proposed plan entity with
/// provenance "sensed", preserving sensed_id, residual/confidence, layer,
/// kind and geometry.
pub fn check_import_matches_sensed(plan: &PlanDoc, sensed: &SensedDoc) -> Result<(), String> {
    if plan.entities.len() != sensed.entities.len() {
        return Err(format!(
            "plan has {} entities but sensed has {}",
            plan.entities.len(),
            sensed.entities.len()
        ));
    }
    let layer_names: BTreeSet<&str> = plan.layers.iter().map(|l| l.name.as_str()).collect();
    let mut by_sensed: BTreeMap<&str, &crate::model::SensedEntity> = BTreeMap::new();
    for s in &sensed.entities {
        by_sensed.insert(s.sensed_id.as_str(), s);
    }
    let mut seen_plan_sensed = BTreeSet::new();
    for e in &plan.entities {
        if e.state != "proposed" {
            return Err(format!(
                "imported entity {} has state `{}`, expected proposed",
                e.id, e.state
            ));
        }
        if e.provenance != "sensed" {
            return Err(format!(
                "imported entity {} has provenance `{}`, expected sensed",
                e.id, e.provenance
            ));
        }
        let s = by_sensed
            .get(e.sensed_id.as_str())
            .ok_or_else(|| format!("imported entity {} has unknown sensed_id `{}`", e.id, e.sensed_id))?;
        if !seen_plan_sensed.insert(e.sensed_id.clone()) {
            return Err(format!("sensed_id `{}` imported twice", e.sensed_id));
        }
        if e.layer != s.layer {
            return Err(format!(
                "imported entity {} is on layer `{}`, sensed layer is `{}`",
                e.id, e.layer, s.layer
            ));
        }
        if !layer_names.contains(e.layer.as_str()) {
            return Err(format!(
                "imported entity {} layer `{}` missing from plan.layers",
                e.id, e.layer
            ));
        }
        if (e.residual_um - s.residual_um).abs() > 1e-6 {
            return Err(format!(
                "imported entity {} residual_um {} != sensed {}",
                e.id, e.residual_um, s.residual_um
            ));
        }
        if (e.confidence - s.confidence).abs() > 1e-6 {
            return Err(format!(
                "imported entity {} confidence {} != sensed {}",
                e.id, e.confidence, s.confidence
            ));
        }
        e.matches_sensed_geometry(s)?;
    }
    if seen_plan_sensed.len() != sensed.entities.len() {
        return Err(format!(
            "only {} of {} sensed entities were imported",
            seen_plan_sensed.len(),
            sensed.entities.len()
        ));
    }
    Ok(())
}

/// `accept` changes only state (`proposed` -> `confirmed`, idempotent on
/// confirmed ids); ids, geometry, metadata, layers, paper, next_id unchanged.
fn same_sheet_frame(before: &PlanSheet, after: &PlanSheet) -> bool {
    before.id == after.id
        && before.name == after.name
        && before.paper_width_um == after.paper_width_um
        && before.paper_height_um == after.paper_height_um
        && before.viewports == after.viewports
}

fn check_accept_list(
    before: &[PlanEntity],
    after: &[PlanEntity],
    space: &str,
) -> Result<(), String> {
    if before.len() != after.len() {
        return Err(format!(
            "accept changed {} entity count from {} to {}",
            space,
            before.len(),
            after.len()
        ));
    }
    for (b, a) in before.iter().zip(after.iter()) {
        if b.id != a.id {
            return Err(format!(
                "accept reordered/changed ids in {}: {} -> {}",
                space, b.id, a.id
            ));
        }
        if !b.metadata_eq(a) || !b.geometry_eq(a) {
            return Err(format!(
                "accept changed geometry or metadata of entity {} in {} (only state may change)",
                b.id, space
            ));
        }
        match (b.state.as_str(), a.state.as_str()) {
            ("proposed", "confirmed") | ("confirmed", "confirmed") => {}
            ("proposed", "proposed") => {
                return Err(format!(
                    "entity {} in {} is still proposed after accept --all",
                    b.id, space
                ));
            }
            (bs, as_) => {
                return Err(format!(
                    "entity {} in {} state changed from `{}` to `{}`, expected confirmed",
                    b.id, space, bs, as_
                ));
            }
        }
    }
    Ok(())
}

pub fn check_accept_only(before: &PlanDoc, after: &PlanDoc) -> Result<(), String> {
    if before.name != after.name
        || before.paper_width_um != after.paper_width_um
        || before.paper_height_um != after.paper_height_um
        || before.next_id != after.next_id
        || before.layers != after.layers
    {
        return Err("accept changed plan header/layers/next_id".to_string());
    }
    if before.sheets.len() != after.sheets.len() {
        return Err(format!(
            "accept changed sheet count from {} to {}",
            before.sheets.len(),
            after.sheets.len()
        ));
    }
    check_accept_list(&before.entities, &after.entities, "model space")?;
    for (bs, as_) in before.sheets.iter().zip(after.sheets.iter()) {
        if !same_sheet_frame(bs, as_) {
            return Err(format!(
                "accept changed sheet {} id/name/paper/viewports",
                bs.id
            ));
        }
        check_accept_list(&bs.entities, &as_.entities, &format!("sheet {}", bs.id))?;
    }
    Ok(())
}

fn check_shift_list(
    before: &[PlanEntity],
    after: &[PlanEntity],
    id: &str,
    expected_target: &PlanEntity,
    dx: f64,
    dy: f64,
    space: &str,
    found: &mut usize,
) -> Result<(), String> {
    if before.len() != after.len() {
        return Err(format!(
            "move changed {} entity count from {} to {}",
            space,
            before.len(),
            after.len()
        ));
    }
    for (b, a) in before.iter().zip(after.iter()) {
        if b.id != a.id {
            return Err(format!(
                "move reordered/changed ids in {}: {} -> {}",
                space, b.id, a.id
            ));
        }
        if b.id == id {
            *found += 1;
            if !expected_target.geometry_eq(a) {
                return Err(format!(
                    "entity {} geometry after move is not the before geometry shifted by ({}, {}) µm: expected {:?}, got {:?}",
                    id, dx, dy, expected_target, a
                ));
            }
            if a.state != b.state
                || a.layer != b.layer
                || a.provenance != b.provenance
                || a.sensed_id != b.sensed_id
            {
                return Err(format!(
                    "move changed state/layer/provenance of target entity {}",
                    id
                ));
            }
        } else if a != b {
            return Err(format!(
                "move by ({}, {}) changed non-target entity {} in {}",
                dx, dy, b.id, space
            ));
        }
    }
    Ok(())
}

/// Check `after` equals `before` with only entity `id` translated by (dx, dy)
/// in its own space (model or a sheet's paper entities). All other entities
/// (including state), sheet frames/viewports and plan header must be unchanged.
pub fn check_shift(
    before: &PlanDoc,
    after: &PlanDoc,
    id: &str,
    dx: f64,
    dy: f64,
) -> Result<(), String> {
    if before.name != after.name
        || before.paper_width_um != after.paper_width_um
        || before.paper_height_um != after.paper_height_um
        || before.next_id != after.next_id
        || before.layers != after.layers
    {
        return Err("move changed plan header/layers/next_id".to_string());
    }
    if before.sheets.len() != after.sheets.len() {
        return Err(format!(
            "move changed sheet count from {} to {}",
            before.sheets.len(),
            after.sheets.len()
        ));
    }
    for (bs, as_) in before.sheets.iter().zip(after.sheets.iter()) {
        if !same_sheet_frame(bs, as_) {
            return Err(format!(
                "move changed sheet {} id/name/paper/viewports",
                bs.id
            ));
        }
    }
    let target = before
        .any_entity(id)
        .ok_or_else(|| format!("move target `{}` not present in before plan", id))?;
    let expected_target = target.shifted_clone(dx, dy)?;
    let mut found = 0usize;
    check_shift_list(
        &before.entities,
        &after.entities,
        id,
        &expected_target,
        dx,
        dy,
        "model space",
        &mut found,
    )?;
    for (bs, as_) in before.sheets.iter().zip(after.sheets.iter()) {
        check_shift_list(
            &bs.entities,
            &as_.entities,
            id,
            &expected_target,
            dx,
            dy,
            &format!("sheet {}", bs.id),
            &mut found,
        )?;
    }
    if found != 1 {
        return Err(format!(
            "move target `{}` appeared {} times in before plan (expected once)",
            id, found
        ));
    }
    Ok(())
}

/// Check an `add-line` result: previous entities unchanged, exactly one new
/// confirmed line on `layer` with endpoints matching `a`/`b` in either
/// orientation. Returns the new entity id.
pub fn check_add_line(
    before: &PlanDoc,
    after: &PlanDoc,
    layer: &str,
    a: PointUm,
    b: PointUm,
) -> Result<String, String> {
    if before.name != after.name
        || before.paper_width_um != after.paper_width_um
        || before.paper_height_um != after.paper_height_um
        || before.layers != after.layers
        || before.sheets != after.sheets
    {
        return Err("add-line changed plan header/layers/sheets".to_string());
    }
    if after.next_id != before.next_id + 1 {
        return Err(format!(
            "add-line should advance next_id from {} to {}, got {}",
            before.next_id,
            before.next_id + 1,
            after.next_id
        ));
    }
    if after.entities.len() != before.entities.len() + 1 {
        return Err(format!(
            "add-line should add exactly 1 entity ({} -> {}), got {}",
            before.entities.len(),
            before.entities.len() + 1,
            after.entities.len()
        ));
    }
    for b_e in &before.entities {
        let a_e = after
            .entity(&b_e.id)
            .ok_or_else(|| format!("add-line removed entity {}", b_e.id))?;
        if a_e != b_e {
            return Err(format!(
                "add-line changed existing entity {} (state or geometry)",
                b_e.id
            ));
        }
    }
    let new_entities: Vec<&PlanEntity> = after
        .entities
        .iter()
        .filter(|e| before.entity(&e.id).is_none())
        .collect();
    if new_entities.len() != 1 {
        return Err(format!(
            "add-line should create exactly 1 new id, found {}",
            new_entities.len()
        ));
    }
    let n = new_entities[0];
    if n.kind != "line" {
        return Err(format!("add-line created kind `{}`, expected line", n.kind));
    }
    if n.layer != layer {
        return Err(format!(
            "add-line created entity on layer `{}`, expected `{}`",
            n.layer, layer
        ));
    }
    if n.state != "confirmed" {
        return Err(format!(
            "add-line created entity {} in state `{}`, expected confirmed",
            n.id, n.state
        ));
    }
    let seg = n
        .line_seg()
        .ok_or_else(|| format!("add-line entity {} has no line endpoints", n.id))?;
    if !seg.endpoints_match(a, b, 1e-6) {
        return Err(format!(
            "add-line entity {} endpoints ({:?}, {:?}) do not match requested ({:?}, {:?})",
            n.id, seg.a, seg.b, a, b
        ));
    }
    Ok(n.id.clone())
}

// ---------------------------------------------------------------------------
// Synthetic truth JSON (format is sensor-defined; parser is deliberately tolerant)
// ---------------------------------------------------------------------------

/// Parse line ground truth from the sensor's `truth.json`.
///
/// Accepted shapes (in priority order):
/// - `{ "lines": [...] }` or top-level array of line objects;
/// - `{ "entities": [...] }` (sensed-like; non-line entities ignored);
/// - the same under `{ "truth": { ... } }`.
///
/// Each line object may use `a_um`/`b_um`, `a_mm`/`b_mm`, `a`/`b`
/// (`[x,y]` or `{x,y}`), or `x1_um,y1_um,x2_um,y2_um` / `x1,y1,x2,y2`.
/// `units: "mm"` scales generic `a`/`b`/`x1`.. values by 1000.
pub fn parse_truth_lines(doc: &Value) -> Result<Vec<LineSeg>, String> {
    let (container, units_mm) = truth_container(doc)?;
    let scale = if units_mm { 1000.0 } else { 1.0 };
    let (arr, from_entities) = match container {
        TruthContainer::Lines(a) => (a, false),
        TruthContainer::Entities(a) => (a, true),
    };
    let mut out = Vec::new();
    for (i, item) in arr.iter().enumerate() {
        let what = format!("truth{}[{}]", if from_entities { ".entities" } else { ".lines" }, i);
        if !item.is_object() {
            return Err(format!("{}: expected object", what));
        }
        if from_entities {
            if let Some(k) = item.get("kind").and_then(|k| k.as_str()) {
                if k != "line" {
                    continue;
                }
            }
        }
        let seg = parse_truth_line(item, scale, &what)?;
        if seg.length_um() < 1e-6 {
            return Err(format!("{}: degenerate zero-length truth line", what));
        }
        out.push(seg);
    }
    Ok(out)
}

enum TruthContainer<'a> {
    Lines(&'a Vec<Value>),
    Entities(&'a Vec<Value>),
}

fn truth_container(doc: &Value) -> Result<(TruthContainer<'_>, bool), String> {
    let (node, base) = if let Some(inner) = doc.get("truth").filter(|v| v.is_object()) {
        (inner, "truth")
    } else {
        (doc, "truth")
    };
    let units_mm = match node.get("units").and_then(|u| u.as_str()) {
        Some("mm") => true,
        Some("um") | Some("µm") | Some("micrometre") | Some("micrometer") | None => false,
        Some(other) => return Err(format!("{}: unknown units `{}`", base, other)),
    };
    if let Some(lines) = node.get("lines") {
        let arr = lines
            .as_array()
            .ok_or_else(|| format!("{}.lines: must be an array", base))?;
        return Ok((TruthContainer::Lines(arr), units_mm));
    }
    if let Some(entities) = node.get("entities") {
        let arr = entities
            .as_array()
            .ok_or_else(|| format!("{}.entities: must be an array", base))?;
        return Ok((TruthContainer::Entities(arr), units_mm));
    }
    if let Some(arr) = doc.as_array() {
        return Ok((TruthContainer::Lines(arr), units_mm));
    }
    Err(format!(
        "{}: cannot find a `lines` or `entities` array in truth JSON",
        base
    ))
}

fn truth_num(obj: &Value, key: &str, scale: f64, what: &str) -> Result<f64, String> {
    let v = req_field(obj, key, what)?
        .as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("{}: key `{}` must be a finite number", what, key))?;
    Ok(v * scale)
}

fn truth_point(obj: &Value, key: &str, scale: f64, what: &str) -> Result<PointUm, String> {
    let v = req_field(obj, key, what)?;
    let mut p = parse_point_value(v, &format!("{}: key `{}`", what, key))?;
    p.x *= scale;
    p.y *= scale;
    Ok(p)
}

fn parse_truth_line(obj: &Value, scale: f64, what: &str) -> Result<LineSeg, String> {
    if obj.get("a_um").is_some() && obj.get("b_um").is_some() {
        return Ok(LineSeg::new(
            truth_point(obj, "a_um", 1.0, what)?,
            truth_point(obj, "b_um", 1.0, what)?,
        ));
    }
    if obj.get("a_mm").is_some() && obj.get("b_mm").is_some() {
        return Ok(LineSeg::new(
            truth_point(obj, "a_mm", 1000.0, what)?,
            truth_point(obj, "b_mm", 1000.0, what)?,
        ));
    }
    if obj.get("a").is_some() && obj.get("b").is_some() {
        return Ok(LineSeg::new(
            truth_point(obj, "a", scale, what)?,
            truth_point(obj, "b", scale, what)?,
        ));
    }
    if obj.get("x1_um").is_some()
        && obj.get("y1_um").is_some()
        && obj.get("x2_um").is_some()
        && obj.get("y2_um").is_some()
    {
        return Ok(LineSeg::new(
            PointUm::new(
                truth_num(obj, "x1_um", 1.0, what)?,
                truth_num(obj, "y1_um", 1.0, what)?,
            ),
            PointUm::new(
                truth_num(obj, "x2_um", 1.0, what)?,
                truth_num(obj, "y2_um", 1.0, what)?,
            ),
        ));
    }
    if obj.get("x1").is_some()
        && obj.get("y1").is_some()
        && obj.get("x2").is_some()
        && obj.get("y2").is_some()
    {
        return Ok(LineSeg::new(
            PointUm::new(
                truth_num(obj, "x1", scale, what)?,
                truth_num(obj, "y1", scale, what)?,
            ),
            PointUm::new(
                truth_num(obj, "x2", scale, what)?,
                truth_num(obj, "y2", scale, what)?,
            ),
        ));
    }
    Err(format!(
        "{}: line has no recognised endpoint keys (a_um/b_um, a/b, x1_um.. or x1..)",
        what
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const SENSED_SAMPLE: &str = r#"{
      "schema": "scarpa.sensed/1",
      "source": { "kind": "dxf", "name": "fixture.dxf", "sha256": "" },
      "paper": { "width_um": 420000, "height_um": 297000, "calibration": "known", "note": "declared A3" },
      "entities": [
        { "sensed_id": "s1", "kind": "line", "layer": "0", "a_um": [0, 0], "b_um": [100000, 0],
          "residual_um": 0.0, "confidence": 1.0 },
        { "sensed_id": "s2", "kind": "polyline", "layer": "0",
          "points_um": [[0, 0], [100000, 0], [100000, 50000]], "closed": false,
          "residual_um": 0.0, "confidence": 1.0 },
        { "sensed_id": "s3", "kind": "arc", "layer": "WALLS", "center_um": [50000, 50000],
          "radius_um": 20000, "start_mdeg": 0, "sweep_mdeg": 90000,
          "residual_um": 0.0, "confidence": 1.0 },
        { "sensed_id": "s4", "kind": "circle", "layer": "0", "center_um": [50000, 50000],
          "radius_um": 20000, "residual_um": 0.0, "confidence": 1.0 },
        { "sensed_id": "s5", "kind": "text", "layer": "0", "position_um": [10000, 10000],
          "height_um": 3500, "rotation_mdeg": 0, "text": "KITCHEN",
          "residual_um": 0.0, "confidence": 1.0 }
      ]
    }"#;

    fn line(a: (f64, f64), b: (f64, f64)) -> LineSeg {
        LineSeg::new(PointUm::new(a.0, a.1), PointUm::new(b.0, b.1))
    }

    #[test]
    fn parses_sensed_contract_sample() {
        let doc = parse_sensed_str(SENSED_SAMPLE).unwrap();
        validate_sensed_doc(&doc).unwrap();
        assert_eq!(doc.schema, "scarpa.sensed/1");
        assert_eq!(doc.paper_width_um, 420000.0);
        assert_eq!(doc.calibration, "known");
        assert_eq!(doc.entities.len(), 5);
        assert_eq!(doc.entities[0].line_seg(), Some(line((0.0, 0.0), (100000.0, 0.0))));
        assert_eq!(doc.entities[1].points_um.len(), 3);
        assert_eq!(doc.entities[1].closed, Some(false));
        assert_eq!(doc.entities[2].sweep_mdeg, Some(90000.0));
        assert_eq!(doc.entities[3].radius_um, Some(20000.0));
        assert_eq!(doc.entities[4].text.as_deref(), Some("KITCHEN"));
    }

    #[test]
    fn sensed_validation_rejects_bad_schema_kind_and_bounds() {
        let bad_schema = SENSED_SAMPLE.replacen("scarpa.sensed/1", "scarpa.sensed/9", 1);
        assert!(parse_sensed_str(&bad_schema).unwrap_err().contains("schema"));
        let bad_kind = SENSED_SAMPLE.replacen("\"kind\": \"circle\"", "\"kind\": \"door\"", 1);
        assert!(parse_sensed_str(&bad_kind).unwrap_err().contains("unknown entity kind"));
        // Missing kind-specific field for circle.
        let missing_radius = SENSED_SAMPLE.replacen(
            "\"kind\": \"circle\", \"layer\": \"0\", \"center_um\": [50000, 50000],\n          \"radius_um\": 20000,",
            "\"kind\": \"circle\", \"layer\": \"0\", \"center_um\": [50000, 50000],",
            1,
        );
        assert!(parse_sensed_str(&missing_radius).unwrap_err().contains("radius_um"));

        let mut doc = parse_sensed_str(SENSED_SAMPLE).unwrap();
        doc.entities[0].confidence = 1.2;
        assert!(validate_sensed_doc(&doc).unwrap_err().contains("confidence"));
        let mut doc = parse_sensed_str(SENSED_SAMPLE).unwrap();
        doc.entities[0].residual_um = -1.0;
        assert!(validate_sensed_doc(&doc).unwrap_err().contains("residual_um"));
        let mut doc = parse_sensed_str(SENSED_SAMPLE).unwrap();
        doc.calibration = "guessed".into();
        assert!(validate_sensed_doc(&doc).unwrap_err().contains("calibration"));
    }

    #[test]
    fn parses_plan_sample_and_validates_next_id() {
        let plan_text = r##"{
          "schema": "scarpa.plan/1",
          "name": "paper-loop",
          "paper": { "width_um": 420000, "height_um": 297000 },
          "layers": [
            { "name": "0", "color": "#1B222A", "lineweight_mm": 0.25, "linetype": "continuous",
              "visible": true, "locked": false }
          ],
          "entities": [
            { "id": "e1", "kind": "line", "layer": "0", "state": "proposed", "provenance": "sensed",
              "sensed_id": "s1", "residual_um": 0.0, "confidence": 1.0,
              "a_um": [0, 0], "b_um": [100000, 0] }
          ],
          "sheets": [
            { "id": "layout1", "name": "Layout1",
              "paper": { "width_um": 420000, "height_um": 297000 },
              "entities": [],
              "viewports": [
                { "id": "vp1", "center_um": [210000, 148500], "width_um": 420000,
                  "height_um": 297000, "model_center_um": [210000, 148500],
                  "scale_denominator": 1, "rotation_mdeg": 0, "locked": false }
              ] }
          ],
          "next_id": 2
        }"##;
        let plan = parse_plan_str(plan_text).unwrap();
        validate_plan_doc(&plan).unwrap();
        assert_eq!(plan.counts().proposed, 1);
        assert_eq!(plan.counts().lines, 1);
        assert_eq!(plan.entity("e1").unwrap().line_seg(), Some(line((0.0, 0.0), (100000.0, 0.0))));

        let bad_next = plan_text.replace("\"next_id\": 2", "\"next_id\": 3");
        let plan = parse_plan_str(&bad_next).unwrap();
        assert!(validate_plan_doc(&plan).unwrap_err().contains("next_id"));
        let bad_state = plan_text.replace("\"state\": \"proposed\"", "\"state\": \"maybe\"");
        let plan = parse_plan_str(&bad_state).unwrap();
        assert!(validate_plan_doc(&plan).unwrap_err().contains("state"));
        let bad_layer = plan_text.replace("\"layer\": \"0\", \"state\"", "\"layer\": \"WALLS\", \"state\"");
        let plan = parse_plan_str(&bad_layer).unwrap();
        assert!(validate_plan_doc(&plan).unwrap_err().contains("missing layer"));
    }

    #[test]
    fn truth_parser_accepts_lines_entities_and_mm_units() {
        let v: Value = serde_json::from_str(
            r#"{"lines": [{"a_um": [0, 0], "b_um": [100000, 0]}]}"#,
        )
        .unwrap();
        assert_eq!(parse_truth_lines(&v).unwrap(), vec![line((0.0, 0.0), (100000.0, 0.0))]);

        let v: Value = serde_json::from_str(
            r#"{"entities": [
                {"sensed_id": "s1", "kind": "line", "a_um": [0, 0], "b_um": [1000, 0]},
                {"sensed_id": "s2", "kind": "circle", "center_um": [0, 0], "radius_um": 5}
            ]}"#,
        )
        .unwrap();
        assert_eq!(parse_truth_lines(&v).unwrap().len(), 1);

        let v: Value = serde_json::from_str(
            r#"{"truth": {"units": "mm", "lines": [{"a": [1, 2], "b": [3, 2]}]}}"#,
        )
        .unwrap();
        assert_eq!(parse_truth_lines(&v).unwrap(), vec![line((1000.0, 2000.0), (3000.0, 2000.0))]);

        let v: Value = serde_json::from_str(
            r#"{"entities": [{"a_um": [0, 0], "b_um": [10, 0]}]}"#,
        )
        .unwrap();
        assert_eq!(parse_truth_lines(&v).unwrap().len(), 1);

        let v: Value = serde_json::from_str(r#"{"lines": [{"a_mm": [0, 0], "b_mm": [1, 0]}]}"#).unwrap();
        assert_eq!(parse_truth_lines(&v).unwrap(), vec![line((0.0, 0.0), (1000.0, 0.0))]);

        let v: Value = serde_json::from_str(r#"{"lines": [{"a": [0, 0], "b": [0, 0]}]}"#).unwrap();
        assert!(parse_truth_lines(&v).unwrap_err().contains("degenerate"));
        let v: Value = serde_json::from_str(r#"{"nothing": true}"#).unwrap();
        assert!(parse_truth_lines(&v).is_err());
    }

    fn plan_with(entities: &str, next_id: i64) -> PlanDoc {
        let text = format!(
            r##"{{
              "schema": "scarpa.plan/1", "name": "t",
              "paper": {{ "width_um": 420000, "height_um": 297000 }},
              "layers": [{{"name": "0", "color": "#1B222A", "lineweight_mm": 0.25,
                "linetype": "continuous", "visible": true, "locked": false}}],
              "entities": [{}],
              "sheets": [{{"id":"layout1","name":"Layout1",
                "paper":{{"width_um":420000,"height_um":297000}},
                "entities":[],
                "viewports":[{{"id":"vp1","center_um":[210000,148500],
                  "width_um":420000,"height_um":297000,
                  "model_center_um":[210000,148500],"scale_denominator":1,
                  "rotation_mdeg":0,"locked":false}}]}}],
              "next_id": {}
            }}"##,
            entities, next_id
        );
        parse_plan_str(&text).unwrap()
    }

    #[test]
    fn check_accept_only_detects_non_state_mutation() {
        let a = plan_with(
            r#"{"id":"e1","kind":"line","layer":"0","state":"proposed","provenance":"sensed",
                "sensed_id":"s1","residual_um":0.0,"confidence":1.0,
                "a_um":[0,0],"b_um":[100000,0]}"#,
            2,
        );
        let b = plan_with(
            r#"{"id":"e1","kind":"line","layer":"0","state":"confirmed","provenance":"sensed",
                "sensed_id":"s1","residual_um":0.0,"confidence":1.0,
                "a_um":[0,0],"b_um":[100000,0]}"#,
            2,
        );
        check_accept_only(&a, &b).unwrap();
        let c = plan_with(
            r#"{"id":"e1","kind":"line","layer":"0","state":"confirmed","provenance":"sensed",
                "sensed_id":"s1","residual_um":0.0,"confidence":1.0,
                "a_um":[0,0],"b_um":[100001,0]}"#,
            2,
        );
        assert!(check_accept_only(&a, &c).unwrap_err().contains("geometry"));
    }

    #[test]
    fn check_shift_handles_line_polyline_arc_circle_text() {
        let cases = [
            // (kind, geometry prefix, expected prefix after +100, -50)
            ("line", r#""a_um":[0,0],"b_um":[1000,0]"#),
            ("polyline", r#""points_um":[[0,0],[1000,0]],"closed":false"#),
            ("arc", r#""center_um":[0,0],"radius_um":500,"start_mdeg":0,"sweep_mdeg":90000"#),
            ("circle", r#""center_um":[0,0],"radius_um":500"#),
            ("text", r#""position_um":[0,0],"height_um":3500,"rotation_mdeg":0,"text":"A""#),
        ];
        for (kind, geom) in cases {
            let mk = |dx: f64, dy: f64| {
                let moved = match kind {
                    "line" => format!(r#""a_um":[{},{}],"b_um":[{},{}]"#, dx, dy, 1000.0 + dx, dy),
                    "polyline" => format!(r#""points_um":[[{},{}],[{},{}]],"closed":false"#, dx, dy, 1000.0 + dx, dy),
                    "arc" | "circle" => format!(
                        r#""center_um":[{},{}],"radius_um":500{}"#,
                        dx,
                        dy,
                        if kind == "arc" { r#","start_mdeg":0,"sweep_mdeg":90000"# } else { "" }
                    ),
                    "text" => format!(
                        r#""position_um":[{},{}],"height_um":3500,"rotation_mdeg":0,"text":"A""#,
                        dx, dy
                    ),
                    _ => unreachable!(),
                };
                plan_with(
                    &format!(
                        r#"{{"id":"e1","kind":"{}","layer":"0","state":"confirmed","provenance":"declared",
                            "sensed_id":"","residual_um":0.0,"confidence":1.0,{}}}"#,
                        kind, moved
                    ),
                    2,
                )
            };
            let _ = geom;
            let before = mk(0.0, 0.0);
            let after = mk(100.0, -50.0);
            check_shift(&before, &after, "e1", 100.0, -50.0).unwrap();
            assert!(check_shift(&before, &after, "e1", 100.0, -49.0)
                .unwrap_err()
                .contains("shifted"));
        }
    }

    #[test]
    fn check_shift_rejects_change_to_other_entity() {
        let base = plan_with(
            r#"{"id":"e1","kind":"line","layer":"0","state":"confirmed","provenance":"declared",
                "sensed_id":"","residual_um":0.0,"confidence":1.0,"a_um":[0,0],"b_um":[1000,0]}"#,
            2,
        );
        let after = plan_with(
            r#"{"id":"e1","kind":"line","layer":"0","state":"confirmed","provenance":"declared",
                "sensed_id":"","residual_um":0.0,"confidence":1.0,"a_um":[10,0],"b_um":[1010,0]}"#,
            2,
        );
        assert!(check_shift(&base, &after, "e1", 11.0, 0.0)
            .unwrap_err()
            .contains("shifted"));
    }

    #[test]
    fn check_add_line_validates_new_confirmed_entity() {
        let base = plan_with(
            r#"{"id":"e1","kind":"line","layer":"0","state":"confirmed","provenance":"declared",
                "sensed_id":"","residual_um":0.0,"confidence":1.0,"a_um":[0,0],"b_um":[1000,0]}"#,
            2,
        );
        let after = plan_with(
            r#"{"id":"e1","kind":"line","layer":"0","state":"confirmed","provenance":"declared",
                "sensed_id":"","residual_um":0.0,"confidence":1.0,"a_um":[0,0],"b_um":[1000,0]},
               {"id":"e2","kind":"line","layer":"WALLS","state":"confirmed","provenance":"declared",
                "sensed_id":"","residual_um":0.0,"confidence":1.0,"a_um":[5000,0],"b_um":[5000,5000]}"#,
            3,
        );
        // Base plan lacks layer WALLS, so structure validation would reject it;
        // check_add_line only inspects entities, as intended.
        let id = check_add_line(
            &base,
            &after,
            "WALLS",
            PointUm::new(5000.0, 5000.0),
            PointUm::new(5000.0, 0.0),
        )
        .unwrap();
        assert_eq!(id, "e2");
        assert!(check_add_line(&base, &after, "0", PointUm::new(5000.0, 0.0), PointUm::new(5000.0, 5000.0))
            .unwrap_err()
            .contains("layer"));
    }

    const SENSED_CURVES_SAMPLE: &str = r#"{
      "schema": "scarpa.sensed/1",
      "source": { "kind": "dxf", "name": "curves.dxf", "sha256": "" },
      "paper": { "width_um": 420000, "height_um": 297000, "calibration": "known", "note": "A3" },
      "entities": [
        { "sensed_id": "s1", "kind": "polyline", "layer": "0",
          "points_um": [[0, 0], [10000, 0], [10000, 10000]], "closed": false,
          "bulges_mdeg": [90000, 0, 0],
          "residual_um": 0.0, "confidence": 1.0 },
        { "sensed_id": "s2", "kind": "ellipse", "layer": "0",
          "center_um": [50000, 50000], "major_radius_um": 20000,
          "minor_radius_um": 10000, "rotation_mdeg": 15000,
          "start_mdeg": 0, "sweep_mdeg": 360000,
          "residual_um": 0.0, "confidence": 1.0 },
        { "sensed_id": "s3", "kind": "spline", "layer": "0",
          "control_points_um": [[0, 0], [10000, 20000], [20000, 0], [30000, 20000]],
          "degree": 3, "closed": false,
          "residual_um": 0.0, "confidence": 1.0 }
      ]
    }"#;

    #[test]
    fn parses_sensed_curves_sample_and_validates_new_fields() {
        let doc = parse_sensed_str(SENSED_CURVES_SAMPLE).unwrap();
        validate_sensed_doc(&doc).unwrap();
        assert_eq!(doc.entities[0].bulges_mdeg, vec![90000, 0, 0]);
        assert_eq!(doc.entities[1].major_radius_um, Some(20000.0));
        assert_eq!(doc.entities[1].minor_radius_um, Some(10000.0));
        assert_eq!(doc.entities[1].sweep_mdeg, Some(360000.0));
        assert_eq!(doc.entities[2].control_points_um.len(), 4);
        assert_eq!(doc.entities[2].degree, Some(3.0));
        assert_eq!(doc.entities[2].closed, Some(false));

        // Old polyline JSON without bulges_mdeg defaults to empty/straight.
        let old = SENSED_CURVES_SAMPLE.replace(
            ",\n          \"bulges_mdeg\": [90000, 0, 0]",
            "",
        );
        let doc = parse_sensed_str(&old).unwrap();
        assert!(doc.entities[0].bulges_mdeg.is_empty());
        validate_sensed_doc(&doc).unwrap();

        // Bulge length mismatch, full-turn bulge, bad ellipse radii/sweep,
        // spline degree > points-1.
        let mut bad = parse_sensed_str(SENSED_CURVES_SAMPLE).unwrap();
        bad.entities[0].bulges_mdeg = vec![90000];
        assert!(validate_sensed_doc(&bad).unwrap_err().contains("bulges_mdeg"));
        let mut bad = parse_sensed_str(SENSED_CURVES_SAMPLE).unwrap();
        bad.entities[0].bulges_mdeg = vec![360000, 0, 0];
        assert!(validate_sensed_doc(&bad).unwrap_err().contains("angle"));
        let mut bad = parse_sensed_str(SENSED_CURVES_SAMPLE).unwrap();
        bad.entities[1].minor_radius_um = Some(25000.0);
        assert!(validate_sensed_doc(&bad).unwrap_err().contains("minor"));
        let mut bad = parse_sensed_str(SENSED_CURVES_SAMPLE).unwrap();
        bad.entities[1].sweep_mdeg = Some(360001.0);
        assert!(validate_sensed_doc(&bad).unwrap_err().contains("sweep"));
        let mut bad = parse_sensed_str(SENSED_CURVES_SAMPLE).unwrap();
        bad.entities[2].degree = Some(4.0);
        assert!(validate_sensed_doc(&bad).unwrap_err().contains("degree"));
        let mut bad = parse_sensed_str(SENSED_CURVES_SAMPLE).unwrap();
        bad.entities[2].control_points_um.truncate(2);
        assert!(validate_sensed_doc(&bad).unwrap_err().contains("degree"));
    }

    #[test]
    fn parses_plan_curves_flat_fields_and_counts() {
        let text = r##"{
          "schema": "scarpa.plan/1", "name": "curves",
          "paper": { "width_um": 420000, "height_um": 297000 },
          "layers": [{"name":"0","color":"#1B222A","lineweight_mm":0.25,"linetype":"continuous","visible":true,"locked":false}],
          "entities": [
            {"id":"e1","kind":"polyline","layer":"0","state":"confirmed","provenance":"declared",
             "sensed_id":"","residual_um":0.0,"confidence":1.0,
             "points_um":[[0,0],[10000,0]],"bulges_mdeg":[90000,0],"closed":false,
             "a_um":[],"b_um":[],"center_um":[],"radius_um":0,"major_radius_um":0,"minor_radius_um":0,
             "start_mdeg":0,"sweep_mdeg":0,"control_points_um":[],"degree":0,"position_um":[],
             "height_um":0,"rotation_mdeg":0,"text":""},
            {"id":"e2","kind":"ellipse","layer":"0","state":"confirmed","provenance":"declared",
             "sensed_id":"","residual_um":0.0,"confidence":1.0,
             "center_um":[50000,50000],"major_radius_um":20000,"minor_radius_um":10000,
             "rotation_mdeg":0,"start_mdeg":0,"sweep_mdeg":360000,
             "points_um":[],"bulges_mdeg":[],"closed":false,"a_um":[],"b_um":[],"radius_um":0,
             "control_points_um":[],"degree":0,"position_um":[],"height_um":0,"text":""},
            {"id":"e3","kind":"spline","layer":"0","state":"confirmed","provenance":"declared",
             "sensed_id":"","residual_um":0.0,"confidence":1.0,
             "control_points_um":[[0,0],[10000,20000],[20000,0]],"degree":2,"closed":true,
             "points_um":[],"bulges_mdeg":[],"a_um":[],"b_um":[],"center_um":[],"radius_um":0,
             "major_radius_um":0,"minor_radius_um":0,"start_mdeg":0,"sweep_mdeg":0,
             "position_um":[],"height_um":0,"rotation_mdeg":0,"text":""}
          ],
          "sheets": [
            {"id":"layout1","name":"Layout1",
             "paper":{"width_um":420000,"height_um":297000},
             "entities":[],
             "viewports":[{"id":"vp1","center_um":[210000,148500],
               "width_um":420000,"height_um":297000,
               "model_center_um":[210000,148500],"scale_denominator":1,
               "rotation_mdeg":0,"locked":false}]}
          ],
          "next_id": 4
        }"##;
        let plan = parse_plan_str(text).unwrap();
        validate_plan_doc(&plan).unwrap();
        let c = plan.counts();
        assert_eq!((c.total, c.polylines, c.ellipses, c.splines), (3, 1, 1, 1));
        assert_eq!(plan.entity("e1").unwrap().bulges_mdeg, vec![90000, 0]);
        assert_eq!(plan.entity("e2").unwrap().major_radius_um, Some(20000.0));
        assert_eq!(plan.entity("e3").unwrap().control_points_um.len(), 3);
        assert_eq!(plan.entity("e3").unwrap().closed, Some(true));

        // Polyline bulges_mdeg may be omitted (defaults empty); bad ones reject.
        let no_bulges = text.replace("\"bulges_mdeg\":[90000,0],", "");
        let plan = parse_plan_str(&no_bulges).unwrap();
        assert!(plan.entity("e1").unwrap().bulges_mdeg.is_empty());
        validate_plan_doc(&plan).unwrap();
        let bad_bulges = text.replace("\"bulges_mdeg\":[90000,0],", "\"bulges_mdeg\":[90000],");
        let plan = parse_plan_str(&bad_bulges).unwrap();
        assert!(validate_plan_doc(&plan).unwrap_err().contains("bulges_mdeg"));
        let bad_radius = text.replace("\"minor_radius_um\":10000,", "\"minor_radius_um\":30000,");
        let plan = parse_plan_str(&bad_radius).unwrap();
        assert!(validate_plan_doc(&plan).unwrap_err().contains("minor"));
        let bad_degree = text.replace("\"degree\":2,\"closed\":true", "\"degree\":5,\"closed\":true");
        let plan = parse_plan_str(&bad_degree).unwrap();
        assert!(validate_plan_doc(&plan).unwrap_err().contains("degree"));
    }

    #[test]
    fn check_shift_supports_ellipse_and_spline() {
        let base = plan_with(
            r#"{"id":"e1","kind":"ellipse","layer":"0","state":"confirmed","provenance":"declared",
                "sensed_id":"","residual_um":0.0,"confidence":1.0,
                "center_um":[100,200],"major_radius_um":500,"minor_radius_um":250,
                "rotation_mdeg":0,"start_mdeg":0,"sweep_mdeg":360000}"#,
            2,
        );
        let moved = plan_with(
            r#"{"id":"e1","kind":"ellipse","layer":"0","state":"confirmed","provenance":"declared",
                "sensed_id":"","residual_um":0.0,"confidence":1.0,
                "center_um":[150,180],"major_radius_um":500,"minor_radius_um":250,
                "rotation_mdeg":0,"start_mdeg":0,"sweep_mdeg":360000}"#,
            2,
        );
        check_shift(&base, &moved, "e1", 50.0, -20.0).unwrap();

        let base = plan_with(
            r#"{"id":"e1","kind":"spline","layer":"0","state":"confirmed","provenance":"declared",
                "sensed_id":"","residual_um":0.0,"confidence":1.0,
                "control_points_um":[[0,0],[100,50],[200,0]],"degree":2,"closed":false}"#,
            2,
        );
        let moved = plan_with(
            r#"{"id":"e1","kind":"spline","layer":"0","state":"confirmed","provenance":"declared",
                "sensed_id":"","residual_um":0.0,"confidence":1.0,
                "control_points_um":[[10,-5],[110,45],[210,-5]],"degree":2,"closed":false}"#,
            2,
        );
        check_shift(&base, &moved, "e1", 10.0, -5.0).unwrap();
        assert!(check_shift(&base, &moved, "e1", 10.0, -4.0)
            .unwrap_err()
            .contains("shifted"));
    }

    fn plan_with_sheets_text() -> String {
        r##"{
          "schema": "scarpa.plan/1", "name": "sheets",
          "paper": { "width_um": 420000, "height_um": 297000 },
          "layers": [{"name":"0","color":"#1B222A","lineweight_mm":0.25,
            "linetype":"continuous","visible":true,"locked":false}],
          "entities": [
            {"id":"e1","kind":"line","layer":"0","state":"confirmed","provenance":"declared",
             "sensed_id":"","residual_um":0.0,"confidence":1.0,
             "a_um":[0,0],"b_um":[12000000,0]}
          ],
          "sheets": [
            {"id":"layout1","name":"Layout1",
             "paper":{"width_um":420000,"height_um":297000},
             "entities":[
               {"id":"e2","kind":"line","layer":"0","state":"confirmed","provenance":"declared",
                "sensed_id":"","residual_um":0.0,"confidence":1.0,
                "a_um":[10000,10000],"b_um":[20000,10000]}
             ],
             "viewports":[
               {"id":"vp1","center_um":[210000,150000],"width_um":300000,"height_um":200000,
                "model_center_um":[6000000,4000000],"scale_denominator":100,
                "rotation_mdeg":0,"locked":false}
             ]},
            {"id":"a4","name":"A4","paper":{"width_um":297000,"height_um":210000},
             "entities":[],"viewports":[]}
          ],
          "next_id": 3
        }"##
        .to_string()
    }

    #[test]
    fn parses_plan_sheets_viewports_and_paper_entities() {
        let text = plan_with_sheets_text();
        let plan = parse_plan_str(&text).unwrap();
        validate_plan_doc(&plan).unwrap();
        assert_eq!(plan.entities.len(), 1);
        assert_eq!(plan.sheets.len(), 2);
        assert_eq!(plan.sheets[0].id, "layout1");
        assert_eq!(plan.sheets[0].name, "Layout1");
        assert_eq!(plan.sheets[0].paper_width_um, 420000.0);
        assert_eq!(plan.sheets[0].paper_height_um, 297000.0);
        assert_eq!(plan.sheets[0].entities.len(), 1);
        assert_eq!(plan.sheets[0].entities[0].id, "e2");
        assert_eq!(plan.sheets[0].viewports.len(), 1);
        let vp = &plan.sheets[0].viewports[0];
        assert_eq!(vp.id, "vp1");
        assert_eq!(vp.center_um, PointUm::new(210000.0, 150000.0));
        assert_eq!(vp.width_um, 300000.0);
        assert_eq!(vp.height_um, 200000.0);
        assert_eq!(vp.model_center_um, PointUm::new(6000000.0, 4000000.0));
        assert_eq!(vp.scale_denominator, 100);
        assert_eq!(vp.rotation_mdeg, 0);
        assert!(!vp.locked);
        assert_eq!(plan.sheets[1].id, "a4");
        assert!(plan.sheets[1].entities.is_empty());
        assert!(plan.sheets[1].viewports.is_empty());
        // Counts include model + sheet entities.
        let c = plan.counts();
        assert_eq!((c.total, c.lines, c.confirmed), (2, 2, 2));
        assert!(plan.any_entity("e2").is_some());
        assert!(plan.sheet("a4").is_some());
        assert!(plan.sheet("missing").is_none());
        // Missing sheets key is a strict parse error.
        let no_sheets = text.replace("\"sheets\": [", "\"not_sheets\": [");
        assert!(parse_plan_str(&no_sheets).unwrap_err().contains("sheets"));
    }

    #[test]
    fn validates_sheet_and_viewport_invariants() {
        let good = plan_with_sheets_text();
        // Duplicate sheet id.
        let dup_sheet = good.replace("\"id\":\"a4\"", "\"id\":\"layout1\"");
        assert!(validate_plan_doc(&parse_plan_str(&dup_sheet).unwrap())
            .unwrap_err()
            .contains("duplicate sheet"));
        // Viewport outside paper.
        let outside_vp = good.replace(
            "\"center_um\":[210000,150000]",
            "\"center_um\":[400000,150000]",
        );
        assert!(validate_plan_doc(&parse_plan_str(&outside_vp).unwrap())
            .unwrap_err()
            .contains("outside"));
        // Bad scale and rotation.
        let bad_scale = good.replace("\"scale_denominator\":100", "\"scale_denominator\":0");
        assert!(validate_plan_doc(&parse_plan_str(&bad_scale).unwrap())
            .unwrap_err()
            .contains("scale"));
        let huge_scale = good.replace("\"scale_denominator\":100", "\"scale_denominator\":1000000001");
        assert!(validate_plan_doc(&parse_plan_str(&huge_scale).unwrap())
            .unwrap_err()
            .contains("scale"));
        let bad_rot = good.replace("\"rotation_mdeg\":0", "\"rotation_mdeg\":360001");
        assert!(validate_plan_doc(&parse_plan_str(&bad_rot).unwrap())
            .unwrap_err()
            .contains("rotation"));
        // Duplicate viewport id within a sheet.
        let two_vp = good.replace(
            "\"viewports\":[\n               {\"id\":\"vp1\",",
            "\"viewports\":[{\"id\":\"vp1\",\"center_um\":[100000,100000],\"width_um\":10000,\"height_um\":10000,\"model_center_um\":[0,0],\"scale_denominator\":1,\"rotation_mdeg\":0,\"locked\":false},\n               {\"id\":\"vp1\",",
        );
        assert!(validate_plan_doc(&parse_plan_str(&two_vp).unwrap())
            .unwrap_err()
            .contains("duplicate viewport"));
        // Entity id collision across model and sheet.
        let dup_entity = good.replace(
            "\"id\":\"e2\",\"kind\":\"line\",\"layer\":\"0\",\"state\":\"confirmed\"",
            "\"id\":\"e1\",\"kind\":\"line\",\"layer\":\"0\",\"state\":\"confirmed\"",
        );
        assert!(validate_plan_doc(&parse_plan_str(&dup_entity).unwrap())
            .unwrap_err()
            .contains("duplicate entity id"));
        // Sheet paper entity outside the sheet page.
        let outside_entity = good.replace(
            "\"a_um\":[10000,10000],\"b_um\":[20000,10000]",
            "\"a_um\":[10000,10000],\"b_um\":[500000,10000]",
        );
        assert!(validate_plan_doc(&parse_plan_str(&outside_entity).unwrap())
            .unwrap_err()
            .contains("outside sheet paper"));
        // No sheets is never representable.
        let no_sheets = good.replace(
            "\"sheets\": [",
            "\"sheets_unused\": [",
        );
        assert!(parse_plan_str(&no_sheets).unwrap_err().contains("sheets"));
        let empty_sheets = {
            let mut v: Value = serde_json::from_str(&good).unwrap();
            v["sheets"] = serde_json::json!([]);
            v.to_string()
        };
        assert!(validate_plan_doc(&parse_plan_str(&empty_sheets).unwrap())
            .unwrap_err()
            .contains("no sheets"));
    }

    #[test]
    fn viewport_transform_identity_translation_scale_rotation() {
        let vp = |center: (f64, f64),
                  w: f64,
                  h: f64,
                  model_center: (f64, f64),
                  scale: i64,
                  rot: i64| PlanViewport {
            id: "vp".into(),
            center_um: PointUm::new(center.0, center.1),
            width_um: w,
            height_um: h,
            model_center_um: PointUm::new(model_center.0, model_center.1),
            scale_denominator: scale,
            rotation_mdeg: rot,
            locked: false,
        };
        // 1:1 identity: full-page migrated viewport.
        let id = vp((210000.0, 148500.0), 420000.0, 297000.0, (210000.0, 148500.0), 1, 0);
        let p = viewport_model_to_paper(&id, PointUm::new(12345.0, 67890.0));
        assert!((p.x - 12345.0).abs() < 1e-9 && (p.y - 67890.0).abs() < 1e-9);
        // Translation (scale 1, no rotation).
        let tr = vp((1000.0, 2000.0), 5000.0, 5000.0, (0.0, 0.0), 1, 0);
        let p = viewport_model_to_paper(&tr, PointUm::new(50.0, -25.0));
        assert!((p.x - 1050.0).abs() < 1e-9 && (p.y - 1975.0).abs() < 1e-9);
        // 1:100: 12 m model wall becomes 120 mm (120000 µm) on paper.
        let sc = vp((210000.0, 150000.0), 300000.0, 200000.0, (6000000.0, 4000000.0), 100, 0);
        let p = viewport_model_to_paper(&sc, PointUm::new(0.0, 4000000.0));
        assert!((p.x - 150000.0).abs() < 1e-6 && (p.y - 150000.0).abs() < 1e-6);
        let p2 = viewport_model_to_paper(&sc, PointUm::new(12000000.0, 4000000.0));
        assert!((p2.x - 270000.0).abs() < 1e-6 && (p2.y - 150000.0).abs() < 1e-6);
        // Rotation +90° CCW: model +X maps to paper +Y.
        let rot = vp((100.0, 200.0), 1000.0, 1000.0, (0.0, 0.0), 1, 90_000);
        let p = viewport_model_to_paper(&rot, PointUm::new(1000.0, 0.0));
        assert!((p.x - 100.0).abs() < 1e-6 && (p.y - 1200.0).abs() < 1e-6);
        let rot_neg = vp((100.0, 200.0), 1000.0, 1000.0, (0.0, 0.0), 1, -90_000);
        let p = viewport_model_to_paper(&rot_neg, PointUm::new(1000.0, 0.0));
        assert!((p.x - 100.0).abs() < 1e-6 && (p.y + 800.0).abs() < 1e-6);
        // 180° rotation flips both axes; scale divides before rotation.
        let half = vp((0.0, 0.0), 1000.0, 1000.0, (0.0, 0.0), 2, 180_000);
        let p = viewport_model_to_paper(&half, PointUm::new(200.0, 100.0));
        assert!((p.x + 100.0).abs() < 1e-6 && (p.y + 50.0).abs() < 1e-6);
        // Viewport rect from centre/width/height.
        let r = viewport_rect_um(&sc);
        assert_eq!(r, (60000.0, 50000.0, 360000.0, 250000.0));
    }

    #[test]
    fn check_shift_and_accept_cover_sheet_entities() {
        let before = parse_plan_str(&plan_with_sheets_text()).unwrap();
        let mut after = before.clone();
        let moved = after.sheets[0].entities[0].shifted_clone(500.0, 0.0).unwrap();
        after.sheets[0].entities[0] = moved;
        check_shift(&before, &after, "e2", 500.0, 0.0).unwrap();
        assert!(check_shift(&before, &after, "e2", 500.0, 1.0)
            .unwrap_err()
            .contains("shifted"));
        // Accepting a proposed sheet paper entity changes only its state.
        let mut proposed = before.clone();
        proposed.sheets[0].entities[0].state = "proposed".into();
        let mut accepted = proposed.clone();
        accepted.sheets[0].entities[0].state = "confirmed".into();
        check_accept_only(&proposed, &accepted).unwrap();
        let mut bad = accepted.clone();
        bad.sheets[0].entities[0].a_um = Some(PointUm::new(1.0, 2.0));
        assert!(check_accept_only(&proposed, &bad)
            .unwrap_err()
            .contains("geometry"));
    }
}
