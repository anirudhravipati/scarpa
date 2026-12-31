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

/// Contract bounds mirrored from `loop/src/plan.blood` so malformed export-json is a typed
/// parse error in the UI rather than silently falling back to the root paper size.
const COORDINATE_LIMIT_UM: i64 = 1_000_000_000_000_000;
const MAX_SCALE_DENOMINATOR: i64 = 1_000_000_000;
const VIEWPORT_ROTATION_LIMIT_MDEG: i64 = 360_000;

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

#[derive(Clone, Debug, Deserialize, Default)]
pub struct RawViewport {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub center_um: Vec<i64>,
    #[serde(default)]
    pub width_um: i64,
    #[serde(default)]
    pub height_um: i64,
    #[serde(default)]
    pub model_center_um: Vec<i64>,
    #[serde(default)]
    pub scale_denominator: i64,
    #[serde(default)]
    pub rotation_mdeg: i64,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct RawSheet {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub paper: Option<RawPaper>,
    #[serde(default)]
    pub entities: Vec<RawEntity>,
    #[serde(default)]
    pub viewports: Vec<RawViewport>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RawPlan {
    pub schema: String,
    pub name: String,
    pub paper: RawPaper,
    pub layers: Vec<RawLayer>,
    pub entities: Vec<RawEntity>,
    /// Schema 10 `sheets`; absent on schema-9 exports (a default layout1/vp1 is synthesised).
    #[serde(default)]
    pub sheets: Vec<RawSheet>,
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

/// Schema 10 paper-space viewport: a window on sheet paper that shows model space at
/// 1:`scale_denominator`, optionally rotated CCW about `model_center` (all mm / degrees).
#[derive(Clone, Debug, PartialEq)]
pub struct Viewport {
    pub id: String,
    pub center: Pt,
    pub width: f64,
    pub height: f64,
    pub model_center: Pt,
    pub scale_denominator: i64,
    pub rotation_deg: f64,
    pub locked: bool,
}

/// Schema 10 sheet (layout): paper size, paper-space entities and scaled viewports.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub id: String,
    pub name: String,
    pub paper_w_mm: f64,
    pub paper_h_mm: f64,
    pub entities: Vec<Entity>,
    pub viewports: Vec<Viewport>,
}

impl Sheet {
    pub fn paper_bounds(&self) -> (Pt, Pt) {
        (Pt::new(0.0, 0.0), Pt::new(self.paper_w_mm, self.paper_h_mm))
    }

    pub fn viewport(&self, id: &str) -> Option<&Viewport> {
        self.viewports.iter().find(|v| v.id == id)
    }
}

/// Which space an entity id lives in. Ids are unique across model and all sheets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntitySpace {
    Model,
    Sheet(usize),
}

#[derive(Clone, Debug)]
pub struct PlanModel {
    pub name: String,
    /// Root `paper` (default sheet page size; legacy schema-9 page for migrators).
    pub paper_w_mm: f64,
    pub paper_h_mm: f64,
    pub layers: Vec<Layer>,
    /// Model-space entities (true building size, schema 10).
    pub entities: Vec<Entity>,
    /// Sheets/layouts in tab order (schema 10; synthesised layout1/vp1 for schema-9 exports).
    pub sheets: Vec<Sheet>,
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

impl Sheet {
    /// Default single full-page 1:1 viewport sheet (schema-9 migration / blank plans).
    pub fn default_page(paper_w_mm: f64, paper_h_mm: f64, id: &str, name: &str) -> Sheet {
        let centre = Pt::new(paper_w_mm * 0.5, paper_h_mm * 0.5);
        Sheet {
            id: id.to_string(),
            name: name.to_string(),
            paper_w_mm,
            paper_h_mm,
            entities: Vec::new(),
            viewports: vec![Viewport {
                id: "vp1".into(),
                center: centre,
                width: paper_w_mm,
                height: paper_h_mm,
                model_center: centre,
                scale_denominator: 1,
                rotation_deg: 0.0,
                locked: false,
            }],
        }
    }
}

fn parse_entity_list(raw_list: &[RawEntity], seen: &mut Vec<String>) -> Result<Vec<Entity>, String> {
    let mut out = Vec::with_capacity(raw_list.len());
    for e in raw_list {
        if seen.iter().any(|id| id == &e.id) {
            return Err(format!("duplicate entity id '{}' across model and sheets", e.id));
        }
        seen.push(e.id.clone());
        let shape = shape_from_raw(e).map_err(|m| format!("entity {}: {m}", e.id))?;
        let state = match e.state.as_str() {
            "proposed" => EntityState::Proposed,
            "confirmed" => EntityState::Confirmed,
            other => return Err(format!("entity {}: unknown state '{other}'", e.id)),
        };
        out.push(Entity {
            id: e.id.clone(),
            layer: e.layer.clone(),
            kind: e.kind.clone(),
            state,
            provenance: e.provenance.clone(),
            shape,
            raw: e.clone(),
        });
    }
    Ok(out)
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
        if raw.paper.width_um <= 0 || raw.paper.height_um <= 0 {
            return Err("plan paper width and height must be positive micrometres".into());
        }
        if raw.paper.width_um > COORDINATE_LIMIT_UM || raw.paper.height_um > COORDINATE_LIMIT_UM {
            return Err("plan paper dimensions exceed the +/-1e15 um coordinate domain".into());
        }
        let paper_w_mm = um_to_mm(raw.paper.width_um);
        let paper_h_mm = um_to_mm(raw.paper.height_um);
        let mut seen_ids: Vec<String> = Vec::new();
        let entities = parse_entity_list(&raw.entities, &mut seen_ids)?;
        let mut sheets = Vec::with_capacity(raw.sheets.len());
        for (si, rs) in raw.sheets.iter().enumerate() {
            if rs.id.trim().is_empty() {
                return Err(format!("sheet #{si}: empty sheet id"));
            }
            if sheets.iter().any(|s: &Sheet| s.id == rs.id) {
                return Err(format!("duplicate sheet id '{}'", rs.id));
            }
            // Schema-10 sheets must carry their own valid paper; never silently fall back to
            // the root paper (the schema-9 no-sheets export is handled after this loop).
            let (sw_um, sh_um) = match &rs.paper {
                Some(p) => {
                    if p.width_um <= 0 || p.height_um <= 0 {
                        return Err(format!("sheet '{}': paper width and height must be positive micrometres", rs.id));
                    }
                    if p.width_um > COORDINATE_LIMIT_UM || p.height_um > COORDINATE_LIMIT_UM {
                        return Err(format!("sheet '{}': paper dimensions exceed the +/-1e15 um coordinate domain", rs.id));
                    }
                    (p.width_um, p.height_um)
                }
                None => return Err(format!("sheet '{}': missing paper (schema-10 sheets require paper)", rs.id)),
            };
            let (sw, sh) = (um_to_mm(sw_um), um_to_mm(sh_um));
            let sheet_entities = parse_entity_list(&rs.entities, &mut seen_ids)?;
            let mut viewports = Vec::with_capacity(rs.viewports.len());
            for rv in &rs.viewports {
                if rv.id.trim().is_empty() {
                    return Err(format!("sheet '{}': empty viewport id", rs.id));
                }
                if viewports.iter().any(|v: &Viewport| v.id == rv.id) {
                    return Err(format!("sheet '{}': duplicate viewport id '{}'", rs.id, rv.id));
                }
                let center = pair(&rv.center_um).map_err(|m| format!("viewport {}: {m}", rv.id))?;
                let model_center = pair(&rv.model_center_um).map_err(|m| format!("viewport {}: {m}", rv.id))?;
                let (cx_um, cy_um) = (rv.center_um[0], rv.center_um[1]);
                let width = um_to_mm(rv.width_um);
                let height = um_to_mm(rv.height_um);
                if rv.width_um <= 0 || rv.height_um <= 0 {
                    return Err(format!("viewport '{}': width and height must be positive", rv.id));
                }
                if rv.width_um > COORDINATE_LIMIT_UM || rv.height_um > COORDINATE_LIMIT_UM {
                    return Err(format!("viewport '{}': width and height exceed the +/-1e15 um coordinate domain", rv.id));
                }
                if cx_um < 0 || cy_um < 0 || cx_um > sw_um || cy_um > sh_um {
                    return Err(format!(
                        "viewport '{}': geometry outside paper — centre ({cx_um}, {cy_um}) lies outside page bounds 0..{sw_um} x 0..{sh_um} um",
                        rv.id
                    ));
                }
                let cx2 = cx_um as i128 * 2;
                let cy2 = cy_um as i128 * 2;
                let w2 = rv.width_um as i128;
                let h2 = rv.height_um as i128;
                let x_exact = cx2 - w2 >= 0 && cx2 + w2 <= sw_um as i128 * 2;
                let x_full_odd = rv.width_um == sw_um && (cx_um == sw_um / 2 || cx_um == (sw_um + 1) / 2);
                if !(x_exact || x_full_odd) {
                    return Err(format!(
                        "viewport '{}': geometry outside paper — rect lies outside page bounds 0..{sw_um} x 0..{sh_um} um",
                        rv.id
                    ));
                }
                let y_exact = cy2 - h2 >= 0 && cy2 + h2 <= sh_um as i128 * 2;
                let y_full_odd = rv.height_um == sh_um && (cy_um == sh_um / 2 || cy_um == (sh_um + 1) / 2);
                if !(y_exact || y_full_odd) {
                    return Err(format!(
                        "viewport '{}': geometry outside paper — rect lies outside page bounds 0..{sw_um} x 0..{sh_um} um",
                        rv.id
                    ));
                }
                if rv.model_center_um[0].abs() > COORDINATE_LIMIT_UM || rv.model_center_um[1].abs() > COORDINATE_LIMIT_UM {
                    return Err(format!("viewport '{}': model_center lies outside the bounded +/-1e15 um coordinate domain", rv.id));
                }
                if rv.scale_denominator <= 0 {
                    return Err(format!("viewport '{}': scale_denominator must be positive", rv.id));
                }
                if rv.scale_denominator > MAX_SCALE_DENOMINATOR {
                    return Err(format!(
                        "viewport '{}': scale_denominator {} exceeds the maximum {MAX_SCALE_DENOMINATOR}",
                        rv.id, rv.scale_denominator
                    ));
                }
                if rv.rotation_mdeg < -VIEWPORT_ROTATION_LIMIT_MDEG || rv.rotation_mdeg > VIEWPORT_ROTATION_LIMIT_MDEG {
                    return Err(format!(
                        "viewport '{}': rotation_mdeg {} must satisfy |rotation| <= {VIEWPORT_ROTATION_LIMIT_MDEG}",
                        rv.id, rv.rotation_mdeg
                    ));
                }
                viewports.push(Viewport {
                    id: rv.id.clone(),
                    center,
                    width,
                    height,
                    model_center,
                    scale_denominator: rv.scale_denominator,
                    rotation_deg: rv.rotation_mdeg as f64 / 1000.0,
                    locked: rv.locked,
                });
            }
            let name = if rs.name.trim().is_empty() { rs.id.clone() } else { rs.name.clone() };
            sheets.push(Sheet {
                id: rs.id.clone(),
                name,
                paper_w_mm: sw,
                paper_h_mm: sh,
                entities: sheet_entities,
                viewports,
            });
        }
        if sheets.is_empty() {
            // Schema 9 export (no `sheets` key): the old paper-space drawing is now model
            // space and gets the default layout1/vp1 full-page 1:1 sheet.
            if paper_w_mm <= 0.0 || paper_h_mm <= 0.0 {
                return Err("plan paper size must be positive".into());
            }
            sheets.push(Sheet::default_page(paper_w_mm, paper_h_mm, "layout1", "Layout1"));
        }
        Ok(PlanModel {
            name: raw.name,
            paper_w_mm,
            paper_h_mm,
            layers,
            entities,
            sheets,
            next_id: raw.next_id,
        })
    }

