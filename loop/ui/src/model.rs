//! Plan model read from `scarpa-loop export-json` (`scarpa.plan/1`) and the geometry
//! helpers the viewport, hit-testing, snapping and marquee selection share.
//!
//! Blood is the source of truth for every stored coordinate and edit; this module only
//! interprets the exported plan for display and local interaction. World units are
//! millimetres (export micrometres / 1000). Curve flattening mirrors the public Blood
//! sampling rules (bulge = included angle in millidegrees, clamped uniform B-spline,
//! rotated ellipse arc) closely enough for display and picking; the backend recomputes
//! exact geometry on every committed command.

use serde::Deserialize;

use crate::theme::parse_hex;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn add(self, o: Pt) -> Pt {
        Pt::new(self.x + o.x, self.y + o.y)
    }

    pub fn sub(self, o: Pt) -> Pt {
        Pt::new(self.x - o.x, self.y - o.y)
    }

    pub fn scale(self, s: f64) -> Pt {
        Pt::new(self.x * s, self.y * s)
    }

    pub fn len(self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn distance(self, o: Pt) -> f64 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2)).sqrt()
    }

    pub fn angle_deg(self) -> f64 {
        self.y.atan2(self.x).to_degrees()
    }

    pub fn from_polar(base: Pt, dist: f64, angle_deg: f64) -> Pt {
        let r = angle_deg.to_radians();
        Pt::new(base.x + dist * r.cos(), base.y + dist * r.sin())
    }

    pub fn lerp(self, o: Pt, t: f64) -> Pt {
        Pt::new(self.x + (o.x - self.x) * t, self.y + (o.y - self.y) * t)
    }
}

pub fn mm_to_um(v: f64) -> i64 {
    if !v.is_finite() {
        return 0;
    }
    (v * 1000.0).round() as i64
}

pub fn um_to_mm(v: i64) -> f64 {
    v as f64 / 1000.0
}

pub fn fmt_mm(v: f64) -> String {
    let s = format!("{v:.3}");
    if s == "-0.000" { "0.000".to_string() } else { s }
}

pub fn norm_deg(v: f64) -> f64 {
    ((v % 360.0) + 360.0) % 360.0
}

fn norm_mdeg(v: i64) -> f64 {
    (((v as f64 % 360_000.0) + 360_000.0) % 360_000.0) / 1000.0
}

// ------------------------------------------------------------ raw export ----

#[derive(Clone, Debug, Deserialize)]
pub struct RawPaper {
    pub width_um: i64,
    pub height_um: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RawLayer {
    pub name: String,
    pub color: String,
    pub lineweight_mm: f64,
    pub linetype: String,
    pub visible: bool,
    pub locked: bool,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct RawEntity {
    pub id: String,
    pub kind: String,
    pub layer: String,
    pub state: String,
    #[serde(default)]
    pub provenance: String,
    #[serde(default)]
    pub sensed_id: String,
    #[serde(default)]
    pub residual_um: f64,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub a_um: Vec<i64>,
    #[serde(default)]
    pub b_um: Vec<i64>,
    #[serde(default)]
    pub points_um: Vec<Vec<i64>>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub center_um: Vec<i64>,
    #[serde(default)]
    pub radius_um: i64,
    #[serde(default)]
    pub start_mdeg: i64,
    #[serde(default)]
    pub sweep_mdeg: i64,
    #[serde(default)]
    pub position_um: Vec<i64>,
    #[serde(default)]
    pub height_um: i64,
    #[serde(default)]
    pub rotation_mdeg: i64,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub bulges_mdeg: Vec<i64>,
    #[serde(default)]
    pub major_radius_um: i64,
    #[serde(default)]
    pub minor_radius_um: i64,
    #[serde(default)]
    pub control_points_um: Vec<Vec<i64>>,
    #[serde(default)]
    pub degree: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RawPlan {
    pub schema: String,
    pub name: String,
    pub paper: RawPaper,
    pub layers: Vec<RawLayer>,
    pub entities: Vec<RawEntity>,
    #[serde(default)]
    pub next_id: i64,
}

// ---------------------------------------------------------- interpreted ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityState {
    Confirmed,
    Proposed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Model,
    Paper,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line { a: Pt, b: Pt },
    Polyline { pts: Vec<Pt>, bulges_mdeg: Vec<i64>, closed: bool },
    Arc { center: Pt, radius: f64, start_deg: f64, sweep_deg: f64 },
    Circle { center: Pt, radius: f64 },
    Ellipse { center: Pt, major: f64, minor: f64, rotation_deg: f64, start_deg: f64, sweep_deg: f64 },
    Spline { control_points: Vec<Pt>, degree: usize, closed: bool },
    Text { position: Pt, height: f64, rotation_deg: f64, text: String },
}

#[derive(Clone, Debug)]
pub struct Entity {
    pub id: String,
    pub layer: String,
    pub kind: String,
    pub state: EntityState,
    pub provenance: String,
    pub shape: Shape,
    pub raw: RawEntity,
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub name: String,
    pub color: u32,
    pub lineweight_mm: f64,
    pub linetype: String,
    pub visible: bool,
    pub locked: bool,
}

#[derive(Clone, Debug)]
pub struct PlanModel {
    pub name: String,
    pub paper_w_mm: f64,
    pub paper_h_mm: f64,
    pub layers: Vec<Layer>,
    pub entities: Vec<Entity>,
    pub next_id: i64,
}

fn pair(v: &[i64]) -> Result<Pt, String> {
    if v.len() != 2 {
        return Err(format!("expected a 2-element point, found {} values", v.len()));
    }
    Ok(Pt::new(um_to_mm(v[0]), um_to_mm(v[1])))
}

fn points(v: &[Vec<i64>]) -> Result<Vec<Pt>, String> {
    v.iter().map(|p| pair(p)).collect()
}

impl Shape {
    pub fn kind(&self) -> &'static str {
        match self {
            Shape::Line { .. } => "line",
            Shape::Polyline { .. } => "polyline",
            Shape::Arc { .. } => "arc",
            Shape::Circle { .. } => "circle",
            Shape::Ellipse { .. } => "ellipse",
            Shape::Spline { .. } => "spline",
            Shape::Text { .. } => "text",
        }
    }
}

impl Entity {
    pub fn is_proposed(&self) -> bool {
        self.state == EntityState::Proposed
    }

