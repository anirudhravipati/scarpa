//! `scarpa.plan/1` document model (the flat JSON form fixed by
//! docs/paper-loop/v0-contract.md) and the small amount of layer/colour
//! resolution the rasteriser needs.

use serde::{Deserialize, Serialize};

pub const PROPOSED_COLOR: [u8; 3] = [0x7C, 0x3A, 0xED];
pub const DEFAULT_COLOR: [u8; 3] = [0x1B, 0x22, 0x2A];
pub const DEFAULT_LINEWEIGHT_MM: f64 = 0.25;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub schema: String,
    #[serde(default)]
    pub name: String,
    pub paper: Paper,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub entities: Vec<Entity>,
    #[serde(default)]
    pub next_id: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Paper {
    pub width_um: i64,
    pub height_um: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "default_lineweight")]
    pub lineweight_mm: f64,
    #[serde(default = "default_linetype")]
    pub linetype: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
}

fn default_color() -> String {
    "#1B222A".to_string()
}
fn default_lineweight() -> f64 {
    DEFAULT_LINEWEIGHT_MM
}
fn default_linetype() -> String {
    "continuous".to_string()
}
fn default_true() -> bool {
    true
}

/// Flat entity struct: every common field plus every kind-specific field is
/// materialised, exactly as the contract fixes it. Unknown fields (such as
/// the proto-only `fill` extension) are tolerated.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Entity {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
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
    pub a_um: [i64; 2],
    #[serde(default)]
    pub b_um: [i64; 2],
    #[serde(default)]
    pub points_um: Vec<[i64; 2]>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub center_um: [i64; 2],
    #[serde(default)]
    pub radius_um: i64,
    #[serde(default)]
    pub start_mdeg: i64,
    #[serde(default)]
    pub sweep_mdeg: i64,
    #[serde(default)]
    pub position_um: [i64; 2],
    #[serde(default)]
    pub height_um: i64,
    #[serde(default)]
    pub rotation_mdeg: i64,
    #[serde(default)]
    pub text: String,
    /// Proto extension, NOT part of `scarpa.plan/1`: optional `#RRGGBB` fill
    /// colour on a closed polyline. Absent in every contract document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
}

impl Layer {
    pub fn rgb(&self) -> [u8; 3] {
        parse_hex_color(&self.color).unwrap_or(DEFAULT_COLOR)
    }
    pub fn is_dashed(&self) -> bool {
        self.linetype.to_ascii_lowercase().contains("dash")
    }
}

/// Parse `#RRGGBB` (also accepts `RRGGBB`). Returns `None` for anything else.
pub fn parse_hex_color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Parse and validate a `scarpa.plan/1` document.
pub fn parse_plan(text: &str) -> Result<Plan, String> {
    let plan: Plan = serde_json::from_str(text).map_err(|e| format!("invalid plan JSON: {e}"))?;
    if plan.schema != "scarpa.plan/1" {
        return Err(format!(
            "unsupported schema {:?} (expected \"scarpa.plan/1\")",
            plan.schema
        ));
    }
    if plan.paper.width_um <= 0 || plan.paper.height_um <= 0 {
        return Err("paper width_um/height_um must be positive".to_string());
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_contract_example() {
        let json = r##"{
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
              "a_um": [0, 0], "b_um": [100000, 0] },
            { "id": "e2", "kind": "polyline", "layer": "0", "state": "confirmed", "provenance": "declared",
              "sensed_id": "", "residual_um": 0.0, "confidence": 1.0,
              "points_um": [[0, 0], [1, 0]], "closed": false },
            { "id": "e3", "kind": "arc", "layer": "0", "state": "confirmed", "provenance": "declared",
              "sensed_id": "", "residual_um": 0.0, "confidence": 1.0,
              "center_um": [0, 0], "radius_um": 1000, "start_mdeg": 0, "sweep_mdeg": 90000 },
            { "id": "e4", "kind": "circle", "layer": "0", "state": "confirmed", "provenance": "declared",
              "sensed_id": "", "residual_um": 0.0, "confidence": 1.0,
              "center_um": [0, 0], "radius_um": 1000 },
            { "id": "e5", "kind": "text", "layer": "0", "state": "confirmed", "provenance": "declared",
              "sensed_id": "", "residual_um": 0.0, "confidence": 1.0,
              "position_um": [0, 0], "height_um": 3500, "rotation_mdeg": 0, "text": "KITCHEN" }
          ],
          "next_id": 6
        }"##;
        let plan = parse_plan(json).unwrap();
        assert_eq!(plan.layers.len(), 1);
        assert_eq!(plan.entities.len(), 5);
        assert_eq!(plan.entities[0].state, "proposed");
        assert_eq!(plan.entities[2].sweep_mdeg, 90000);
        assert!(plan.entities[3].fill.is_none());
        assert_eq!(parse_hex_color("#7C3AED"), Some(PROPOSED_COLOR));
        assert_eq!(parse_hex_color("not-a-colour"), None);
        assert!(parse_plan(r#"{"schema":"other","paper":{"width_um":1,"height_um":1}}"#).is_err());
    }
}
