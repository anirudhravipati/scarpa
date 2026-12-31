//! `scarpa.sensed/1` JSON schema (see `docs/paper-loop/v0-contract.md`).
//!
//! Every entity carries the common keys `sensed_id`, `kind`, `layer`, `residual_um`,
//! `confidence` and the kind-specific keys for its kind. Kind-specific keys of other kinds
//! are omitted (`None` + `skip_serializing_if`). Field order is fixed so the JSON is
//! deterministic.

use serde::{Deserialize, Serialize};

/// Schema identifier written into every drawing.
pub const SCHEMA_ID: &str = "scarpa.sensed/1";

/// Where a sensed drawing came from.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Dxf,
    Image,
    Synthetic,
}

/// Whether the paper scale is established (`known`) or not (`unclaimed`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Calibration {
    Known,
    Unclaimed,
}

/// Source provenance of a sensed drawing.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub kind: SourceKind,
    pub name: String,
    pub sha256: String,
}

/// Paper frame of a sensed drawing (integer micrometres) and its calibration basis.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Paper {
    pub width_um: i64,
    pub height_um: i64,
    pub calibration: Calibration,
    pub note: String,
}

impl Paper {
    pub fn new(width_um: i64, height_um: i64, calibration: Calibration, note: impl Into<String>) -> Self {
        Self { width_um, height_um, calibration, note: note.into() }
    }
}

/// Geometry class of a sensed entity. The sensor never emits semantic labels.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Line,
    Polyline,
    Arc,
    Circle,
    Text,
}

/// One sensed primitive. Common keys are always serialised; kind-specific keys only for
/// the entity's own kind.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entity {
    pub sensed_id: String,
    pub kind: EntityKind,
    pub layer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a_um: Option<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b_um: Option<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points_um: Option<Vec<[i64; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center_um: Option<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_um: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_mdeg: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweep_mdeg: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_um: Option<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_um: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_mdeg: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Micrometres. 0 for vector input (`dxf`, `synthetic`). For the raster sensor it is
    /// the RMS distance of the original ink pixels to the fitted segment chain, so it
    /// includes the ink stroke half-width (a clean sheet measures a few hundred µm).
    pub residual_um: f64,
    /// Bounded scale in `[0, 1]`, not a probability. For the raster sensor it is the
    /// heuristic `clamp(1 - residual_um / 2000 µm)`; 1 for vector input.
    pub confidence: f64,
}

fn blank_entity(kind: EntityKind, layer: &str) -> Entity {
    Entity {
        sensed_id: String::new(),
        kind,
        layer: layer.to_string(),
        a_um: None,
        b_um: None,
        points_um: None,
        closed: None,
        center_um: None,
        radius_um: None,
        start_mdeg: None,
        sweep_mdeg: None,
        position_um: None,
        height_um: None,
        rotation_mdeg: None,
        text: None,
        residual_um: 0.0,
        confidence: 1.0,
    }
}

impl Entity {
    pub fn line(layer: &str, a_um: [i64; 2], b_um: [i64; 2]) -> Self {
        let mut e = blank_entity(EntityKind::Line, layer);
        e.a_um = Some(a_um);
        e.b_um = Some(b_um);
        e
    }

    pub fn polyline(layer: &str, points_um: Vec<[i64; 2]>, closed: bool) -> Self {
        let mut e = blank_entity(EntityKind::Polyline, layer);
        e.points_um = Some(points_um);
        e.closed = Some(closed);
        e
    }

    pub fn arc(layer: &str, center_um: [i64; 2], radius_um: i64, start_mdeg: i64, sweep_mdeg: i64) -> Self {
        let mut e = blank_entity(EntityKind::Arc, layer);
        e.center_um = Some(center_um);
        e.radius_um = Some(radius_um);
        e.start_mdeg = Some(start_mdeg);
        e.sweep_mdeg = Some(sweep_mdeg);
        e
    }

    pub fn circle(layer: &str, center_um: [i64; 2], radius_um: i64) -> Self {
        let mut e = blank_entity(EntityKind::Circle, layer);
        e.center_um = Some(center_um);
        e.radius_um = Some(radius_um);
        e
    }

    pub fn text(
        layer: &str,
        position_um: [i64; 2],
        height_um: i64,
        rotation_mdeg: i64,
        text: impl Into<String>,
    ) -> Self {
        let mut e = blank_entity(EntityKind::Text, layer);
        e.position_um = Some(position_um);
        e.height_um = Some(height_um);
        e.rotation_mdeg = Some(rotation_mdeg);
        e.text = Some(text.into());
        e
    }

    /// Set the measured residual (µm) and confidence (`[0,1]`); returns `self` for chaining.
    pub fn with_measurement(mut self, residual_um: f64, confidence: f64) -> Self {
        self.residual_um = residual_um;
        self.confidence = confidence.clamp(0.0, 1.0);
        self
    }
}

/// A complete `scarpa.sensed/1` drawing.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SensedDrawing {
    pub schema: String,
    pub source: Source,
    pub paper: Paper,
    pub entities: Vec<Entity>,
}