    pub fn kind(&self) -> &'static str {
        self.shape.kind()
    }
}

impl PlanModel {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let raw: RawPlan = serde_json::from_str(text).map_err(|e| format!("plan JSON parse failed: {e}"))?;
        if raw.schema != "scarpa.plan/1" {
            return Err(format!("unsupported plan export schema '{}'", raw.schema));
        }
        let mut layers = Vec::with_capacity(raw.layers.len());
        for l in &raw.layers {
            let color = parse_hex(&l.color).ok_or_else(|| format!("layer '{}': invalid colour '{}'", l.name, l.color))?;
            layers.push(Layer {
                name: l.name.clone(),
                color,
                lineweight_mm: l.lineweight_mm,
                linetype: l.linetype.clone(),
                visible: l.visible,
                locked: l.locked,
            });
        }
        let mut entities = Vec::with_capacity(raw.entities.len());
        for e in &raw.entities {
            let shape = shape_from_raw(e).map_err(|m| format!("entity {}: {m}", e.id))?;
            let state = match e.state.as_str() {
                "proposed" => EntityState::Proposed,
                "confirmed" => EntityState::Confirmed,
                other => return Err(format!("entity {}: unknown state '{other}'", e.id)),
            };
            entities.push(Entity {
                id: e.id.clone(),
                layer: e.layer.clone(),
                kind: e.kind.clone(),
                state,
                provenance: e.provenance.clone(),
                shape,
                raw: e.clone(),
            });
        }
        Ok(PlanModel {
            name: raw.name,
            paper_w_mm: um_to_mm(raw.paper.width_um),
            paper_h_mm: um_to_mm(raw.paper.height_um),
            layers,
            entities,
            next_id: raw.next_id,
        })
    }

    pub fn layer(&self, name: &str) -> Option<&Layer> {
        self.layers.iter().find(|l| l.name == name)
    }

    pub fn layer_color(&self, name: &str, fallback: u32) -> u32 {
        self.layer(name).map(|l| l.color).unwrap_or(fallback)
    }

    pub fn entity(&self, id: &str) -> Option<&Entity> {
        self.entities.iter().find(|e| e.id == id)
    }

    pub fn layer_entity_count(&self, layer: &str) -> usize {
        self.entities.iter().filter(|e| e.layer == layer).count()
    }

    pub fn proposed_entities(&self) -> Vec<&Entity> {
        self.entities.iter().filter(|e| e.is_proposed()).collect()
    }

    pub fn confirmed_count(&self) -> usize {
        self.entities.iter().filter(|e| !e.is_proposed()).count()
    }

    pub fn proposed_count(&self) -> usize {
        self.entities.iter().filter(|e| e.is_proposed()).count()
    }

    pub fn paper_bounds(&self) -> (Pt, Pt) {
        (Pt::new(0.0, 0.0), Pt::new(self.paper_w_mm, self.paper_h_mm))
    }

    pub fn bounds(&self) -> Option<(Pt, Pt)> {
        let mut out: Option<(Pt, Pt)> = None;
        for e in &self.entities {
            let (a, b) = entity_aabb(e);
            out = Some(match out {
                None => (a, b),
                Some((mn, mx)) => (Pt::new(mn.x.min(a.x), mn.y.min(a.y)), Pt::new(mx.x.max(b.x), mx.y.max(b.y))),
            });
        }
        out
    }

    pub fn selection_bounds(&self, ids: &[String]) -> Option<(Pt, Pt)> {
        let mut out: Option<(Pt, Pt)> = None;
        for id in ids {
            if let Some(e) = self.entity(id) {
                let (a, b) = entity_aabb(e);
                out = Some(match out {
                    None => (a, b),
                    Some((mn, mx)) => (Pt::new(mn.x.min(a.x), mn.y.min(a.y)), Pt::new(mx.x.max(b.x), mx.y.max(b.y))),
                });
            }
        }
        out
    }

    /// Entities whose stroke is within `tol_world` of `p`, topmost (last drawn) first.
    pub fn hit_candidates(&self, p: Pt, tol_world: f64) -> Vec<&Entity> {
        self.entities
            .iter()
            .rev()
            .filter(|e| self.layer(&e.layer).map(|l| l.visible).unwrap_or(true))
            .filter(|e| entity_distance(e, p) <= tol_world)
            .collect()
    }

    pub fn hit_test(&self, p: Pt, tol_world: f64) -> Option<&str> {
        self.hit_candidates(p, tol_world).first().map(|e| e.id.as_str())
    }

    /// Window (encloses, left→right) or crossing (touches, right→left) selection.
    pub fn marquee_select(&self, a: Pt, b: Pt, crossing: bool) -> Vec<String> {
        let min = Pt::new(a.x.min(b.x), a.y.min(b.y));
        let max = Pt::new(a.x.max(b.x), a.y.max(b.y));
        let mut ids = Vec::new();
        for e in &self.entities {
            if !self.layer(&e.layer).map(|l| l.visible).unwrap_or(true) {
                continue;
            }
            if marquee_match(e, min, max, crossing) {
                ids.push(e.id.clone());
            }
        }
        ids
    }

    pub fn select_by(&self, spec: &str) -> Result<Vec<String>, String> {
        let s = spec.trim();
        if s.is_empty() {
            return Ok(Vec::new());
        }
        if s.eq_ignore_ascii_case("all") {
            return Ok(self.entities.iter().map(|e| e.id.clone()).collect());
        }
        if let Some(kind) = s.strip_prefix("kind:") {
            let ids: Vec<String> = self.entities.iter().filter(|e| e.kind().eq_ignore_ascii_case(kind.trim())).map(|e| e.id.clone()).collect();
            if ids.is_empty() {
                return Err(format!("no entities of kind '{}'", kind.trim()));
            }
            return Ok(ids);
        }
        if let Some(layer) = s.strip_prefix("layer:") {
            let ids: Vec<String> = self.entities.iter().filter(|e| e.layer.eq_ignore_ascii_case(layer.trim())).map(|e| e.id.clone()).collect();
            if ids.is_empty() {
                return Err(format!("no entities on layer '{}'", layer.trim()));
            }
            return Ok(ids);
        }
        if let Some(id) = self.entity(s).map(|e| e.id.clone()) {
            return Ok(vec![id]);
        }
        let ids: Vec<String> = s.split_whitespace().filter_map(|t| self.entity(t).map(|e| e.id.clone())).collect();
        if ids.is_empty() {
            return Err(format!("no entity '{s}' in this plan"));
        }
        Ok(ids)
    }
}