    pub fn layer(&self, name: &str) -> Option<&Layer> {
        self.layers.iter().find(|l| l.name == name)
    }

    pub fn layer_color(&self, name: &str, fallback: u32) -> u32 {
        self.layer(name).map(|l| l.color).unwrap_or(fallback)
    }

    pub fn sheet_index(&self, id: &str) -> Option<usize> {
        self.sheets.iter().position(|s| s.id == id)
    }

    /// Entities of one space in declaration/draw order.
    pub fn space_entities(&self, space: EntitySpace) -> &[Entity] {
        match space {
            EntitySpace::Model => &self.entities,
            EntitySpace::Sheet(i) => self.sheets.get(i).map(|s| s.entities.as_slice()).unwrap_or(&[]),
        }
    }

    /// All entities across model space and every sheet (ids are unique document-wide).
    pub fn all_entities(&self) -> impl Iterator<Item = &Entity> {
        self.entities.iter().chain(self.sheets.iter().flat_map(|s| s.entities.iter()))
    }

    pub fn entity_location(&self, id: &str) -> Option<(EntitySpace, &Entity)> {
        if let Some(e) = self.entities.iter().find(|e| e.id == id) {
            return Some((EntitySpace::Model, e));
        }
        for (i, s) in self.sheets.iter().enumerate() {
            if let Some(e) = s.entities.iter().find(|e| e.id == id) {
                return Some((EntitySpace::Sheet(i), e));
            }
        }
        None
    }

    pub fn entity_space(&self, id: &str) -> Option<EntitySpace> {
        self.entity_location(id).map(|(sp, _)| sp)
    }

    pub fn entity(&self, id: &str) -> Option<&Entity> {
        self.entity_location(id).map(|(_, e)| e)
    }

    pub fn layer_entity_count(&self, layer: &str) -> usize {
        self.all_entities().filter(|e| e.layer == layer).count()
    }

    pub fn proposed_entities(&self) -> Vec<&Entity> {
        self.all_entities().filter(|e| e.is_proposed()).collect()
    }

    pub fn confirmed_count(&self) -> usize {
        self.all_entities().filter(|e| !e.is_proposed()).count()
    }

    pub fn proposed_count(&self) -> usize {
        self.all_entities().filter(|e| e.is_proposed()).count()
    }

    pub fn paper_bounds(&self) -> (Pt, Pt) {
        (Pt::new(0.0, 0.0), Pt::new(self.paper_w_mm, self.paper_h_mm))
    }

    /// Model-space extents (true building size).
    pub fn bounds(&self) -> Option<(Pt, Pt)> {
        bounds_of(&self.entities)
    }

    pub fn selection_bounds_in(&self, space: EntitySpace, ids: &[String]) -> Option<(Pt, Pt)> {
        let ents = self.space_entities(space);
        let mut out: Option<(Pt, Pt)> = None;
        for id in ids {
            if let Some(e) = ents.iter().find(|e| &e.id == id) {
                let (a, b) = entity_aabb(e);
                out = Some(match out {
                    None => (a, b),
                    Some((mn, mx)) => (Pt::new(mn.x.min(a.x), mn.y.min(a.y)), Pt::new(mx.x.max(b.x), mx.y.max(b.y))),
                });
            }
        }
        out
    }

    pub fn selection_bounds(&self, ids: &[String]) -> Option<(Pt, Pt)> {
        self.selection_bounds_in(EntitySpace::Model, ids)
    }