impl SensedDrawing {
    /// Build a drawing and assign deterministic ids `s1..sn` in entity order.
    pub fn new(source: Source, paper: Paper, mut entities: Vec<Entity>) -> Self {
        for (i, e) in entities.iter_mut().enumerate() {
            e.sensed_id = format!("s{}", i + 1);
        }
        Self { schema: SCHEMA_ID.to_string(), source, paper, entities }
    }

    /// Deterministic pretty JSON with a trailing newline.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        let mut s = serde_json::to_string_pretty(self)?;
        s.push('\n');
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn keys(v: &Value) -> Vec<String> {
        v.as_object().unwrap().keys().cloned().collect()
    }

    #[test]
    fn serialises_contract_example_shape() {
        let paper = Paper::new(420_000, 297_000, Calibration::Known, "test");
        let entities = vec![
            Entity::line("0", [0, 0], [100_000, 0]),
            Entity::polyline("walls", vec![[0, 0], [100_000, 0], [100_000, 50_000]], false),
            Entity::arc("0", [50_000, 50_000], 20_000, 0, 90_000),
            Entity::circle("0", [50_000, 50_000], 20_000),
            Entity::text("notes", [10_000, 10_000], 3_500, 0, "KITCHEN"),
        ];
        let d = SensedDrawing::new(
            Source { kind: SourceKind::Dxf, name: "plan.dxf".into(), sha256: "00".into() },
            paper,
            entities,
        );
        let v = serde_json::to_value(&d).unwrap();

        assert_eq!(v["schema"], json!("scarpa.sensed/1"));
        assert_eq!(v["source"]["kind"], json!("dxf"));
        assert_eq!(v["paper"]["width_um"], json!(420_000));
        assert_eq!(v["paper"]["height_um"], json!(297_000));
        assert_eq!(v["paper"]["calibration"], json!("known"));

        let line = &v["entities"][0];
        assert_eq!(line["sensed_id"], json!("s1"));
        assert_eq!(line["kind"], json!("line"));
        assert_eq!(line["layer"], json!("0"));
        assert_eq!(line["a_um"], json!([0, 0]));
        assert_eq!(line["b_um"], json!([100_000, 0]));
        assert_eq!(line["residual_um"], json!(0.0));
        assert_eq!(line["confidence"], json!(1.0));
        assert_eq!(keys(line), ["a_um", "b_um", "confidence", "kind", "layer", "residual_um", "sensed_id"]);

        let pl = &v["entities"][1];
        assert_eq!(pl["kind"], json!("polyline"));
        assert_eq!(pl["layer"], json!("walls"));
        assert_eq!(pl["closed"], json!(false));
        assert_eq!(pl["points_um"], json!([[0, 0], [100_000, 0], [100_000, 50_000]]));
        assert!(pl.get("a_um").is_none());

        let arc = &v["entities"][2];
        assert_eq!(arc["kind"], json!("arc"));
        assert_eq!(arc["center_um"], json!([50_000, 50_000]));
        assert_eq!(arc["radius_um"], json!(20_000));
        assert_eq!(arc["start_mdeg"], json!(0));
        assert_eq!(arc["sweep_mdeg"], json!(90_000));
        assert!(arc.get("closed").is_none());

        let circle = &v["entities"][3];
        assert_eq!(circle["kind"], json!("circle"));
        assert_eq!(circle["center_um"], json!([50_000, 50_000]));
        assert_eq!(circle["radius_um"], json!(20_000));
        assert!(circle.get("start_mdeg").is_none());

        let text = &v["entities"][4];
        assert_eq!(text["kind"], json!("text"));
        assert_eq!(text["position_um"], json!([10_000, 10_000]));
        assert_eq!(text["height_um"], json!(3_500));
        assert_eq!(text["rotation_mdeg"], json!(0));
        assert_eq!(text["text"], json!("KITCHEN"));
        assert!(text.get("center_um").is_none());
    }

    #[test]
    fn ids_are_assigned_in_order_and_json_round_trips() {
        let d = SensedDrawing::new(
            Source { kind: SourceKind::Synthetic, name: "s.png".into(), sha256: "ab".into() },
            Paper::new(297_000, 210_000, Calibration::Known, "note"),
            vec![
                Entity::line("0", [0, 0], [1, 0]),
                Entity::circle("0", [5, 5], 2).with_measurement(12.5, 0.99375),
            ],
        );
        assert_eq!(d.entities[0].sensed_id, "s1");
        assert_eq!(d.entities[1].sensed_id, "s2");
        let json = d.to_json().unwrap();
        assert!(json.ends_with("}\n"));
        let back: SensedDrawing = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
    }

    #[test]
    fn kind_and_calibration_wire_names() {
        for (k, s) in [
            (SourceKind::Dxf, "dxf"),
            (SourceKind::Image, "image"),
            (SourceKind::Synthetic, "synthetic"),
        ] {
            assert_eq!(serde_json::to_value(k).unwrap(), json!(s));
        }
        assert_eq!(serde_json::to_value(Calibration::Unclaimed).unwrap(), json!("unclaimed"));
        assert_eq!(serde_json::to_value(EntityKind::Polyline).unwrap(), json!("polyline"));
    }
}