fn shape_from_raw(e: &RawEntity) -> Result<Shape, String> {
    match e.kind.as_str() {
        "line" => Ok(Shape::Line { a: pair(&e.a_um)?, b: pair(&e.b_um)? }),
        "polyline" => Ok(Shape::Polyline {
            pts: points(&e.points_um)?,
            bulges_mdeg: e.bulges_mdeg.clone(),
            closed: e.closed,
        }),
        "arc" => Ok(Shape::Arc {
            center: pair(&e.center_um)?,
            radius: um_to_mm(e.radius_um),
            start_deg: e.start_mdeg as f64 / 1000.0,
            sweep_deg: e.sweep_mdeg as f64 / 1000.0,
        }),
        "circle" => Ok(Shape::Circle { center: pair(&e.center_um)?, radius: um_to_mm(e.radius_um) }),
        "ellipse" => {
            let sweep = if e.sweep_mdeg == 0 { 360.0 } else { e.sweep_mdeg as f64 / 1000.0 };
            Ok(Shape::Ellipse {
                center: pair(&e.center_um)?,
                major: um_to_mm(e.major_radius_um),
                minor: um_to_mm(e.minor_radius_um),
                rotation_deg: e.rotation_mdeg as f64 / 1000.0,
                start_deg: e.start_mdeg as f64 / 1000.0,
                sweep_deg: sweep,
            })
        }
        "spline" => Ok(Shape::Spline {
            control_points: points(&e.control_points_um)?,
            degree: (e.degree.max(1) as usize).min(3),
            closed: e.closed,
        }),
        "text" => Ok(Shape::Text {
            position: pair(&e.position_um)?,
            height: um_to_mm(e.height_um),
            rotation_deg: e.rotation_mdeg as f64 / 1000.0,
            text: e.text.clone(),
        }),
        other => Err(format!("unsupported kind '{other}'")),
    }
}

// ------------------------------------------------------------- geometry ----

pub fn dist_point_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    closest_on_segment(p, a, b).distance(p)
}

pub fn closest_on_segment(p: Pt, a: Pt, b: Pt) -> Pt {
    let ab = b.sub(a);
    let len2 = ab.x * ab.x + ab.y * ab.y;
    if len2 <= 1e-18 {
        return a;
    }
    let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len2).clamp(0.0, 1.0);
    a.add(ab.scale(t))
}

/// Normalise an angle to [0, 360). `sweep` may be negative (clockwise).
pub fn angle_on_arc(angle_deg: f64, start_deg: f64, sweep_deg: f64) -> bool {
    let n = |v: f64| ((v % 360.0) + 360.0) % 360.0;
    let a = n(angle_deg);
    if sweep_deg >= 0.0 {
        n(a - start_deg) <= sweep_deg + 1e-7
    } else {
        n(start_deg - a) <= -sweep_deg + 1e-7
    }
}

pub fn arc_point(center: Pt, radius: f64, angle_deg: f64) -> Pt {
    Pt::from_polar(center, radius, angle_deg)
}

/// Bulge arc piece matching Blood: `bulge_mdeg` is the included angle in millidegrees
/// (positive = counter-clockwise from p0 to p1). Returns `(center, radius, start_deg, sweep_deg)`.
pub fn bulge_arc(p0: Pt, p1: Pt, bulge_mdeg: i64) -> Option<(Pt, f64, f64, f64)> {
    let chord = p0.distance(p1);
    if chord <= 1e-12 || bulge_mdeg == 0 {
        return None;
    }
    let dx = p1.x - p0.x;
    let dy = p1.y - p0.y;
    let ux = dx / chord;
    let uy = dy / chord;
    let nx = -uy;
    let ny = ux;
    let theta = bulge_mdeg as f64 / 1000.0;
    let half = (theta * 0.5).to_radians();
    let sin_half = half.sin();
    let cos_half = half.cos();
    if sin_half.abs() < 1e-12 {
        return None;
    }
    let h = (chord * 0.5) * cos_half / sin_half;
    let mid = p0.lerp(p1, 0.5);
    let center = Pt::new(mid.x + nx * h, mid.y + ny * h);
    let radius = chord / (2.0 * sin_half.abs());
    let start = (p0.y - center.y).atan2(p0.x - center.x).to_degrees();
    Some((center, radius, start, theta))
}

pub fn sample_arc(center: Pt, radius: f64, start_deg: f64, sweep_deg: f64, steps: usize) -> Vec<Pt> {
    let n = steps.max(2);
    (0..=n)
        .map(|i| arc_point(center, radius, start_deg + sweep_deg * (i as f64) / (n as f64)))
        .collect()
}

fn arc_steps(sweep_deg: f64) -> usize {
    ((sweep_deg.abs() / 360.0) * 72.0).ceil().clamp(8.0, 96.0) as usize
}

pub fn sample_ellipse(center: Pt, major: f64, minor: f64, rotation_deg: f64, start_deg: f64, sweep_deg: f64, steps: usize) -> Vec<Pt> {
    let n = steps.max(2);
    let rot = rotation_deg.to_radians();
    let (cr, sr) = (rot.cos(), rot.sin());
    (0..=n)
        .map(|i| {
            let t = (start_deg + sweep_deg * (i as f64) / (n as f64)).to_radians();
            let lx = major * t.cos();
            let ly = minor * t.sin();
            Pt::new(center.x + cr * lx - sr * ly, center.y + sr * lx + cr * ly)
        })
        .collect()
}