    /// Entities of `space` whose stroke is within `tol_world` of `p`, topmost first.
    pub fn hit_candidates_in(&self, space: EntitySpace, p: Pt, tol_world: f64) -> Vec<&Entity> {
        self.space_entities(space)
            .iter()
            .rev()
            .filter(|e| self.layer(&e.layer).map(|l| l.visible).unwrap_or(true))
            .filter(|e| entity_distance(e, p) <= tol_world)
            .collect()
    }

    pub fn hit_test_in(&self, space: EntitySpace, p: Pt, tol_world: f64) -> Option<&str> {
        self.hit_candidates_in(space, p, tol_world).first().map(|e| e.id.as_str())
    }

    /// Entities in model space (legacy default used by model-only edits/tests).
    pub fn hit_candidates(&self, p: Pt, tol_world: f64) -> Vec<&Entity> {
        self.hit_candidates_in(EntitySpace::Model, p, tol_world)
    }

    pub fn hit_test(&self, p: Pt, tol_world: f64) -> Option<&str> {
        self.hit_test_in(EntitySpace::Model, p, tol_world)
    }

    /// Window (encloses, left→right) or crossing (touches, right→left) selection in `space`.
    pub fn marquee_select_in(&self, space: EntitySpace, a: Pt, b: Pt, crossing: bool) -> Vec<String> {
        let min = Pt::new(a.x.min(b.x), a.y.min(b.y));
        let max = Pt::new(a.x.max(b.x), a.y.max(b.y));
        let mut ids = Vec::new();
        for e in self.space_entities(space) {
            if !self.layer(&e.layer).map(|l| l.visible).unwrap_or(true) {
                continue;
            }
            if marquee_match(e, min, max, crossing) {
                ids.push(e.id.clone());
            }
        }
        ids
    }

    pub fn marquee_select(&self, a: Pt, b: Pt, crossing: bool) -> Vec<String> {
        self.marquee_select_in(EntitySpace::Model, a, b, crossing)
    }

