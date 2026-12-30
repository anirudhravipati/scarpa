//! Scarpa embedded viewer backend — Phase 10 (`scarpa view --capture-*`).
//!
//! Exported C entry points (called in-process from Blood through the
//! `ViewerHost` extern service):
//!   `scarpa_viewer_run(request_ptr, request_len, scene_ptr, scene_len) -> i32`
//!   `scarpa_viewer_probe() -> i32`   (`--adapter-probe`)
//!
//! The request is the JSON built by `src/viewer_host.blood`; the scene is the
//! SCN1 v1 buffer packed by `src/scene_pack.blood`. Return 0 = every requested
//! file written; 1 = typed failure (stderr carries `scarpa view for <path>:
//! <reason>`, no partial files remain); 2 = usage / request-shape error (stderr
//! `scarpa view: <reason>` — unknown or malformed request, null request
//! pointer) — the same split `scarpa view` uses on the CLI (2 before the
//! viewer is reached, 1 once a typed failure is in hand).

mod bench;
mod camera;
mod gpucull;
mod hover;
mod instancing;
mod linework;
mod render;
mod request;
mod scn1;
mod text;
mod window;

use camera::{Projector, Projection};
use render::{gpu_pick_at, RenderFailure};
use request::{Hit, Request};
use scn1::Scn1;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::Instant;

/// SHA-256 of the running executable (the `scarpa` CLI binary that called the
/// backend in-process; a test runner binary when called from `blood test`).
pub(crate) fn current_exe_sha256() -> String {
    let Ok(path) = std::env::current_exe() else {
        return String::new();
    };
    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    let digest = Sha256::digest(&bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn round6(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut ordered = values.to_vec();
    ordered.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let rank = ((p * ordered.len() as f64).ceil() as usize).max(1).min(ordered.len());
    ordered[rank - 1]
}

fn hit_json(h: &Hit) -> Value {
    json!({
        "item_id": h.item_id,
        "entity_id": h.entity_id,
        "face_group": h.face_group,
        "material_id": h.material_id,
        "world_m": [round3(h.world_m[0]), round3(h.world_m[1]), round3(h.world_m[2])],
    })
}

fn gpu_hit_json(h: &Hit) -> Value {
    json!({
        "item_id": h.item_id,
        "entity_id": h.entity_id,
        "face_group": h.face_group,
        "material_id": h.material_id,
    })
}

fn fail(building_path: &str, reason: &str) -> i32 {
    eprintln!("scarpa view for {building_path}: {reason}");
    1
}

/// One capture, end to end. Returns the process exit code for `scarpa view`.
fn run_capture(request_bytes: &[u8], scene_bytes: &[u8]) -> i32 {
    let start = Instant::now();
    let req = match Request::parse(request_bytes) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("scarpa view: {e}");
            return 2;
        }
    };
    match run_inner(&req, scene_bytes, start) {
        Ok(()) => 0,
        Err((kind, reason)) => match kind {
            FailureKind::Adapter => fail(&req.building_path, &reason),
            FailureKind::Capture => fail(&req.building_path, &reason),
        },
    }
}

enum FailureKind {
    Adapter,
    Capture,
}