fn clamped_knot(index: usize, p: usize, n: usize) -> f64 {
    if index <= p {
        0.0
    } else if index >= n {
        (n - p) as f64
    } else {
        (index - p) as f64
    }
}

fn spline_open_point(cps: &[Pt], p: usize, u_in: f64) -> Pt {
    let n = cps.len();
    if n == 0 {
        return Pt::default();
    }
    let p = p.min(n.saturating_sub(1)).max(1);
    let spans = (n - p) as f64;
    let u = u_in.clamp(0.0, 1.0);
    let t = u * spans;
    let mut span = p;
    while span < n - 1 && clamped_knot(span + 1, p, n) <= t {
        span += 1;
    }
    let mut d: Vec<Pt> = (0..=p).map(|j| cps[span - p + j]).collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let denom = clamped_knot(span + 1 + j - r, p, n) - clamped_knot(span + j - p, p, n);
            let alpha = if denom == 0.0 { 0.0 } else { (t - clamped_knot(span + j - p, p, n)) / denom };
            d[j] = d[j - 1].lerp(d[j], alpha);
        }
    }
    d[p]
}

fn spline_closed_point(cps: &[Pt], p: usize, u_in: f64) -> Pt {
    let n_i = cps.len() as i64;
    if cps.is_empty() {
        return Pt::default();
    }
    let p = p.min((n_i - 1) as usize).max(1);
    let n = n_i as f64;
    let u = u_in.clamp(0.0, 1.0);
    let t = u * n;
    let i = if t >= n { n_i - 1 } else { t.floor() as i64 };
    let s = if t >= n { 1.0 } else { t - i as f64 };
    let mut d: Vec<Pt> = (0..=p)
        .map(|j| {
            let raw = i - p as i64 + j as i64;
            let idx = raw.rem_euclid(n_i) as usize;
            cps[idx]
        })
        .collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let denom = (p + 1 - r) as f64;
            let alpha = (s - j as f64 + p as f64) / denom;
            d[j] = d[j - 1].lerp(d[j], alpha);
        }
    }
    d[p]
}

pub fn sample_spline(cps: &[Pt], degree: usize, closed: bool, steps: usize) -> Vec<Pt> {
    if cps.is_empty() {
        return Vec::new();
    }
    if cps.len() == 1 {
        return vec![cps[0]];
    }
    let p = degree.clamp(1, 3).min(cps.len() - 1);
    if p == 1 && !closed {
        return cps.to_vec();
    }
    let n = steps.max(8);
    (0..=n)
        .map(|i| {
            let u = i as f64 / n as f64;
            if closed { spline_closed_point(cps, p, u) } else { spline_open_point(cps, p, u) }
        })
        .collect()
}

pub fn text_width(text: &str, height: f64) -> f64 {
    let n = text.chars().count().max(1) as f64;
    n * height * 0.60
}

pub fn text_bbox(position: Pt, height: f64, text: &str) -> (Pt, Pt) {
    let w = text_width(text, height);
    let min = Pt::new(position.x, position.y);
    let max = Pt::new(position.x + w, position.y + height);
    (min, max)
}

/// Flattened world-mm polyline for display, bounds, marquee and fallback hit tests.
pub fn flatten_entity(e: &Entity) -> Vec<Pt> {
    match &e.shape {
        Shape::Line { a, b } => vec![*a, *b],
        Shape::Polyline { pts, bulges_mdeg, closed } => flatten_polyline(pts, bulges_mdeg, *closed),
        Shape::Arc { center, radius, start_deg, sweep_deg } => sample_arc(*center, *radius, *start_deg, *sweep_deg, arc_steps(*sweep_deg)),
        Shape::Circle { center, radius } => sample_arc(*center, *radius, 0.0, 360.0, 72),
        Shape::Ellipse { center, major, minor, rotation_deg, start_deg, sweep_deg } => {
            sample_ellipse(*center, *major, *minor, *rotation_deg, *start_deg, *sweep_deg, 72)
        }
        Shape::Spline { control_points, degree, closed } => sample_spline(control_points, *degree, *closed, 72),
        Shape::Text { position, height, text, .. } => {
            let (a, b) = text_bbox(*position, *height, text);
            vec![a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y), a]
        }
    }
}

pub fn flatten_polyline(pts: &[Pt], bulges_mdeg: &[i64], closed: bool) -> Vec<Pt> {
    if pts.is_empty() {
        return Vec::new();
    }
    let n = pts.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    let mut out = vec![pts[0]];
    for i in 0..segs {
        let j = (i + 1) % n;
        let p0 = pts[i];
        let p1 = pts[j];
        let bulge = if bulges_mdeg.len() == n { bulges_mdeg[i] } else { 0 };
        if bulge != 0 {
            if let Some((c, r, start, sweep)) = bulge_arc(p0, p1, bulge) {
                let arc = sample_arc(c, r, start, sweep, arc_steps(sweep));
                for p in arc.into_iter().skip(1) {
                    out.push(p);
                }
                continue;
            }
        }
        if i == 0 {
            out.push(p1);
        } else {
            out.push(p1);
        }
    }
    out
}

pub fn entity_aabb(e: &Entity) -> (Pt, Pt) {
    if let Shape::Circle { center, radius } = &e.shape {
        return (Pt::new(center.x - radius, center.y - radius), Pt::new(center.x + radius, center.y + radius));
    }
    let pts = flatten_entity(e);
    if pts.is_empty() {
        return (Pt::new(0.0, 0.0), Pt::new(0.0, 0.0));
    }
    let mut min = pts[0];
    let mut max = pts[0];
    for p in &pts[1..] {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    }
    (min, max)
}

fn distance_to_arc(p: Pt, center: Pt, radius: f64, start_deg: f64, sweep_deg: f64) -> f64 {
    let d = p.distance(center);
    let ang = (p.y - center.y).atan2(p.x - center.x).to_degrees();
    if angle_on_arc(ang, start_deg, sweep_deg) {
        (d - radius).abs()
    } else {
        let p0 = arc_point(center, radius, start_deg);
        let p1 = arc_point(center, radius, start_deg + sweep_deg);
        p.distance(p0).min(p.distance(p1))
    }
}

