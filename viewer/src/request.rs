//! The capture request JSON that `scarpa view --capture-*` hands to the
//! backend (built by `src/viewer_host.blood`), plus the SCN1 scene buffer.
//! Everything the manifest needs travels here; nothing is re-evaluated.

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Paths {
    pub png: String,
    pub manifest: String,
    pub layout: String,
    pub picks: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct BoundsM {
    pub has_geometry: bool,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct SceneMeta {
    pub design_hash: String,
    pub design_prefix: String,
    pub register: String,
    pub register_clause: String,
    pub building_id: String,
    pub building_name: String,
    pub bounds_m: BoundsM,
    pub cut_active: bool,
    pub visible_items: u64,
    pub triangles: u64,
    pub draw_empty: bool,
    pub origin_um: [i64; 3],
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct ClipSpec {
    pub axis: String,
    pub position_m: f64,
    pub keep: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct HoverSpec {
    pub x_px: f64,
    pub y_px: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct State {
    pub id: String,
    pub view: String,
    pub projection: String,
    pub camera: serde_json::Value,
    pub clip: Option<ClipSpec>,
    pub hover: Option<HoverSpec>,
    #[serde(default)]
    pub selected: Vec<String>,
    pub legend: String,
    pub phase: String,
    #[serde(default)]
    pub loading_progress: f64,
    #[serde(default)]
    pub error_message: String,
    pub motion: Option<serde_json::Value>,
    pub ui_scale: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct EffectiveCamera {
    pub target_m: [f64; 3],
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub distance_m: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ortho_height_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fov_deg: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Hit {
    pub item_id: String,
    pub entity_id: String,
    pub face_group: String,
    pub material_id: String,
    pub world_m: [f64; 3],
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct PickSampleIn {
    pub x_px: f64,
    pub y_px: f64,
    pub edge: bool,
    pub cpu: Option<Hit>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct PicksInput {
    pub viewport: [f64; 2],
    pub samples: Vec<PickSampleIn>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Request {
    pub schema: String,
    pub building_path: String,
    pub paths: Paths,
    pub size: [u32; 2],
    pub dpr: u32,
    pub frames: u32,
    pub adapter: String,
    pub binary_sha256: String,
    pub blood_version: String,
    pub scene: SceneMeta,
    pub state: State,
    pub effective_camera: EffectiveCamera,
    pub hover: Option<Hit>,
    pub layout: serde_json::Value,
    pub picks: PicksInput,
    /// Present only on window-host requests (`scarpa view` / `--script`):
    /// the host mode, the window title and whether this frame asks for a
    /// fresh async hover pick. Capture requests omit it.
    #[serde(default)]
    pub window: Option<WindowSpec>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct WindowSpec {
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub title: String,
    #[serde(default = "window_pick_default")]
    pub pick: bool,
}

fn window_pick_default() -> bool {
    true
}

impl Request {
    pub fn parse(bytes: &[u8]) -> Result<Request, String> {
        let text = std::str::from_utf8(bytes).map_err(|_| "request is not valid UTF-8".to_string())?;
        let req: Request = serde_json::from_str(text).map_err(|e| format!("request JSON: {e}"))?;
        if req.schema != "scarpa.view.request/1" {
            return Err(format!("request schema {} unsupported", req.schema));
        }
        if req.size[0] < 320 || req.size[0] > 4096 || req.size[1] < 200 || req.size[1] > 2560 {
            return Err("request size out of range".to_string());
        }
        if !(req.dpr == 1 || req.dpr == 2) {
            return Err("request dpr must be 1 or 2".to_string());
        }
        if req.frames == 0 || req.frames > 1_000_000 {
            return Err("request frames must be a positive integer".to_string());
        }
        if !(req.adapter == "auto" || req.adapter == "cpu" || req.adapter == "gpu") {
            return Err("request adapter must be auto, cpu or gpu".to_string());
        }
        if !(req.state.ui_scale >= 0.75 && req.state.ui_scale <= 2.0) {
            return Err("request ui_scale out of range".to_string());
        }
        if req.effective_camera.distance_m <= 0.0 {
            return Err("request camera distance_m must be positive".to_string());
        }
        match req.state.projection.as_str() {
            "ortho" => {
                if req.effective_camera.ortho_height_m.unwrap_or(0.0) <= 0.0 {
                    return Err("request ortho camera needs ortho_height_m > 0".to_string());
                }
            }
            "perspective" => {
                let fov = req.effective_camera.fov_deg.unwrap_or(0.0);
                if !(10.0..=90.0).contains(&fov) {
                    return Err("request perspective camera needs fov_deg in 10..90".to_string());
                }
            }
            other => return Err(format!("request projection {other} unsupported")),
        }
        Ok(req)
    }
}