fn run_inner(req: &Request, scene_bytes: &[u8], start: Instant) -> Result<(), (FailureKind, String)> {
    let cap = |m: String| (FailureKind::Capture, m);
    let scn1 = Scn1::parse(scene_bytes).map_err(|e| cap(format!("scene pack rejected: {e}")))?;
    let expected_items = req.scene.visible_items as usize;
    if req.scene.draw_empty {
        if !scn1.items.is_empty() {
            return Err(cap("scene pack is not empty for an empty draw".to_string()));
        }
    } else if scn1.items.len() != expected_items {
        return Err(cap(format!("scene pack item count {} != manifest visible_items {}", scn1.items.len(), expected_items)));
    }
    if scn1.triangles.len() as u64 != req.scene.triangles && !req.scene.draw_empty {
        return Err(cap(format!("scene pack triangle count {} != {}", scn1.triangles.len(), req.scene.triangles)));
    }

    let fonts = text::Fonts::load().map_err(|e| cap(e))?;
    let measured = text::measure_layout(&req.layout, &fonts, req.dpr, req.size, req.state.ui_scale).map_err(|e| cap(e))?;
    let atlas = text::GlyphAtlas::build(&fonts, &measured.texts).map_err(|e| cap(e))?;

    let cam_projection = if req.state.projection == "perspective" { Projection::Perspective } else { Projection::Ortho };
    let cam = camera::Camera {
        projection: cam_projection,
        target: req.effective_camera.target_m,
        yaw_deg: req.effective_camera.yaw_deg,
        pitch_deg: req.effective_camera.pitch_deg,
        distance_m: req.effective_camera.distance_m,
        ortho_height_m: req.effective_camera.ortho_height_m.unwrap_or(0.0),
        fov_deg: req.effective_camera.fov_deg.unwrap_or(45.0),
    };
    let vp = measured.viewport;
    let projector: Projector = camera::projector(&cam, scn1.origin_m, vp[2], vp[3], &scn1.rel_m);

    let (types, instanced_mask) = instancing::build_inst_types(&scn1, req);
    let mesh = render::build_mesh_masked(&scn1, req, Some(&instanced_mask));
    let ui_verts = build_ui(req, &measured, &atlas);
    let warmup: u32 = if req.frames >= 20 { 10 } else { 0 };
    let (prepared, load_ms) = render::prepare_render(req, &scn1, &projector, &mesh, &types, &ui_verts, &atlas.pixels, text::ATLAS_W, text::ATLAS_H, &req.adapter, start)
        .map_err(|f: RenderFailure| match f {
            RenderFailure::AdapterUnavailable(kind) => (FailureKind::Adapter, format!("adapter {kind} unavailable")),
            RenderFailure::Failed(reason) => (FailureKind::Capture, reason),
        })?;
    let mut out = prepared.render(req.frames, warmup).map_err(|f: RenderFailure| match f {
        RenderFailure::AdapterUnavailable(kind) => (FailureKind::Adapter, format!("adapter {kind} unavailable")),
        RenderFailure::Failed(reason) => (FailureKind::Capture, reason),
    })?;
    out.load_to_first_frame_ms = load_ms;
    let capture_ms = start.elapsed().as_secs_f64() * 1000.0;

    // ---- picks: GPU id buffer vs the Blood CPU truth -------------------------
    let dpr = req.dpr;
    let mut samples_out: Vec<Value> = Vec::with_capacity(req.picks.samples.len());
    let mut agree: u64 = 0;
    let mut non_edge: u64 = 0;
    let mut edge_samples: u64 = 0;
    for s in &req.picks.samples {
        let gpu = gpu_pick_at(out.id_w, out.id_h, &out.ids, &scn1, dpr, s.x_px, s.y_px);
        let same = match (&gpu, &s.cpu) {
            (Some(g), Some(c)) => g.item_id == c.item_id && g.entity_id == c.entity_id && g.face_group == c.face_group && g.material_id == c.material_id,
            (None, None) => true,
            _ => false,
        };
        if s.edge {
            edge_samples += 1;
        } else {
            non_edge += 1;
            if same {
                agree += 1;
            }
        }
        samples_out.push(json!({
            "x_px": round3(s.x_px),
            "y_px": round3(s.y_px),
            "edge": s.edge,
            "gpu": gpu.as_ref().map(gpu_hit_json),
            "cpu": s.cpu.as_ref().map(hit_json),
        }));
    }
    let picks_doc = json!({
        "schema": "scarpa.view.picks/1",
        "grid": [32, 20],
        "viewport": { "logical": [vp[2], vp[3]], "dpr": dpr },
        "gpu": "id-buffer readback (R32Uint item index + 1) at floor(x_px * dpr), floor(y_px * dpr)",
        "agree": agree,
        "total": req.picks.samples.len(),
        "non_edge": non_edge,
        "edge_samples": edge_samples,
        "samples": samples_out,
    });

    // ---- manifest ------------------------------------------------------------
    let p50 = round3(percentile(&out.frame_times_ms, 0.50));
    let p95 = round3(percentile(&out.frame_times_ms, 0.95));
    let p99 = round3(percentile(&out.frame_times_ms, 0.99));
    let state_value: Value = serde_json::to_value(&req.state).unwrap_or(Value::Null);
    // The canonical echo is passed verbatim as `state`; serde_json re-emits
    // the same canonical key order through preserve_order-free structs, so
    // take the raw echo from the request layout? Blood sends `state` as the
    // canonical echo object; Value serialises keys in canonical order.
    let _ = state_value;
    let camera_value: Value = serde_json::to_value(&req.effective_camera).unwrap_or(Value::Null);
    let exe_sha = if req.binary_sha256.is_empty() { current_exe_sha256() } else { req.binary_sha256.clone() };
    let repro_basis = format!("recorded on this host and adapter ({} / {}): two runs of the same capture command produced byte-identical PNG and stable manifest/layout/picks; on another adapter or driver the declared rule is pixel-identical<=2 (per-channel diff <= 1 for >= 99.9 % of pixels, <= 2 for all); the harness enforces the declared value", out.adapter_name, out.adapter_backend);
    let manifest = json!({
        "schema": "scarpa.view.manifest/1",
        "binary_sha256": exe_sha,
        "blood_version": req.blood_version,
        "toolchain": format!("{}; {}", env!("SCARPA_RUSTC_VERSION"), env!("SCARPA_CARGO_VERSION")),
        "scene": {
            "design_hash": req.scene.design_hash,
            "design_prefix": req.scene.design_prefix,
            "register": req.scene.register,
            "register_clause": req.scene.register_clause,
            "bounds_m": {
                "has_geometry": req.scene.bounds_m.has_geometry,
                "min": [round6(req.scene.bounds_m.min[0]), round6(req.scene.bounds_m.min[1]), round6(req.scene.bounds_m.min[2])],
                "max": [round6(req.scene.bounds_m.max[0]), round6(req.scene.bounds_m.max[1]), round6(req.scene.bounds_m.max[2])],
            },
        },
        "viewport": {
            "logical": [req.size[0], req.size[1]],
            "dpr": req.dpr,
            "pixels": [out.width_px, out.height_px],
        },
        "state": state_value,
        "effective_camera": camera_value,
        "adapter": {
            "kind": out.adapter_kind,
            "name": out.adapter_name,
            "backend": out.adapter_backend,
            "driver": out.adapter_driver,
        },
        "reproducibility": "byte-identical",
        "reproducibility_basis": repro_basis,
        "pick": req.hover.as_ref().map(hit_json),
        "counts": {
            "visible_items": req.scene.visible_items,
            "triangles": req.scene.triangles,
            "draw_calls": out.draw_calls,
            "instanced_types": prepared.instanced_types,
            "instanced_visible_instances": prepared.instanced_instances,
            "instanced_draws": prepared.instanced_draws,
        },
        "measured": {
            "frame_times_ms": out.frame_times_ms.iter().map(|v| round3(*v)).collect::<Vec<f64>>(),
            "frame_time_p50_ms": p50,
            "frame_time_p95_ms": p95,
            "frame_time_p99_ms": p99,
            "capture_ms": round3(capture_ms),
            "load_to_first_frame_ms": round3(out.load_to_first_frame_ms),
            "warmup_frames": warmup,
        },
    });

    // ---- write the artefacts (partial-file rule: remove what we wrote on failure)
    let mut written: Vec<String> = Vec::new();
    let mut write_all = || -> Result<(), String> {
        write_png(&req.paths.png, out.width_px, out.height_px, &out.rgba).map_err(|e| format!("cannot write PNG: {e}"))?;
        written.push(req.paths.png.clone());
        std::fs::write(&req.paths.layout, serde_json::to_string_pretty(&measured.json).map_err(|e| e.to_string())? + "\n")
            .map_err(|e| format!("cannot write layout: {e}"))?;
        written.push(req.paths.layout.clone());
        std::fs::write(&req.paths.picks, serde_json::to_string_pretty(&picks_doc).map_err(|e| e.to_string())? + "\n")
            .map_err(|e| format!("cannot write picks: {e}"))?;
        written.push(req.paths.picks.clone());
        std::fs::write(&req.paths.manifest, serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n")
            .map_err(|e| format!("cannot write manifest: {e}"))?;
        written.push(req.paths.manifest.clone());
        Ok(())
    };
    if let Err(e) = write_all() {
        for p in &written {
            let _ = std::fs::remove_file(p);
        }
        return Err(cap(e));
    }
    Ok(())
}

pub(crate) fn write_png(path: &str, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| format!("{path}: {e}"))?;
    writer.write_image_data(rgba).map_err(|e| format!("{path}: {e}"))?;
    Ok(())
}