fn closest_on_arc(p: Pt, center: Pt, radius: f64, start_deg: f64, sweep_deg: f64) -> Pt {
    let v = p.sub(center);
    if v.len() > 1e-12 {
        let ang = v.angle_deg();
        if angle_on_arc(ang, start_deg, sweep_deg) {
            return arc_point(center, radius, ang);
        }
    }
    let p0 = arc_point(center, radius, start_deg);
    let p1 = arc_point(center, radius, start_deg + sweep_deg);
    if p.distance(p0) <= p.distance(p1) { p0 } else { p1 }
}

fn closest_on_polyline(p: Pt, pts: &[Pt], bulges: &[i64], closed: bool) -> (Pt, f64) {
    if pts.is_empty() {
        return (p, f64::INFINITY);
    }
    if pts.len() == 1 {
        return (pts[0], p.distance(pts[0]));
    }
    let n = pts.len();
    let segs = if closed { n } else { n - 1 };
    let mut best = (pts[0], p.distance(pts[0]));
    for i in 0..segs {
        let j = (i + 1) % n;
        let p0 = pts[i];
        let p1 = pts[j];
        let bulge = if bulges.len() == n { bulges[i] } else { 0 };
        let (q, d) = if bulge != 0 {
            if let Some((c, r, start, sweep)) = bulge_arc(p0, p1, bulge) {
                let q = closest_on_arc(p, c, r, start, sweep);
                (q, p.distance(q))
            } else {
                let q = closest_on_segment(p, p0, p1);
                (q, p.distance(q))
            }
        } else {
            let q = closest_on_segment(p, p0, p1);
            (q, p.distance(q))
        };
        if d < best.1 {
            best = (q, d);
        }
    }
    best
}

fn closest_on_flattened(p: Pt, pts: &[Pt]) -> (Pt, f64) {
    if pts.is_empty() {
        return (p, f64::INFINITY);
    }
    if pts.len() == 1 {
        return (pts[0], p.distance(pts[0]));
    }
    let mut best = (pts[0], p.distance(pts[0]));
    for w in pts.windows(2) {
        let q = closest_on_segment(p, w[0], w[1]);
        let d = p.distance(q);
        if d < best.1 {
            best = (q, d);
        }
    }
    best
}

/// Closest point on the drawn geometry and its distance from `p`.
pub fn closest_point_on_entity(e: &Entity, p: Pt) -> (Pt, f64) {
    match &e.shape {
        Shape::Line { a, b } => {
            let q = closest_on_segment(p, *a, *b);
            (q, p.distance(q))
        }
        Shape::Polyline { pts, bulges_mdeg, closed } => closest_on_polyline(p, pts, bulges_mdeg, *closed),
        Shape::Arc { center, radius, start_deg, sweep_deg } => {
            let q = closest_on_arc(p, *center, *radius, *start_deg, *sweep_deg);
            (q, p.distance(q))
        }
        Shape::Circle { center, radius } => {
            let v = p.sub(*center);
            let q = if v.len() > 1e-12 {
                center.add(v.scale(*radius / v.len()))
            } else {
                Pt::new(center.x + radius, center.y)
            };
            (q, (v.len() - radius).abs())
        }
        Shape::Ellipse { .. } | Shape::Spline { .. } => closest_on_flattened(p, &flatten_entity(e)),
        Shape::Text { position, height, text, .. } => {
            let (a, b) = text_bbox(*position, *height, text);
            let q = Pt::new(p.x.clamp(a.x, b.x), p.y.clamp(a.y, b.y));
            if (q.x - p.x).abs() < 1e-12 && (q.y - p.y).abs() < 1e-12 {
                (p, 0.0)
            } else {
                (q, p.distance(q))
            }
        }
    }
}

pub fn entity_distance(e: &Entity, p: Pt) -> f64 {
    closest_point_on_entity(e, p).1
}

pub fn grips(e: &Entity) -> Vec<Pt> {
    match &e.shape {
        Shape::Line { a, b } => vec![*a, a.lerp(*b, 0.5), *b],
        Shape::Polyline { pts, .. } => pts.clone(),
        Shape::Arc { center, radius, start_deg, sweep_deg } => vec![
            *center,
            arc_point(*center, *radius, *start_deg),
            arc_point(*center, *radius, *start_deg + sweep_deg * 0.5),
            arc_point(*center, *radius, *start_deg + *sweep_deg),
        ],
        Shape::Circle { center, radius } => vec![
            *center,
            Pt::new(center.x + radius, center.y),
            Pt::new(center.x - radius, center.y),
            Pt::new(center.x, center.y + radius),
            Pt::new(center.x, center.y - radius),
        ],
        Shape::Ellipse { center, major, minor, rotation_deg, .. } => {
            let rot = rotation_deg.to_radians();
            let (cr, sr) = (rot.cos(), rot.sin());
            let major_pt = |s: f64| Pt::new(center.x + s * major * cr, center.y + s * major * sr);
            let minor_pt = |s: f64| Pt::new(center.x - s * minor * sr, center.y + s * minor * cr);
            vec![*center, major_pt(1.0), major_pt(-1.0), minor_pt(1.0), minor_pt(-1.0)]
        }
        Shape::Spline { control_points, .. } => control_points.clone(),
        Shape::Text { position, .. } => vec![*position],
    }
}

/// Grips are capped for display so a 1024-point spline does not paint a wall of squares.
pub fn display_grips(e: &Entity) -> Vec<Pt> {
    let g = grips(e);
    if g.len() <= 24 {
        g
    } else {
        let step = g.len() / 24;
        g.into_iter().step_by(step.max(1)).take(24).collect()
    }
}

// ------------------------------------------------------------ marquee ----

fn seg_intersect_inclusive(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let cross = |u: Pt, v: Pt| u.x * v.y - u.y * v.x;
    let r = b.sub(a);
    let s = d.sub(c);
    let denom = cross(r, s);
    if denom.abs() < 1e-12 {
        return false;
    }
    let ca = c.sub(a);
    let t = cross(ca, s) / denom;
    let u = cross(ca, r) / denom;
    (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u)
}