    pub fn select_by(&self, spec: &str) -> Result<Vec<String>, String> {
        let s = spec.trim();
        if s.is_empty() {
            return Ok(Vec::new());
        }
        if s.eq_ignore_ascii_case("all") {
            return Ok(self.all_entities().map(|e| e.id.clone()).collect());
        }
        if let Some(kind) = s.strip_prefix("kind:") {
            let ids: Vec<String> = self.all_entities().filter(|e| e.kind().eq_ignore_ascii_case(kind.trim())).map(|e| e.id.clone()).collect();
            if ids.is_empty() {
                return Err(format!("no entities of kind '{}'", kind.trim()));
            }
            return Ok(ids);
        }
        if let Some(layer) = s.strip_prefix("layer:") {
            let ids: Vec<String> = self.all_entities().filter(|e| e.layer.eq_ignore_ascii_case(layer.trim())).map(|e| e.id.clone()).collect();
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

fn bounds_of(entities: &[Entity]) -> Option<(Pt, Pt)> {
    let mut out: Option<(Pt, Pt)> = None;
    for e in entities {
        let (a, b) = entity_aabb(e);
        out = Some(match out {
            None => (a, b),
            Some((mn, mx)) => (Pt::new(mn.x.min(a.x), mn.y.min(a.y)), Pt::new(mx.x.max(b.x), mx.y.max(b.y))),
        });
    }
    out
}

impl Viewport {
    /// Paper-space rectangle `(min, max)` of the viewport window on the sheet.
    pub fn paper_rect(&self) -> (Pt, Pt) {
        let hw = self.width * 0.5;
        let hh = self.height * 0.5;
        (
            Pt::new(self.center.x - hw, self.center.y - hh),
            Pt::new(self.center.x + hw, self.center.y + hh),
        )
    }

    /// Model mm → paper mm: `paper = center + R(rotation) · ((p − model_center) / N)`.
    /// Rotation is counter-clockwise in the y-up model/paper plane.
    pub fn model_to_paper(&self, p: Pt) -> Pt {
        let n = self.scale_denominator.max(1) as f64;
        let q = Pt::new((p.x - self.model_center.x) / n, (p.y - self.model_center.y) / n);
        let r = self.rotation_deg.to_radians();
        let (s, c) = (r.sin(), r.cos());
        let rot = Pt::new(q.x * c - q.y * s, q.x * s + q.y * c);
        self.center.add(rot)
    }

    /// Inverse of `model_to_paper`: paper mm → model mm.
    pub fn paper_to_model(&self, p: Pt) -> Pt {
        let q = p.sub(self.center);
        let r = (-self.rotation_deg).to_radians();
        let (s, c) = (r.sin(), r.cos());
        let unrot = Pt::new(q.x * c - q.y * s, q.x * s + q.y * c);
        let n = self.scale_denominator.max(1) as f64;
        Pt::new(self.model_center.x + unrot.x * n, self.model_center.y + unrot.y * n)
    }

    /// Similarity-transform a model-space entity into paper-space coordinates for display.
    /// Uniform scale/rotation/translation preserves bulge arcs, arc sweeps and spline degree;
    /// radii/heights scale by 1/N and rotations add the viewport rotation.
    pub fn transform_entity(&self, e: &Entity) -> Entity {
        let k = 1.0 / self.scale_denominator.max(1) as f64;
        let t = |p: Pt| self.model_to_paper(p);
        let shape = match &e.shape {
            Shape::Line { a, b } => Shape::Line { a: t(*a), b: t(*b) },
            Shape::Polyline { pts, bulges_mdeg, closed } => Shape::Polyline {
                pts: pts.iter().map(|p| t(*p)).collect(),
                bulges_mdeg: bulges_mdeg.clone(),
                closed: *closed,
            },
            Shape::Arc { center, radius, start_deg, sweep_deg } => Shape::Arc {
                center: t(*center),
                radius: radius * k,
                start_deg: start_deg + self.rotation_deg,
                sweep_deg: *sweep_deg,
            },
            Shape::Circle { center, radius } => Shape::Circle { center: t(*center), radius: radius * k },
            Shape::Ellipse { center, major, minor, rotation_deg, start_deg, sweep_deg } => Shape::Ellipse {
                center: t(*center),
                major: major * k,
                minor: minor * k,
                rotation_deg: rotation_deg + self.rotation_deg,
                start_deg: *start_deg,
                sweep_deg: *sweep_deg,
            },
            Shape::Spline { control_points, degree, closed } => Shape::Spline {
                control_points: control_points.iter().map(|p| t(*p)).collect(),
                degree: *degree,
                closed: *closed,
            },
            Shape::Text { position, height, rotation_deg, text } => Shape::Text {
                position: t(*position),
                height: height * k,
                rotation_deg: rotation_deg + self.rotation_deg,
                text: text.clone(),
            },
        };
        Entity { shape, ..e.clone() }
    }
}

/// Liang–Barsky segment clip against an axis-aligned rectangle `[min, max]`.
/// Returns the clipped endpoints, or `None` when the segment misses the rectangle.
pub fn clip_segment_to_rect(a: Pt, b: Pt, min: Pt, max: Pt) -> Option<(Pt, Pt)> {
    if min.x > max.x || min.y > max.y {
        return None;
    }
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    let checks = [(a.x - min.x, -dx), (max.x - a.x, dx), (a.y - min.y, -dy), (max.y - a.y, dy)];
    for (q, p) in checks {
        if p.abs() < 1e-18 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            if r > t1 {
                return None;
            }
            if r > t0 {
                t0 = r;
            }
        } else {
            if r < t0 {
                return None;
            }
            if r < t1 {
                t1 = r;
            }
        }
    }
    Some((
        Pt::new(a.x + t0 * dx, a.y + t0 * dy),
        Pt::new(a.x + t1 * dx, a.y + t1 * dy),
    ))
}

/// Clip an open polyline to a rectangle, returning the visible runs (each with ≥2 points).
pub fn clip_polyline_to_rect(pts: &[Pt], min: Pt, max: Pt) -> Vec<Vec<Pt>> {
    let mut runs: Vec<Vec<Pt>> = Vec::new();
    let mut cur: Vec<Pt> = Vec::new();
    let mut last_end: Option<Pt> = None;
    let mut flush = |cur: &mut Vec<Pt>, runs: &mut Vec<Vec<Pt>>| {
        if cur.len() >= 2 {
            runs.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    };
    for w in pts.windows(2) {
        match clip_segment_to_rect(w[0], w[1], min, max) {
            Some((p0, p1)) => {
                let continues = last_end.map(|e| e.distance(p0) < 1e-9).unwrap_or(false) && !cur.is_empty();
                if !continues {
                    flush(&mut cur, &mut runs);
                    cur.push(p0);
                }
                if cur.last().map(|p| p.distance(p1) > 1e-9).unwrap_or(true) {
                    cur.push(p1);
                } else {
                    // Zero-length visible sliver: keep the point only if the run continues later.
                }
                last_end = Some(p1);
            }
            None => {
                flush(&mut cur, &mut runs);
                last_end = None;
            }
        }
    }
    flush(&mut cur, &mut runs);
    runs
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

/// World-mm flattening accuracy for display/pick geometry (sagitta bound).
/// Exact measurements and commits stay in Blood; UI sampling is for painting, hit
/// testing, snapping, marquee and previews. Viewport painting uses a tighter zoom-aware
/// world tolerance (≤0.2 screen px sagitta, clamped 0.002–0.05 mm).
pub const MODEL_CURVE_TOL_MM: f64 = 0.02;
pub const CURVE_TOL_MIN_MM: f64 = 0.002;
pub const CURVE_TOL_MAX_MM: f64 = 0.05;
pub const MAX_CURVE_SEGMENTS: usize = 4096;
const MAX_SPLINE_DEPTH: u32 = 12;

/// Chords needed so a circular arc of `radius` has sagitta ≤ `tol`: dθ = 2·acos(1 − tol/r).
pub fn arc_steps_for(radius: f64, sweep_deg: f64, tol: f64) -> usize {
    let sweep = sweep_deg.abs();
    if sweep <= 1e-9 {
        return 2;
    }
    let tol = tol.max(1e-9);
    let dtheta = if radius > tol {
        2.0 * (1.0 - tol / radius).clamp(-1.0, 1.0).acos()
    } else {
        std::f64::consts::FRAC_PI_2
    };
    let steps = (sweep.to_radians() / dtheta.max(1e-6)).ceil();
    (steps as usize).clamp(8, MAX_CURVE_SEGMENTS)
}

pub fn sample_arc(center: Pt, radius: f64, start_deg: f64, sweep_deg: f64, steps: usize) -> Vec<Pt> {
    let n = steps.max(2);
    (0..=n)
        .map(|i| arc_point(center, radius, start_deg + sweep_deg * (i as f64) / (n as f64)))
        .collect()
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

/// Adaptive ellipse/elliptical-arc flattening: steps from the maximum radius so every
/// chord sagitta is ≤ `tol` (bounded by ``MAX_CURVE_SEGMENTS``).
pub fn flatten_ellipse_tol(center: Pt, major: f64, minor: f64, rotation_deg: f64, start_deg: f64, sweep_deg: f64, tol: f64) -> Vec<Pt> {
    let rmax = major.abs().max(minor.abs());
    let steps = arc_steps_for(rmax, sweep_deg, tol);
    sample_ellipse(center, major, minor, rotation_deg, start_deg, sweep_deg, steps)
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
    // Uniform clamped knots: the span is floor(t) + p, clamped to the last span.
    let span = ((t.floor() as usize) + p).min(n - 1);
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

fn spline_eval(cps: &[Pt], p: usize, closed: bool, u: f64) -> Pt {
    if closed { spline_closed_point(cps, p, u) } else { spline_open_point(cps, p, u) }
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
        .map(|i| spline_eval(cps, p, closed, i as f64 / n as f64))
        .collect()
}

fn flatness_deviation(p0: Pt, p1: Pt, pm: Pt, q1: Pt, q3: Pt) -> f64 {
    dist_point_segment(pm, p0, p1)
        .max(dist_point_segment(q1, p0, p1))
        .max(dist_point_segment(q3, p0, p1))
}

#[allow(clippy::too_many_arguments)]
fn flatten_spline_rec(
    cps: &[Pt],
    p: usize,
    closed: bool,
    u0: f64,
    p0: Pt,
    u1: f64,
    p1: Pt,
    depth: u32,
    tol: f64,
    out: &mut Vec<Pt>,
    segments: &mut usize,
) {
    if *segments >= MAX_CURVE_SEGMENTS.saturating_sub(1) {
        out.push(p1);
        return;
    }
    let um = 0.5 * (u0 + u1);
    let pm = spline_eval(cps, p, closed, um);
    let q1 = spline_eval(cps, p, closed, u0 + 0.25 * (u1 - u0));
    let q3 = spline_eval(cps, p, closed, u0 + 0.75 * (u1 - u0));
    let dev = flatness_deviation(p0, p1, pm, q1, q3);
    if dev <= tol || depth >= MAX_SPLINE_DEPTH {
        out.push(p1);
        *segments += 1;
        return;
    }
    flatten_spline_rec(cps, p, closed, u0, p0, um, pm, depth + 1, tol, out, segments);
    flatten_spline_rec(cps, p, closed, um, pm, u1, p1, depth + 1, tol, out, segments);
}

/// Adaptive B-spline flattening by recursive flatness subdivision (midpoint and quarter
/// points within `tol` of the chord, mirroring Blood's flattening test). Handles 2–1024
/// control points, open clamped and closed periodic, degree 1–3; bounded by
/// `MAX_SPLINE_DEPTH` and `MAX_CURVE_SEGMENTS`. Degree-1 curves are exact control polygons.
pub fn flatten_spline_tol(cps: &[Pt], degree: usize, closed: bool, tol: f64) -> Vec<Pt> {
    if cps.is_empty() {
        return Vec::new();
    }
    if cps.len() == 1 {
        return vec![cps[0]];
    }
    let p = degree.clamp(1, 3).min(cps.len() - 1);
    if p == 1 {
        let mut v = cps.to_vec();
        if closed && cps.len() >= 3 {
            v.push(cps[0]);
        }
        return v;
    }
    let tol = tol.max(1e-9);
    let p0 = spline_eval(cps, p, closed, 0.0);
    let p1 = spline_eval(cps, p, closed, 1.0);
    let mut out = vec![p0];
    let mut segments = 0usize;
    flatten_spline_rec(cps, p, closed, 0.0, p0, 1.0, p1, 0, tol, &mut out, &mut segments);
    if closed && out.len() >= 2 {
        // Closed periodic curves return to the start; pin closure exactly.
        let first = out[0];
        if let Some(last) = out.last_mut() {
            *last = first;
        }
    }
    out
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

/// Flattened world-mm polyline at the model curve tolerance (0.02 mm sagitta bound).
/// Used for bounds, marquee, hit tests, snapping and intersections.
pub fn flatten_entity(e: &Entity) -> Vec<Pt> {
    flatten_entity_tol(e, MODEL_CURVE_TOL_MM)
}

/// Flattened world-mm polyline with an explicit sagitta tolerance (viewport painting
/// passes a zoom-aware tolerance; picking uses `MODEL_CURVE_TOL_MM`).
pub fn flatten_entity_tol(e: &Entity, tol: f64) -> Vec<Pt> {
    match &e.shape {
        Shape::Line { a, b } => vec![*a, *b],
        Shape::Polyline { pts, bulges_mdeg, closed } => flatten_polyline_tol(pts, bulges_mdeg, *closed, tol),
        Shape::Arc { center, radius, start_deg, sweep_deg } => {
            sample_arc(*center, *radius, *start_deg, *sweep_deg, arc_steps_for(*radius, *sweep_deg, tol))
        }
        Shape::Circle { center, radius } => sample_arc(*center, *radius, 0.0, 360.0, arc_steps_for(*radius, 360.0, tol)),
        Shape::Ellipse { center, major, minor, rotation_deg, start_deg, sweep_deg } => {
            flatten_ellipse_tol(*center, *major, *minor, *rotation_deg, *start_deg, *sweep_deg, tol)
        }
        Shape::Spline { control_points, degree, closed } => flatten_spline_tol(control_points, *degree, *closed, tol),
        Shape::Text { position, height, text, .. } => {
            let (a, b) = text_bbox(*position, *height, text);
            vec![a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y), a]
        }
    }
}

pub fn flatten_polyline(pts: &[Pt], bulges_mdeg: &[i64], closed: bool) -> Vec<Pt> {
    flatten_polyline_tol(pts, bulges_mdeg, closed, MODEL_CURVE_TOL_MM)
}

pub fn flatten_polyline_tol(pts: &[Pt], bulges_mdeg: &[i64], closed: bool, tol: f64) -> Vec<Pt> {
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
                let arc = sample_arc(c, r, start, sweep, arc_steps_for(r, sweep, tol));
                for p in arc.into_iter().skip(1) {
                    out.push(p);
                }
                continue;
            }
        }
        out.push(p1);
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

    const SCHEMA10: &str = r##"{
      "schema":"scarpa.plan/1","name":"s10",
      "paper":{"width_um":420000,"height_um":297000},
      "layers":[
        {"name":"0","color":"#1B222A","lineweight_mm":0.25,"linetype":"continuous","visible":true,"locked":false},
        {"name":"sheet","color":"#1B222A","lineweight_mm":0.25,"linetype":"continuous","visible":true,"locked":false}
      ],
      "entities":[
        {"id":"e1","kind":"line","layer":"0","state":"confirmed","a_um":[0,0],"b_um":[1000000,0]},
        {"id":"e2","kind":"circle","layer":"0","state":"proposed","center_um":[500000,0],"radius_um":100000}
      ],
      "sheets":[
        {"id":"layout1","name":"Layout1","paper":{"width_um":420000,"height_um":297000},
         "entities":[
           {"id":"e3","kind":"text","layer":"sheet","state":"confirmed","position_um":[10000,10000],"height_um":3500,"rotation_mdeg":0,"text":"TITLE"},
           {"id":"e4","kind":"line","layer":"sheet","state":"proposed","a_um":[0,0],"b_um":[420000,0]}
         ],
         "viewports":[
           {"id":"vp1","center_um":[210000,148500],"width_um":380000,"height_um":250000,"model_center_um":[500000,0],"scale_denominator":100,"rotation_mdeg":0,"locked":false}
         ]},
        {"id":"A101","name":"Plan","paper":{"width_um":594000,"height_um":420000},"entities":[],"viewports":[
           {"id":"vp1","center_um":[297000,210000],"width_um":500000,"height_um":380000,"model_center_um":[0,0],"scale_denominator":1,"rotation_mdeg":90000,"locked":true}
         ]}
      ],
      "next_id":5
    }"##;

    #[test]
    fn schema10_parses_sheets_viewports_and_paper_entities() {
        let m = PlanModel::from_json(SCHEMA10).unwrap();
        assert_eq!(m.entities.len(), 2, "model space entities");
        assert_eq!(m.sheets.len(), 2, "sheets in declaration order");
        assert_eq!(m.sheets[0].id, "layout1");
        assert_eq!(m.sheets[0].name, "Layout1");
        assert!((m.sheets[0].paper_w_mm - 420.0).abs() < 1e-9);
        assert!((m.sheets[0].paper_h_mm - 297.0).abs() < 1e-9);
        assert_eq!(m.sheets[0].entities.len(), 2);
        assert_eq!(m.sheets[0].viewports.len(), 1);
        let vp = &m.sheets[0].viewports[0];
        assert_eq!(vp.id, "vp1");
        assert_eq!(vp.center, Pt::new(210.0, 148.5));
        assert_eq!((vp.width, vp.height), (380.0, 250.0));
        assert_eq!(vp.model_center, Pt::new(500.0, 0.0));
        assert_eq!(vp.scale_denominator, 100);
        assert_eq!(vp.rotation_deg, 0.0);
        assert!(!vp.locked);
        assert_eq!(m.sheets[1].id, "A101");
        assert_eq!(m.sheets[1].name, "Plan");
        assert!((m.sheets[1].paper_w_mm - 594.0).abs() < 1e-9);
        assert!((m.sheets[1].paper_h_mm - 420.0).abs() < 1e-9);
        let vp2 = &m.sheets[1].viewports[0];
        assert_eq!(vp2.scale_denominator, 1);
        assert_eq!(vp2.rotation_deg, 90.0);
        assert!(vp2.locked);

        // Document-wide id lookup and space classification.
        assert_eq!(m.entity_space("e1"), Some(EntitySpace::Model));
        assert_eq!(m.entity_space("e3"), Some(EntitySpace::Sheet(0)));
        assert_eq!(m.entity("e3").map(|e| e.id.as_str()), Some("e3"));
        assert!(matches!(m.entity("e3").unwrap().shape, Shape::Text { .. }));
        assert_eq!(m.entity_space("nope"), None);
        // Aggregate counts and layer counts include model + any sheet paper entities.
        assert_eq!((m.confirmed_count(), m.proposed_count()), (2, 2));
        assert_eq!(m.proposed_entities().len(), 2);
        assert_eq!(m.layer_entity_count("0"), 2);
        assert_eq!(m.layer_entity_count("sheet"), 2);
        assert_eq!(m.space_entities(EntitySpace::Sheet(0)).len(), 2);

        // Selecting/picking is space-aware; SELECT by kind/id spans all spaces.
        assert_eq!(m.hit_test_in(EntitySpace::Model, Pt::new(500.0, 0.5), 1.0).as_deref(), Some("e1"));
        assert_eq!(m.hit_test_in(EntitySpace::Sheet(0), Pt::new(100.0, 0.2), 0.5).as_deref(), Some("e4"));
        assert_ne!(m.hit_test_in(EntitySpace::Sheet(0), Pt::new(500.0, 0.5), 1.0), Some("e1"));
        let lines = m.select_by("kind:line").unwrap();
        assert_eq!(lines, vec!["e1".to_string(), "e4".to_string()]);
        assert_eq!(m.select_by("all").unwrap().len(), 4);
        assert_eq!(m.selection_bounds_in(EntitySpace::Sheet(0), &["e4".to_string()]).map(|(a, b)| (a.x, b.x)), Some((0.0, 420.0)));
        assert_eq!(m.bounds().unwrap().1, Pt::new(1000.0, 100.0), "model bounds stay true-size");
    }

    #[test]
    fn schema9_export_without_sheets_synthesises_layout1_vp1_full_page_1to1() {
        let m = model();
        assert_eq!(m.entities.len(), 8, "model entities are the old paper-space drawing");
        assert_eq!(m.sheets.len(), 1, "legacy exports get a default sheet");
        let s = &m.sheets[0];
        assert_eq!((s.id.as_str(), s.name.as_str()), ("layout1", "Layout1"));
        assert!((s.paper_w_mm - 420.0).abs() < 1e-9 && (s.paper_h_mm - 297.0).abs() < 1e-9);
        assert!(s.entities.is_empty());
        assert_eq!(s.viewports.len(), 1);
        let vp = &s.viewports[0];
        assert_eq!(vp.id, "vp1");
        assert_eq!(vp.center, Pt::new(210.0, 148.5));
        assert_eq!((vp.width, vp.height), (420.0, 297.0));
        assert_eq!(vp.model_center, Pt::new(210.0, 148.5));
        assert_eq!(vp.scale_denominator, 1);
        assert_eq!(vp.rotation_deg, 0.0);
        assert!(!vp.locked);
        // Full-page 1:1 at the page centre is the identity map.
        for p in [Pt::new(0.0, 0.0), Pt::new(210.0, 148.5), Pt::new(110.0, 10.0), Pt::new(420.0, 297.0)] {
            let paper = vp.model_to_paper(p);
            assert!(paper.distance(p) < 1e-9, "identity failed for {p:?} -> {paper:?}");
            assert!(vp.paper_to_model(paper).distance(p) < 1e-9);
        }
        assert_eq!(m.entity_space("e1"), Some(EntitySpace::Model));
        assert_eq!(m.hit_test(Pt::new(105.0, 10.5), 2.0).as_deref(), Some("e1"), "model picking unchanged");
        assert_eq!(m.proposed_count(), 1, "counts unchanged for migrated plan");
    }

    #[test]
    fn schema10_rejects_bad_viewport_geometry_and_duplicate_ids() {
        let bad_scale = SCHEMA10.replace("\"scale_denominator\":100", "\"scale_denominator\":0");
        assert!(PlanModel::from_json(&bad_scale).unwrap_err().contains("scale_denominator"));
        let bad_size = SCHEMA10.replace("\"width_um\":380000", "\"width_um\":0");
        assert!(PlanModel::from_json(&bad_size).unwrap_err().contains("width and height"));
        let dup_entity = SCHEMA10.replace("\"id\":\"e4\"", "\"id\":\"e1\"");
        assert!(PlanModel::from_json(&dup_entity).unwrap_err().contains("duplicate entity id"));
        let dup_sheet = SCHEMA10.replace("\"id\":\"A101\"", "\"id\":\"layout1\"");
        assert!(PlanModel::from_json(&dup_sheet).unwrap_err().contains("duplicate sheet id"));
    }

    #[test]
    fn schema10_rejects_invalid_sheet_paper_and_viewport_bounds() {
        let err = |json: String| PlanModel::from_json(&json).unwrap_err();

        // Sheet paper is required and validated; never silently falls back to the root paper.
        let missing = SCHEMA10.replace("\"paper\":{\"width_um\":594000,\"height_um\":420000},", "");
        let e = err(missing);
        assert!(e.contains("sheet 'A101'") && e.contains("missing paper"), "{e}");
        let zero_w = SCHEMA10.replace("\"width_um\":594000", "\"width_um\":0");
        let e = err(zero_w);
        assert!(e.contains("sheet 'A101'") && e.contains("paper width and height must be positive"), "{e}");
        let neg_h = SCHEMA10.replace("\"height_um\":420000", "\"height_um\":-1");
        let e = err(neg_h);
        assert!(e.contains("sheet 'A101'") && e.contains("paper width and height must be positive"), "{e}");
        let huge_paper = SCHEMA10.replace("\"width_um\":594000", "\"width_um\":1000000000000001");
        let e = err(huge_paper);
        assert!(e.contains("sheet 'A101'") && e.contains("coordinate domain"), "{e}");
        let bad_root = SCHEMA10.replacen(
            "\"paper\":{\"width_um\":420000,\"height_um\":297000}",
            "\"paper\":{\"width_um\":0,\"height_um\":297000}",
            1,
        );
        let e = err(bad_root);
        assert!(e.contains("plan paper") && e.contains("positive"), "{e}");

        // Viewport bounds: centre inside page, rect inside page, size bounds, model_center domain.
        let center_out = SCHEMA10.replace("\"center_um\":[210000,148500]", "\"center_um\":[500000,148500]");
        let e = err(center_out);
        assert!(e.contains("viewport 'vp1'") && e.contains("centre (500000, 148500)") && e.contains("outside page"), "{e}");
        let rect_out = SCHEMA10.replace("\"center_um\":[210000,148500]", "\"center_um\":[10000,148500]");
        let e = err(rect_out);
        assert!(e.contains("viewport 'vp1'") && e.contains("rect lies outside page"), "{e}");
        let vp_huge_w = SCHEMA10.replace("\"width_um\":380000", "\"width_um\":1000000000000001");
        let e = err(vp_huge_w);
        assert!(e.contains("viewport 'vp1'") && e.contains("coordinate domain"), "{e}");
        let vp_zero_h = SCHEMA10.replace("\"height_um\":250000", "\"height_um\":0");
        let e = err(vp_zero_h);
        assert!(e.contains("viewport 'vp1'") && e.contains("width and height must be positive"), "{e}");
        let mc_out = SCHEMA10.replace("\"model_center_um\":[0,0]", "\"model_center_um\":[1000000000000001,0]");
        let e = err(mc_out);
        assert!(e.contains("viewport 'vp1'") && e.contains("model_center"), "{e}");

        // Scale upper bound and rotation limit are validated; valid boundary rotation parses.
        let scale_high = SCHEMA10.replace("\"scale_denominator\":100", "\"scale_denominator\":1000000001");
        let e = err(scale_high);
        assert!(e.contains("viewport 'vp1'") && e.contains("exceeds the maximum 1000000000"), "{e}");
        let rot_high = SCHEMA10.replace("\"rotation_mdeg\":90000", "\"rotation_mdeg\":360001");
        let e = err(rot_high);
        assert!(e.contains("viewport 'vp1'") && e.contains("rotation_mdeg 360001") && e.contains("|rotation| <= 360000"), "{e}");
        let rot_neg_high = SCHEMA10.replace("\"rotation_mdeg\":90000", "\"rotation_mdeg\":-360001");
        let e = err(rot_neg_high);
        assert!(e.contains("|rotation| <= 360000"), "{e}");
        let rot_ok = SCHEMA10.replace("\"rotation_mdeg\":90000", "\"rotation_mdeg\":-360000");
        let m = PlanModel::from_json(&rot_ok).expect("boundary rotation -360000 is valid");
        assert_eq!(m.sheets[1].viewports[0].rotation_deg, -360.0);
    }

    #[test]
    fn viewport_transform_maps_1to1_1to100_and_rotation_and_transforms_entities() {
        // 1:100 mapping: model point at model_center lands at paper center; 1000 mm model = 10 mm paper.
        let vp = Viewport {
            id: "vp1".into(),
            center: Pt::new(210.0, 148.5),
            width: 380.0,
            height: 250.0,
            model_center: Pt::new(0.0, 0.0),
            scale_denominator: 100,
            rotation_deg: 0.0,
            locked: false,
        };
        assert_eq!(vp.paper_rect(), (Pt::new(20.0, 23.5), Pt::new(400.0, 273.5)));
        assert!(vp.model_to_paper(Pt::new(0.0, 0.0)).distance(Pt::new(210.0, 148.5)) < 1e-9);
        assert!(vp.model_to_paper(Pt::new(1000.0, 0.0)).distance(Pt::new(220.0, 148.5)) < 1e-9);
        assert!(vp.model_to_paper(Pt::new(0.0, 2000.0)).distance(Pt::new(210.0, 168.5)) < 1e-9);
        let d_model = Pt::new(1000.0, 0.0).distance(Pt::new(0.0, 0.0));
        let d_paper = vp.model_to_paper(Pt::new(1000.0, 0.0)).distance(vp.model_to_paper(Pt::new(0.0, 0.0)));
        assert!((d_paper - d_model / 100.0).abs() < 1e-9, "1:100 scale: {d_paper} vs {}", d_model / 100.0);
        for p in [Pt::new(1234.0, -567.0), Pt::new(-2500.0, 3100.0), Pt::new(0.0, 0.0)] {
            assert!(vp.paper_to_model(vp.model_to_paper(p)).distance(p) < 1e-6, "round trip {p:?}");
        }

        // Rotation: +90° CCW maps model +x to paper +y around model_center.
        let rot = Viewport {
            id: "vp2".into(),
            center: Pt::new(10.0, 20.0),
            width: 100.0,
            height: 100.0,
            model_center: Pt::new(0.0, 0.0),
            scale_denominator: 1,
            rotation_deg: 90.0,
            locked: false,
        };
        assert!(rot.model_to_paper(Pt::new(100.0, 0.0)).distance(Pt::new(10.0, 120.0)) < 1e-9);
        assert!(rot.model_to_paper(Pt::new(0.0, 100.0)).distance(Pt::new(-90.0, 20.0)) < 1e-9);
        assert!(rot.paper_to_model(Pt::new(10.0, 120.0)).distance(Pt::new(100.0, 0.0)) < 1e-9);

        // Entity transform: similarity scale/rotation carries radii, heights, angles and bulges.
        let circle = Entity {
            id: "c1".into(),
            layer: "0".into(),
            kind: "circle".into(),
            state: EntityState::Confirmed,
            provenance: "declared".into(),
            shape: Shape::Circle { center: Pt::new(5000.0, 2000.0), radius: 500.0 },
            raw: RawEntity::default(),
        };
        let tc = vp.transform_entity(&circle);
        match tc.shape {
            Shape::Circle { center, radius } => {
                assert!(center.distance(Pt::new(260.0, 168.5)) < 1e-9, "center {center:?}");
                assert!((radius - 5.0).abs() < 1e-9, "radius {radius} (1:100)");
            }
            _ => panic!("circle transform changed kind"),
        }
        let arc = Entity {
            id: "a1".into(),
            layer: "0".into(),
            kind: "arc".into(),
            state: EntityState::Confirmed,
            provenance: "declared".into(),
            shape: Shape::Arc { center: Pt::new(0.0, 0.0), radius: 200.0, start_deg: 10.0, sweep_deg: 90.0 },
            raw: RawEntity::default(),
        };
        match rot.transform_entity(&arc).shape {
            Shape::Arc { radius, start_deg, sweep_deg, .. } => {
                assert!((radius - 200.0).abs() < 1e-9);
                assert!((start_deg - 100.0).abs() < 1e-9, "start {start_deg}");
                assert!((sweep_deg - 90.0).abs() < 1e-9);
            }
            _ => panic!("arc transform changed kind"),
        }
        let text = Entity {
            id: "t1".into(),
            layer: "0".into(),
            kind: "text".into(),
            state: EntityState::Confirmed,
            provenance: "declared".into(),
            shape: Shape::Text { position: Pt::new(0.0, 0.0), height: 350.0, rotation_deg: 0.0, text: "TITLE".into() },
            raw: RawEntity::default(),
        };
        match vp.transform_entity(&text).shape {
            Shape::Text { height, position, text, .. } => {
                assert!((height - 3.5).abs() < 1e-9, "text height scaled by 1/N");
                assert!(position.distance(Pt::new(210.0, 148.5)) < 1e-9);
                assert_eq!(text, "TITLE");
            }
            _ => panic!("text transform changed kind"),
        }
        match rot.transform_entity(&text).shape {
            Shape::Text { rotation_deg, .. } => assert!((rotation_deg - 90.0).abs() < 1e-9),
            _ => panic!("text transform changed kind"),
        }
        let poly = Entity {
            id: "p1".into(),
            layer: "0".into(),
            kind: "polyline".into(),
            state: EntityState::Confirmed,
            provenance: "declared".into(),
            shape: Shape::Polyline { pts: vec![Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)], bulges_mdeg: vec![90_000, 0], closed: false },
            raw: RawEntity::default(),
        };
        match rot.transform_entity(&poly).shape {
            Shape::Polyline { pts, bulges_mdeg, .. } => {
                assert!(pts[0].distance(Pt::new(10.0, 20.0)) < 1e-9);
                assert!(pts[1].distance(Pt::new(10.0, 120.0)) < 1e-9);
                assert_eq!(bulges_mdeg, vec![90_000, 0], "uniform similarity preserves bulge angles");
            }
            _ => panic!("polyline transform changed kind"),
        }
    }

    #[test]
    fn viewport_clip_clips_segments_and_polylines_to_paper_rect() {
        let min = Pt::new(0.0, 0.0);
        let max = Pt::new(100.0, 100.0);
        let inside = clip_segment_to_rect(Pt::new(10.0, 10.0), Pt::new(90.0, 90.0), min, max).unwrap();
        assert!(inside.0.distance(Pt::new(10.0, 10.0)) < 1e-9 && inside.1.distance(Pt::new(90.0, 90.0)) < 1e-9);
        let cross = clip_segment_to_rect(Pt::new(-50.0, 50.0), Pt::new(150.0, 50.0), min, max).unwrap();
        assert!(cross.0.distance(Pt::new(0.0, 50.0)) < 1e-9 && cross.1.distance(Pt::new(100.0, 50.0)) < 1e-9);
        assert!(clip_segment_to_rect(Pt::new(-50.0, -50.0), Pt::new(150.0, -50.0), min, max).is_none());
        assert!(clip_segment_to_rect(Pt::new(150.0, 20.0), Pt::new(200.0, 80.0), min, max).is_none());
        let vertical = clip_segment_to_rect(Pt::new(50.0, 150.0), Pt::new(50.0, 50.0), min, max).unwrap();
        assert!(vertical.0.distance(Pt::new(50.0, 100.0)) < 1e-9 && vertical.1.distance(Pt::new(50.0, 50.0)) < 1e-9);

        let poly = [Pt::new(-20.0, 50.0), Pt::new(50.0, 50.0), Pt::new(120.0, 50.0)];
        let runs = clip_polyline_to_rect(&poly, min, max);
        assert_eq!(runs.len(), 1);
        assert!(runs[0].first().unwrap().distance(Pt::new(0.0, 50.0)) < 1e-9);
        assert!(runs[0].last().unwrap().distance(Pt::new(100.0, 50.0)) < 1e-9);
        assert!(runs[0].iter().any(|p| p.distance(Pt::new(50.0, 50.0)) < 1e-9));

        let exit_reenter = [
            Pt::new(-20.0, 50.0),
            Pt::new(50.0, 50.0),
            Pt::new(50.0, 150.0),
            Pt::new(60.0, 50.0),
            Pt::new(120.0, 50.0),
        ];
        let runs2 = clip_polyline_to_rect(&exit_reenter, min, max);
        assert_eq!(runs2.len(), 2, "exiting and re-entering the viewport yields two visible runs: {runs2:?}");
        assert!(runs2[0].iter().all(|p| p.x >= -1e-9 && p.x <= 100.0 + 1e-9 && p.y >= -1e-9 && p.y <= 100.0 + 1e-9));
        assert!(runs2[1].iter().all(|p| p.x >= -1e-9 && p.x <= 100.0 + 1e-9 && p.y >= -1e-9 && p.y <= 100.0 + 1e-9));
        assert!(clip_polyline_to_rect(&[Pt::new(-10.0, -10.0), Pt::new(-1.0, -2.0)], min, max).is_empty());

        // Viewport rect + transformed entity geometry: a model line clipped to paper rect.
        let vp = Viewport {
            id: "vp1".into(),
            center: Pt::new(50.0, 50.0),
            width: 40.0,
            height: 20.0,
            model_center: Pt::new(0.0, 0.0),
            scale_denominator: 10,
            rotation_deg: 0.0,
            locked: false,
        };
        let (rmin, rmax) = vp.paper_rect();
        assert_eq!((rmin, rmax), (Pt::new(30.0, 40.0), Pt::new(70.0, 60.0)));
        // Model x from -1000..3000 mm at 1:10 maps to paper x 0..? relative center 50:
        // paper = 50 + model/10 -> -1000 => -50, 3000 => 350; visible paper segment is 30..70.
        let clipped = clip_segment_to_rect(vp.model_to_paper(Pt::new(-1000.0, 0.0)), vp.model_to_paper(Pt::new(3000.0, 0.0)), rmin, rmax).unwrap();
        assert!(clipped.0.distance(Pt::new(30.0, 50.0)) < 1e-9, "left clip {:?}", clipped.0);
        assert!(clipped.1.distance(Pt::new(70.0, 50.0)) < 1e-9, "right clip {:?}", clipped.1);
        // A model entity completely outside the viewport paper rect has no visible geometry.
        assert!(clip_segment_to_rect(vp.model_to_paper(Pt::new(0.0, 1000.0)), vp.model_to_paper(Pt::new(1000.0, 1000.0)), rmin, rmax).is_none());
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

    fn dist_to_polyline(p: Pt, poly: &[Pt]) -> f64 {
        let mut best = f64::INFINITY;
        for w in poly.windows(2) {
            best = best.min(dist_point_segment(p, w[0], w[1]));
        }
        best
    }

    #[test]
    fn adaptive_ellipse_flattening_meets_its_sagitta_tolerance() {
        let tol = 0.02;
        let center = Pt::new(100.0, 100.0);
        let flat = flatten_ellipse_tol(center, 80.0, 30.0, 30.0, 0.0, 360.0, tol);
        assert!(flat.len() > 72, "large ellipse must adapt beyond a fixed 72-gon, got {}", flat.len());
        assert!(flat.len() <= MAX_CURVE_SEGMENTS);
        assert!(flat.first().unwrap().distance(*flat.last().unwrap()) < 1e-9, "full ellipse closes");
        // Independent dense check: every analytic point lies within tol of the flattened chords.
        let mut worst: f64 = 0.0;
        for i in 0..=2000 {
            let t = i as f64 / 2000.0 * 360.0;
            let r = t.to_radians();
            let (cr, sr) = (30.0_f64.to_radians().cos(), 30.0_f64.to_radians().sin());
            let lx = 80.0 * r.cos();
            let ly = 30.0 * r.sin();
            let p = Pt::new(center.x + cr * lx - sr * ly, center.y + sr * lx + cr * ly);
            worst = worst.max(dist_to_polyline(p, &flat));
        }
        assert!(worst <= tol * 1.05, "ellipse worst deviation {worst} for tol {tol}");
        // Partial ellipse (270°) keeps its endpoints and respects the same bound.
        let partial = flatten_ellipse_tol(center, 80.0, 30.0, 30.0, 15.0, 270.0, tol);
        assert!(partial.len() > 40);
        let end = sample_ellipse(center, 80.0, 30.0, 30.0, 15.0, 270.0, 2);
        assert!(partial.first().unwrap().distance(end[0]) < 1e-9);
        assert!(partial.last().unwrap().distance(*end.last().unwrap()) < 1e-9);
    }

    #[test]
    fn adaptive_spline_flattening_meets_tolerance_and_handles_many_controls() {
        let tol = 0.03;
        // High-curvature open cubic with a tight loop.
        let cps = vec![Pt::new(0.0, 0.0), Pt::new(60.0, 90.0), Pt::new(-20.0, 90.0), Pt::new(40.0, 10.0), Pt::new(80.0, 70.0), Pt::new(10.0, 75.0)];
        let flat = flatten_spline_tol(&cps, 3, false, tol);
        let reference = sample_spline(&cps, 3, false, 2000);
        let mut worst: f64 = 0.0;
        for p in &reference {
            worst = worst.max(dist_to_polyline(*p, &flat));
        }
        assert!(worst <= tol * 1.05, "open spline worst deviation {worst} for tol {tol}");
        assert!(flat[0].distance(reference[0]) < 1e-9);
        assert!(flat.last().unwrap().distance(*reference.last().unwrap()) < 1e-9);
        // Closed periodic cubic.
        let cps_c = vec![Pt::new(0.0, 0.0), Pt::new(40.0, -30.0), Pt::new(80.0, 0.0), Pt::new(90.0, 40.0), Pt::new(50.0, 60.0), Pt::new(5.0, 35.0)];
        let flat_c = flatten_spline_tol(&cps_c, 3, true, tol);
        assert!(flat_c[0].distance(*flat_c.last().unwrap()) < 1e-9, "closed spline pins closure");
        let reference_c = sample_spline(&cps_c, 3, true, 2000);
        let mut worst_c: f64 = 0.0;
        for p in &reference_c {
            worst_c = worst_c.max(dist_to_polyline(*p, &flat_c));
        }
        assert!(worst_c <= tol * 1.05, "closed spline worst deviation {worst_c} for tol {tol}");
        // Degree 1 is the exact control polygon; a 1024-control cubic is no longer stuck at 72 chords.
        let line_cps = vec![Pt::new(0.0, 0.0), Pt::new(10.0, 5.0), Pt::new(30.0, 5.0)];
        assert_eq!(flatten_spline_tol(&line_cps, 1, false, tol), line_cps);
        let many: Vec<Pt> = (0..1024).map(|i| Pt::new(i as f64 * 0.4, ((i as f64) * 0.11).sin() * 18.0)).collect();
        let flat_many = flatten_spline_tol(&many, 3, false, 0.05);
        assert!(flat_many.len() > 72, "1024-control spline must adapt past 72 segments, got {}", flat_many.len());
        assert!(flat_many.len() <= MAX_CURVE_SEGMENTS + 1);
        assert!(flat_many.first().unwrap().distance(many[0]) < 1e-9);
        let end = sample_spline(&many, 3, false, 8);
        assert!(flat_many.last().unwrap().distance(*end.last().unwrap()) < 1e-9);
        // Dense accuracy on the many-control curve too (not just endpoints/adaptation).
        let dense_many = sample_spline(&many, 3, false, 2000);
        let mut worst_many: f64 = 0.0;
        for p in &dense_many {
            worst_many = worst_many.max(dist_to_polyline(*p, &flat_many));
        }
        assert!(worst_many <= 0.05 * 1.25, "1024-control spline worst deviation {worst_many} for tol 0.05 (segments {})", flat_many.len());
    }

    #[test]
    fn dense_entity_grips_are_capped_for_display() {
        let many: Vec<Pt> = (0..1024).map(|i| Pt::new(i as f64, (i % 7) as f64)).collect();
        let e = Entity {
            id: "s".into(),
            layer: "walls".into(),
            kind: "spline".into(),
            state: EntityState::Confirmed,
            provenance: "declared".into(),
            shape: Shape::Spline { control_points: many, degree: 3, closed: false },
            raw: RawEntity::default(),
        };
        assert_eq!(grips(&e).len(), 1024, "raw grips include every control point");
        let shown = display_grips(&e);
        assert!(shown.len() <= 24, "display cap keeps at most 24 handles, got {}", shown.len());
        let line = Entity {
            id: "l".into(),
            layer: "walls".into(),
            kind: "line".into(),
            state: EntityState::Confirmed,
            provenance: "declared".into(),
            shape: Shape::Line { a: Pt::new(0.0, 0.0), b: Pt::new(10.0, 0.0) },
            raw: RawEntity::default(),
        };
        assert_eq!(display_grips(&line).len(), 3, "small entities keep all grips");
    }
}