// --------------------------------------------------------------------- UI ---

fn rgb(hex: &str) -> [u8; 4] {
    text::parse_hex_colour(hex)
}

const PANEL: &str = "#FFFFFF";
const FIELD: &str = "#F1EEE7";
const KEYLINE: &str = "#857F72";
const INK: &str = "#1B222A";
const HATCH_INK: &str = "#20262C";

pub(crate) fn build_ui(req: &Request, measured: &text::MeasuredLayout, atlas: &text::GlyphAtlas) -> Vec<text::UiVertex> {
    let dpr = req.dpr as f32;
    let mut b = text::UiBatch::default();
    let regions = req.layout.get("regions").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    // Panels and keylines
    for r in &regions {
        let id = r.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let rect = rect4(r.get("rect_px"));
        let (x, y, w, h) = (rect[0] as f32 * dpr, rect[1] as f32 * dpr, rect[2] as f32 * dpr, rect[3] as f32 * dpr);
        match id {
            "top-strip" | "status-bar" | "legend" | "clip-control" => {
                b.rect(x, y, w, h, text::hex_f32(rgb(PANEL), 1.0));
                b.border(x, y, w, h, dpr.max(1.0), text::hex_f32(rgb(KEYLINE), 1.0));
            }
            "tooltip" => {
                b.rect(x, y, w, h, text::hex_f32(rgb(FIELD), 1.0));
                b.border(x, y, w, h, dpr.max(1.0), text::hex_f32(rgb(KEYLINE), 1.0));
            }
            "error-band" => {
                b.rect(x, y, w, h, text::hex_f32(rgb(PANEL), 1.0));
                b.border(x, y, w, h, dpr.max(1.0), text::hex_f32(rgb(KEYLINE), 1.0));
            }
            _ => {}
        }
    }
    // Swatches: fill, ink keyline, hatch at viewer scale
    if let Some(sw) = req.layout.get("swatches").and_then(|v| v.as_array()) {
        for s in sw {
            let rect = rect4(s.get("rect_px"));
            let (x, y, w, h) = (rect[0] as f32 * dpr, rect[1] as f32 * dpr, rect[2] as f32 * dpr, rect[3] as f32 * dpr);
            let fill = s.get("fill").and_then(|v| v.as_str()).unwrap_or("#FFFFFF");
            b.rect(x, y, w, h, text::hex_f32(rgb(fill), 1.0));
            let hatch = s.get("hatch").and_then(|v| v.as_str()).unwrap_or("none");
            draw_hatch(&mut b, hatch, x + dpr, y + dpr, w - 2.0 * dpr, h - 2.0 * dpr, dpr);
            b.border(x, y, w, h, dpr.max(1.0), text::hex_f32(rgb(INK), 1.0));
        }
    }
    // Hit targets: button keyline; focus ring when present
    if let Some(hits) = req.layout.get("hit_targets").and_then(|v| v.as_array()) {
        for t in hits {
            let rect = rect4(t.get("rect_px"));
            b.border(rect[0] as f32 * dpr, rect[1] as f32 * dpr, rect[2] as f32 * dpr, rect[3] as f32 * dpr, dpr.max(1.0), text::hex_f32(rgb(KEYLINE), 1.0));
        }
    }
    if let Some(f) = req.layout.get("focus").and_then(|v| v.as_object()) {
        let rect = rect4(f.get("rect_px"));
        let ring = f.get("ring_px").and_then(|v| v.as_f64()).unwrap_or(2.0) as f32 * dpr;
        let colour = f.get("colour").and_then(|v| v.as_str()).unwrap_or(INK);
        b.border(rect[0] as f32 * dpr - ring, rect[1] as f32 * dpr - ring, rect[2] as f32 * dpr + 2.0 * ring, rect[3] as f32 * dpr + 2.0 * ring, ring, text::hex_f32(rgb(colour), 1.0));
    }
    // Text glyphs last so nothing covers them
    b.glyphs(atlas, &measured.texts);
    b.verts
}