fn marquee_match(e: &Entity, min: Pt, max: Pt, crossing: bool) -> bool {
    let (a, b) = entity_aabb(e);
    let eps = 1e-7;
    let boxes_overlap = !(b.x < min.x - eps || a.x > max.x + eps || b.y < min.y - eps || a.y > max.y + eps);
    if !crossing {
        return a.x >= min.x - eps && b.x <= max.x + eps && a.y >= min.y - eps && b.y <= max.y + eps;
    }
    if !boxes_overlap {
        return false;
    }
    let pts = flatten_entity(e);
    if pts.is_empty() {
        return false;
    }
    let inside = |p: Pt| p.x >= min.x - eps && p.x <= max.x + eps && p.y >= min.y - eps && p.y <= max.y + eps;
    if pts.iter().any(|p| inside(*p)) {
        return true;
    }
    let corners = [
        Pt::new(min.x, min.y),
        Pt::new(max.x, min.y),
        Pt::new(max.x, max.y),
        Pt::new(min.x, max.y),
    ];
    let closed = matches!(e.shape, Shape::Circle { .. } | Shape::Ellipse { .. } | Shape::Text { .. });
    for w in pts.windows(2) {
        for k in 0..4 {
            if seg_intersect_inclusive(w[0], w[1], corners[k], corners[(k + 1) % 4]) {
                return true;
            }
        }
    }
    if closed && pts.len() >= 2 && seg_intersect_inclusive(pts[pts.len() - 1], pts[0], corners[0], corners[1]) {
        return true;
    }
    false
}

// -------------------------------------------------------- intersections ----

#[derive(Clone, Debug)]
enum Prim {
    Seg { a: Pt, b: Pt },
    Arc { center: Pt, radius: f64, start_deg: f64, sweep_deg: f64, full: bool },
}

fn prims_of(e: &Entity) -> Vec<Prim> {
    let mut out = Vec::new();
    match &e.shape {
        Shape::Line { a, b } => out.push(Prim::Seg { a: *a, b: *b }),
        Shape::Polyline { pts, bulges_mdeg, closed } => {
            let n = pts.len();
            let segs = if *closed { n } else { n.saturating_sub(1) };
            for i in 0..segs {
                let j = (i + 1) % n;
                let bulge = if bulges_mdeg.len() == n { bulges_mdeg[i] } else { 0 };
                if bulge != 0 {
                    if let Some((c, r, start, sweep)) = bulge_arc(pts[i], pts[j], bulge) {
                        out.push(Prim::Arc { center: c, radius: r, start_deg: start, sweep_deg: sweep, full: false });
                        continue;
                    }
                }
                out.push(Prim::Seg { a: pts[i], b: pts[j] });
            }
        }
        Shape::Arc { center, radius, start_deg, sweep_deg } => out.push(Prim::Arc {
            center: *center,
            radius: *radius,
            start_deg: *start_deg,
            sweep_deg: *sweep_deg,
            full: false,
        }),
        Shape::Circle { center, radius } => out.push(Prim::Arc {
            center: *center,
            radius: *radius,
            start_deg: 0.0,
            sweep_deg: 360.0,
            full: true,
        }),
        Shape::Ellipse { .. } | Shape::Spline { .. } => {
            let pts = flatten_entity(e);
            for w in pts.windows(2) {
                out.push(Prim::Seg { a: w[0], b: w[1] });
            }
        }
        Shape::Text { .. } => {}
    }
    out
}

fn arc_accepts(p: Pt, center: Pt, start: f64, sweep: f64, full: bool) -> bool {
    if full {
        return true;
    }
    let ang = (p.y - center.y).atan2(p.x - center.x).to_degrees();
    angle_on_arc(ang, start, sweep)
}

fn prim_intersections(a: &Prim, b: &Prim, out: &mut Vec<Pt>) {
    match (a, b) {
        (Prim::Seg { a: a0, b: a1 }, Prim::Seg { a: b0, b: b1 }) => {
            let r = a1.sub(*a0);
            let s = b1.sub(*b0);
            let denom = r.x * s.y - r.y * s.x;
            if denom.abs() < 1e-12 {
                return;
            }
            let ca = b0.sub(*a0);
            let t = (ca.x * s.y - ca.y * s.x) / denom;
            let u = (ca.x * r.y - ca.y * r.x) / denom;
            if (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u) {
                out.push(a0.add(r.scale(t.clamp(0.0, 1.0))));
            }
        }
        (Prim::Seg { a: p0, b: p1 }, Prim::Arc { center, radius, start_deg, sweep_deg, full })
        | (Prim::Arc { center, radius, start_deg, sweep_deg, full }, Prim::Seg { a: p0, b: p1 }) => {
            let d = p1.sub(*p0);
            let f = p0.sub(*center);
            let aa = d.x * d.x + d.y * d.y;
            if aa < 1e-18 {
                return;
            }
            let bb = 2.0 * (f.x * d.x + f.y * d.y);
            let cc = f.x * f.x + f.y * f.y - radius * radius;
            let disc = bb * bb - 4.0 * aa * cc;
            if disc < 0.0 {
                return;
            }
            let sq = disc.sqrt();
            for t in [(-bb - sq) / (2.0 * aa), (-bb + sq) / (2.0 * aa)] {
                if (-1e-9..=1.0 + 1e-9).contains(&t) {
                    let p = p0.add(d.scale(t.clamp(0.0, 1.0)));
                    if arc_accepts(p, *center, *start_deg, *sweep_deg, *full) {
                        out.push(p);
                    }
                }
            }
        }
        (
            Prim::Arc { center: c0, radius: r0, start_deg: s0, sweep_deg: w0, full: f0 },
            Prim::Arc { center: c1, radius: r1, start_deg: s1, sweep_deg: w1, full: f1 },
        ) => {
            let d = c1.distance(*c0);
            if d < 1e-12 || d > r0 + r1 + 1e-9 || d < (r0 - r1).abs() - 1e-9 {
                return;
            }
            let a = (r0 * r0 - r1 * r1 + d * d) / (2.0 * d);
            let h2 = r0 * r0 - a * a;
            let h = if h2 > 0.0 { h2.sqrt() } else { 0.0 };
            let ex = (c1.x - c0.x) / d;
            let ey = (c1.y - c0.y) / d;
            let mid = Pt::new(c0.x + a * ex, c0.y + a * ey);
            for sign in [-1.0, 1.0] {
                let p = Pt::new(mid.x - sign * h * ey, mid.y + sign * h * ex);
                if arc_accepts(p, *c0, *s0, *w0, *f0) && arc_accepts(p, *c1, *s1, *w1, *f1) {
                    out.push(p);
                }
            }
        }
    }
}

/// All intersections between two plan entities (display snap approximation for curves).
pub fn entity_intersections(a: &Entity, b: &Entity) -> Vec<Pt> {
    let pa = prims_of(a);
    let pb = prims_of(b);
    let mut out = Vec::new();
    for x in &pa {
        for y in &pb {
            prim_intersections(x, y, &mut out);
        }
    }
    out
}

/// Three-point circular arc (start, point on arc, end) → `(center, radius, start_deg, sweep_deg)`.
pub fn arc_from_three_points(p1: Pt, p2: Pt, p3: Pt) -> Option<(Pt, f64, f64, f64)> {
    let ax = p1.x;
    let ay = p1.y;
    let bx = p2.x;
    let by = p2.y;
    let cx = p3.x;
    let cy = p3.y;
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-12 {
        return None;
    }
    let a2 = ax * ax + ay * ay;
    let b2 = bx * bx + by * by;
    let c2 = cx * cx + cy * cy;
    let ux = (a2 * (by - cy) + b2 * (cy - ay) + c2 * (ay - by)) / d;
    let uy = (a2 * (cx - bx) + b2 * (ax - cx) + c2 * (bx - ax)) / d;
    let center = Pt::new(ux, uy);
    let radius = center.distance(p1);
    let a1 = (p1.y - center.y).atan2(p1.x - center.x).to_degrees();
    let a2m = (p2.y - center.y).atan2(p2.x - center.x).to_degrees();
    let a3 = (p3.y - center.y).atan2(p3.x - center.x).to_degrees();
    // Choose the sweep from p1 to p3 that passes through p2.
    let ccw_to_p3 = norm_deg(a3 - a1);
    let ccw_to_p2 = norm_deg(a2m - a1);
    let sweep = if ccw_to_p2 <= ccw_to_p3 + 1e-9 { ccw_to_p3 } else { ccw_to_p3 - 360.0 };
    Some((center, radius, a1, sweep))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"{
      "schema":"scarpa.plan/1","name":"sample",
      "paper":{"width_um":420000,"height_um":297000},
      "layers":[
        {"name":"0","color":"#1B222A","lineweight_mm":0.25,"linetype":"continuous","visible":true,"locked":false},
        {"name":"walls","color":"#1B222A","lineweight_mm":0.5,"linetype":"continuous","visible":true,"locked":false},
        {"name":"closed","color":"#00AA88","lineweight_mm":0.25,"linetype":"dashed","visible":false,"locked":false}
      ],
      "entities":[
        {"id":"e1","kind":"line","layer":"walls","state":"confirmed","provenance":"declared","a_um":[10000,10000],"b_um":[110000,10000]},
        {"id":"e2","kind":"polyline","layer":"walls","state":"confirmed","provenance":"declared","points_um":[[10000,10000],[10000,60000],[60000,60000]],"closed":false,"bulges_mdeg":[0,90000,0]},
        {"id":"e3","kind":"arc","layer":"walls","state":"confirmed","provenance":"declared","center_um":[50000,50000],"radius_um":20000,"start_mdeg":0,"sweep_mdeg":90000},
        {"id":"e4","kind":"circle","layer":"walls","state":"confirmed","provenance":"declared","center_um":[80000,40000],"radius_um":10000},
        {"id":"e5","kind":"ellipse","layer":"walls","state":"confirmed","provenance":"declared","center_um":[60000,20000],"major_radius_um":15000,"minor_radius_um":8000,"rotation_mdeg":30000,"start_mdeg":0,"sweep_mdeg":360000},
        {"id":"e6","kind":"spline","layer":"walls","state":"confirmed","provenance":"declared","control_points_um":[[10000,80000],[30000,100000],[50000,80000],[70000,100000]],"degree":3,"closed":false},
        {"id":"e7","kind":"text","layer":"walls","state":"confirmed","provenance":"declared","position_um":[20000,90000],"height_um":3000,"rotation_mdeg":0,"text":"STUDY"},
        {"id":"e8","kind":"line","layer":"closed","state":"proposed","provenance":"agent","a_um":[20000,20000],"b_um":[30000,30000]}
      ],"next_id":9
    }"##;

    fn model() -> PlanModel {
        PlanModel::from_json(SAMPLE).unwrap()
    }

    #[test]
    fn parses_export_and_bounds() {
        let m = model();
        assert_eq!(m.name, "sample");
        assert_eq!(m.entities.len(), 8);
        assert_eq!(m.proposed_count(), 1);
        assert_eq!(m.confirmed_count(), 7);
        assert_eq!(m.layers.len(), 3);
        assert_eq!(m.layer("walls").unwrap().lineweight_mm, 0.5);
        let (mn, mx) = m.bounds().unwrap();
        assert!(mn.x <= 10.0 && mn.y <= 10.0);
        assert!(mx.x >= 110.0 && mx.y >= 100.0);
        assert_eq!(m.paper_bounds().1, Pt::new(420.0, 297.0));
    }

    #[test]
    fn rejects_bad_schema_and_unknown_kind() {
        assert!(PlanModel::from_json("{}").is_err());
        let bad = SAMPLE.replace("\"kind\":\"text\"", "\"kind\":\"hatch\"");
        let err = PlanModel::from_json(&bad).unwrap_err();
        assert!(err.contains("hatch"), "{err}");
    }

    #[test]
    fn bulge_polyline_flattens_through_arc_midpoint() {
        // p0=(10,10) -> p1=(10,60), bulge +90° bends to the left of the chord: west.
        let start = Pt::new(10.0, 10.0);
        let end = Pt::new(10.0, 60.0);
        let (c, r, s, sw) = bulge_arc(start, end, 90_000).unwrap();
        assert!((r - 25.0 * 2.0_f64.sqrt()).abs() < 1e-6, "r={r}");
        assert!((sw - 90.0).abs() < 1e-9);
        let pts = sample_arc(c, r, s, sw, 32);
        assert!(pts.first().unwrap().distance(start) < 1e-6);
        assert!(pts.last().unwrap().distance(end) < 1e-6);
        // Centre lies west of the chord for a CCW arc.
        assert!(c.x < 10.0, "center={c:?}");
    }

    #[test]
    fn spline_samples_endpoints_and_is_continuous() {
        let cps = [Pt::new(0.0, 0.0), Pt::new(10.0, 20.0), Pt::new(20.0, 20.0), Pt::new(30.0, 0.0)];
        let pts = sample_spline(&cps, 3, false, 24);
        assert_eq!(pts.len(), 25);
        assert!(pts[0].distance(cps[0]) < 1e-9);
        assert!(pts[24].distance(cps[3]) < 1e-9);
        // Clamped B-spline stays inside the control polygon hull.
        for p in &pts {
            assert!(p.x >= -0.001 && p.x <= 30.001 && p.y >= -0.001 && p.y <= 20.001, "{p:?}");
        }
        let closed = sample_spline(&cps, 3, true, 24);
        assert!(closed[0].distance(closed[24]) < 1e-9);
        let straight = sample_spline(&[cps[0], cps[3]], 1, false, 24);
        assert_eq!(straight.len(), 2);
    }

    #[test]
    fn hit_test_finds_line_arc_circle_text_and_respects_hidden_layers() {
        let m = model();
        assert_eq!(m.hit_test(Pt::new(105.0, 10.5), 2.0).as_deref(), Some("e1"));
        // On the quarter arc at 45°.
        let on_arc = arc_point(Pt::new(50.0, 50.0), 20.0, 45.0);
        assert_eq!(m.hit_test(on_arc, 0.5).as_deref(), Some("e3"));
        // Outside the 0..90° sweep, the arc is not hit unless near endpoints.
        let off = arc_point(Pt::new(50.0, 50.0), 20.0, 225.0);
        assert_ne!(m.hit_test(off, 0.5).as_deref(), Some("e3"));
        // On the circle ring.
        assert_eq!(m.hit_test(Pt::new(90.0, 40.0), 0.5).as_deref(), Some("e4"));
        // Inside text box.
        assert_eq!(m.hit_test(Pt::new(25.0, 91.0), 0.2).as_deref(), Some("e7"));
        // Hidden-layer proposed line is not pickable.
        assert_eq!(m.hit_test(Pt::new(25.0, 25.0), 0.5), None);
    }

    #[test]
    fn marquee_window_encloses_and_crossing_touches() {
        let m = model();
        // Window around only circle e4 fully.
        let win = m.marquee_select(Pt::new(68.0, 28.0), Pt::new(92.0, 52.0), false);
        assert!(win.contains(&"e4".to_string()));
        assert!(!win.contains(&"e1".to_string()));
        // Crossing the same box: still e4, not e1.
        let cross = m.marquee_select(Pt::new(68.0, 28.0), Pt::new(92.0, 52.0), true);
        assert!(cross.contains(&"e4".to_string()));
        assert!(!cross.contains(&"e1".to_string()));
        // A thin crossing marquee over the west wall polyline touches it.
        let thin = m.marquee_select(Pt::new(5.0, 20.0), Pt::new(12.0, 30.0), true);
        assert!(thin.contains(&"e2".to_string()), "{thin:?}");
        let thin_win = m.marquee_select(Pt::new(5.0, 20.0), Pt::new(12.0, 30.0), false);
        assert!(!thin_win.contains(&"e2".to_string()));
    }

    #[test]
    fn select_by_kind_layer_and_id() {
        let m = model();
        assert_eq!(m.select_by("kind:line").unwrap(), vec!["e1".to_string(), "e8".to_string()]);
        assert_eq!(m.select_by("layer:walls").unwrap().len(), 7);
        assert_eq!(m.select_by("e4").unwrap(), vec!["e4".to_string()]);
        assert!(m.select_by("kind:hatch").unwrap_err().contains("hatch"));
        assert!(m.select_by("nope").unwrap_err().contains("nope"));
    }

    #[test]
    fn three_point_arc_passes_through_mid_point() {
        let (c, r, s, sw) = arc_from_three_points(Pt::new(10.0, 0.0), Pt::new(0.0, 10.0), Pt::new(-10.0, 0.0)).unwrap();
        assert!(c.distance(Pt::new(0.0, 0.0)) < 1e-6, "center {c:?}");
        assert!((r - 10.0).abs() < 1e-6);
        assert!((sw - 180.0).abs() < 1e-6, "sweep {sw}");
        assert!(angle_on_arc(90.0, s, sw));
        // Mirror order flips winding.
        let (_, _, s2, sw2) = arc_from_three_points(Pt::new(10.0, 0.0), Pt::new(0.0, -10.0), Pt::new(-10.0, 0.0)).unwrap();
        assert!((sw2 + 180.0).abs() < 1e-6, "sweep {sw2}");
        assert!(angle_on_arc(270.0, s2, sw2));
    }

    #[test]
    fn intersections_line_line_and_line_circle() {
        let m = model();
        let e1 = m.entity("e1").unwrap();
        let e4 = m.entity("e4").unwrap();
        let hits = entity_intersections(e1, e4);
        // y=10 line and circle centered (80,40) r=10: no intersection (gap 20).
        assert!(hits.is_empty());
        let e2 = m.entity("e2").unwrap();
        let hits = entity_intersections(e1, e2);
        assert!(hits.iter().any(|p| p.distance(Pt::new(10.0, 10.0)) < 1e-6), "{hits:?}");
    }
}