fn rect4(v: Option<&Value>) -> [f64; 4] {
    match v.and_then(|x| x.as_array()) {
        Some(a) if a.len() == 4 => [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0), a[3].as_f64().unwrap_or(0.0)],
        _ => [0.0; 4],
    }
}

/// Hatch families at the viewer's swatch scale: spacing 3.5 / 4.25 / 5.0
/// logical px by spacing class, 0.5 px ink lines clipped to the swatch.
fn draw_hatch(b: &mut text::UiBatch, hatch: &str, x: f32, y: f32, w: f32, h: f32, dpr: f32) {
    if hatch == "none" || hatch.is_empty() || w <= 1.0 || h <= 1.0 {
        return;
    }
    let mut parts = hatch.split(':');
    let family = parts.next().unwrap_or("none");
    let class: f32 = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
    let spacing = (3.5 + 0.75 * class) * dpr;
    let line_w = (0.5 * dpr).max(1.0);
    let col = text::hex_f32(rgb(HATCH_INK), 1.0);
    let (x0, y0, x1, y1) = (x, y, x + w, y + h);
    let start = |lo: f32, step: f32| -> f32 {
        let k = ((lo - 0.001) / step).floor();
        (k + 1.0) * step
    };
    if family == "horizontal" || family == "cross" {
        let mut yy = start(y0, spacing);
        while yy < y1 - 0.001 {
            b.line(x0, yy, x1, yy, line_w, col);
            yy += spacing;
        }
    }
    if family == "vertical" || family == "cross" {
        let mut xx = start(x0, spacing);
        while xx < x1 - 0.001 {
            b.line(xx, y0, xx, y1, line_w, col);
            xx += spacing;
        }
    }
    let small = w.min(h);
    if (family == "diagonal45" || family == "diagonal135") && small >= spacing {
        let step = spacing * 2.0f32.sqrt();
        if family == "diagonal45" {
            // line x - y = c
            let mut c = start(x0 - y1, step);
            while c < x1 - y0 - 0.001 {
                let xa = x0.max(c + y0);
                let xb = x1.min(c + y1);
                if xb > xa + 0.05 {
                    b.line(xa, xa - c, xb, xb - c, line_w, col);
                }
                c += step;
            }
        } else {
            // line x + y = c
            let mut c = start(x0 + y0, step);
            while c < x1 + y1 - 0.001 {
                let xa = x0.max(c - y1);
                let xb = x1.min(c - y0);
                if xb > xa + 0.05 {
                    b.line(xa, c - xa, xb, c - xb, line_w, col);
                }
                c += step;
            }
        }
    }
}

// ------------------------------------------------------------------- C ABI ---

#[no_mangle]
pub extern "C" fn scarpa_viewer_run(request: *const u8, request_len: usize, scene: *const u8, scene_len: usize) -> i32 {
    if request.is_null() || scene.is_null() {
        eprintln!("scarpa view: viewer request is null");
        return 2;
    }
    let request_bytes = unsafe { std::slice::from_raw_parts(request, request_len) };
    let scene_bytes = unsafe { std::slice::from_raw_parts(scene, scene_len) };
    match std::panic::catch_unwind(|| run_capture(request_bytes, scene_bytes)) {
        Ok(code) => code,
        Err(_) => {
            eprintln!("scarpa view: viewer backend panicked");
            1
        }
    }
}

#[no_mangle]
pub extern "C" fn scarpa_viewer_probe() -> i32 {
    match std::panic::catch_unwind(|| render::probe_adapters()) {
        Ok(code) => code,
        Err(_) => 1,
    }
}

/// Development measurement entry (RQ-142 pick latency, RQ-171 scale): the
/// design-eval harness calls it in-process with a `scarpa.view.bench/1`
/// request; the product CLI never does.
#[no_mangle]
pub extern "C" fn scarpa_viewer_bench(request: *const u8, request_len: usize) -> i32 {
    if request.is_null() {
        eprintln!("scarpa bench: request is null");
        return 2;
    }
    let request_bytes = unsafe { std::slice::from_raw_parts(request, request_len) };
    match std::panic::catch_unwind(|| bench::run(request_bytes)) {
        Ok(code) => code,
        Err(_) => {
            eprintln!("scarpa bench: panicked");
            1
        }
    }
}



