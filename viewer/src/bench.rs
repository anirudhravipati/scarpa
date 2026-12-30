//! Development measurement entry points for the viewer backend (never part of
//! the product CLI): the hover pick-latency bench (RQ-142) and the scale bench
//! (RQ-171). The design-eval harness calls `scarpa_viewer_bench(request.json)`
//! in-process through the DLL and reads the JSON it writes.
//!
//! Every number here is measured on the adapter the request names, with the
//! frame count and warm-up recorded in the output. Nothing is estimated.

use crate::camera::{self, Projection};
use crate::render;
use crate::request::{BoundsM, EffectiveCamera, Paths, PicksInput, Request, SceneMeta, State};
use crate::scn1::{Edge, Item, Scn1, Tri};
use serde_json::{json, Value};
use std::time::Instant;

/// A grid of unit boxes: `instances` items, 12 triangles and 12 edges each
/// (the bench's synthetic model — 83 334 instances = 1 000 008 triangles).
pub fn synth_boxes(instances: usize) -> Scn1 {
    let side = (instances as f64).sqrt().ceil().max(1.0) as usize;
    let pitch = 2.0f64;
    let mut rel_m: Vec<[f64; 3]> = Vec::with_capacity(instances * 8 + 1);
    let mut triangles: Vec<Tri> = Vec::with_capacity(instances * 12);
    let mut edges: Vec<Edge> = Vec::with_capacity(instances * 12);
    let mut items: Vec<Item> = Vec::with_capacity(instances);
    for idx in 0..instances {
        let gx = (idx % side) as f64;
        let gy = (idx / side) as f64;
        let ox = gx * pitch;
        let oy = gy * pitch;
        let base = rel_m.len() as u32;
        for (dx, dy, dz) in [
            (0.0, 0.0, 0.0),
            (1.0, 0.0, 0.0),
            (1.0, 1.0, 0.0),
            (0.0, 1.0, 0.0),
            (0.0, 0.0, 1.0),
            (1.0, 0.0, 1.0),
            (1.0, 1.0, 1.0),
            (0.0, 1.0, 1.0),
        ] {
            rel_m.push([ox + dx, oy + dy, dz]);
        }
        let tri_start = triangles.len() as u32;
        for (a, b, c) in [
            (0u32, 2, 1),
            (0, 3, 2),
            (4, 5, 6),
            (4, 6, 7),
            (0, 1, 5),
            (0, 5, 4),
            (2, 3, 7),
            (2, 7, 6),
            (0, 4, 7),
            (0, 7, 3),
            (1, 2, 6),
            (1, 6, 5),
        ] {
            triangles.push(Tri { v: [base + a, base + b, base + c], item: idx as u32 });
        }
        let edge_start = edges.len() as u32;
        for (a, b) in [
            (0u32, 1),
            (1, 2),
            (2, 3),
            (3, 0),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 4),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ] {
            edges.push(Edge { a: base + a, b: base + b, item: idx as u32, kind: 0, seam_milli: [0, 0, 1000] });
        }
        items.push(Item {
            item_id: format!("bench-box-{idx}"),
            entity_id: format!("bench-box-{idx}"),
            material_id: Some("bench".to_string()),
            colour: [200, 196, 188, 255],
            tri_start,
            tri_count: 12,
            edge_start,
            edge_count: 12,
            layer_index: 0,
            face_group: 0,
            role: 0,
            is_polygon: false,
            normal_milli: [0, 0, 1000],
        });
    }
    // Bounds (for the fit camera) from the last vertex.
    let mut mn = [f64::MAX; 3];
    let mut mx = [f64::MIN; 3];
    for p in &rel_m {
        for k in 0..3 {
            mn[k] = mn[k].min(p[k]);
            mx[k] = mx[k].max(p[k]);
        }
    }
    let _ = mn;
    let _ = mx;
    let total_bytes = 0;
    Scn1 {
        origin_um: [0, 0, 0],
        origin_m: [0.0, 0.0, 0.0],
        rel_m,
        triangles,
        edges,
        items,
        materials: vec!["bench".to_string()],
        colours: vec![[200, 196, 188, 255]],
        total_bytes,
        checksum: 0,
    }
}

fn scene_bounds(scn1: &Scn1) -> ([f64; 3], [f64; 3]) {
    let mut mn = [f64::MAX; 3];
    let mut mx = [f64::MIN; 3];
    for p in &scn1.rel_m {
        for k in 0..3 {
            mn[k] = mn[k].min(p[k]);
            mx[k] = mx[k].max(p[k]);
        }
    }
    (mn, mx)
}

fn bench_request(width: u32, height: u32, dpr: u32, adapter: &str, scn1: &Scn1, frames: u32, hover: Option<crate::request::HoverSpec>) -> Request {
    let (mn, mx) = scene_bounds(scn1);
    let centre = [(mn[0] + mx[0]) / 2.0, (mn[1] + mx[1]) / 2.0, (mn[2] + mx[2]) / 2.0];
    let span = (mx[0] - mn[0]).max(mx[1] - mn[1]).max(mx[2] - mn[2]).max(1.0);
    Request {
        schema: "scarpa.view.request/1".to_string(),
        building_path: "bench://synthetic".to_string(),
        paths: Paths { png: String::new(), manifest: String::new(), layout: String::new(), picks: String::new() },
        size: [width, height],
        dpr,
        frames,
        adapter: adapter.to_string(),
        binary_sha256: "bench".to_string(),
        blood_version: "bench".to_string(),
        scene: SceneMeta {
            design_hash: "bench".to_string(),
            design_prefix: "bench".to_string(),
            register: "nominal".to_string(),
            register_clause: "bench".to_string(),
            building_id: "bench".to_string(),
            building_name: "bench".to_string(),
            bounds_m: BoundsM { has_geometry: true, min: mn, max: mx },
            cut_active: false,
            visible_items: scn1.items.len() as u64,
            triangles: scn1.triangles.len() as u64,
            draw_empty: false,
            origin_um: [0, 0, 0],
        },
        state: State {
            id: "bench".to_string(),
            view: "axonometric".to_string(),
            projection: "ortho".to_string(),
            camera: Value::Null,
            clip: None,
            hover,
            selected: Vec::new(),
            legend: "open".to_string(),
            phase: "ready".to_string(),
            loading_progress: 0.0,
            error_message: String::new(),
            motion: None,
            ui_scale: 1.0,
        },
        effective_camera: EffectiveCamera {
            target_m: centre,
            yaw_deg: 35.0,
            pitch_deg: 25.0,
            distance_m: span * 3.0 + 10.0,
            ortho_height_m: Some(span * 1.15),
            fov_deg: None,
        },
        hover: None,
        layout: json!({"regions": [{"id": "viewport", "rect_px": [0.0, 0.0, width as f64, height as f64]}]}),
        picks: PicksInput { viewport: [width as f64, height as f64], samples: Vec::new() },
        window: None,
    }
}

pub fn run(request_bytes: &[u8]) -> i32 {
    let spec: Value = match serde_json::from_slice(request_bytes) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("bench: request JSON: {e}");
            return 1;
        }
    };
    if spec.get("schema").and_then(|v| v.as_str()) != Some("scarpa.view.bench/1") {
        eprintln!("bench: unsupported schema");
        return 1;
    }
    let mode = spec.get("mode").and_then(|v| v.as_str()).unwrap_or("pick");
    let out = spec.get("out").and_then(|v| v.as_str()).unwrap_or("bench.json");
    let result = match mode {
        "pick" => run_pick_bench(&spec),
        "frame" => run_frame_bench(&spec),
        "cull" => run_cull_bench(&spec),
        "gpucull" => run_gpucull_bench(&spec),
        "compare" => run_compare_bench(&spec),
        "linework" => crate::linework::run_linework_bench(&spec),
        other => Err(format!("bench mode {other} unsupported")),
    };
    match result {
        Ok(doc) => match std::fs::write(out, serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n") {
            Ok(_) => 0,
            Err(e) => {
                eprintln!("bench: cannot write {out}: {e}");
                1
            }
        },
        Err(e) => {
            eprintln!("bench: {e}");
            1
        }
    }
}

fn rnd3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// RQ-171 golden clause: the instanced/LOD path against the merged-mesh
/// reference of the same model, on the requested adapter (the harness uses
/// WARP, `--adapter cpu`). Both images come from `PreparedRender::render`,
/// the capture path's own paint function: the instanced run is built from
/// `build_inst_types` + `build_mesh_masked`, the reference from `build_mesh`
/// with no types at all. Reports byte identity, the largest channel
/// difference and the changed-pixel share.
fn run_compare_bench(spec: &Value) -> Result<Value, String> {
    let width = spec.get("width").and_then(|v| v.as_u64()).unwrap_or(1600) as u32;
    let height = spec.get("height").and_then(|v| v.as_u64()).unwrap_or(1000) as u32;
    let adapter = spec.get("adapter").and_then(|v| v.as_str()).unwrap_or("cpu");
    let instances = spec.get("instances").and_then(|v| v.as_u64()).unwrap_or(10_000) as usize;
    let fonts = crate::text::Fonts::load().map_err(|e| format!("fonts: {e}"))?;
    let atlas = crate::text::GlyphAtlas::build(&fonts, &[]).map_err(|e| format!("atlas: {e}"))?;
    let start = Instant::now();
    let scn1 = synth_boxes(instances);
    let req = bench_request(width, height, 1, adapter, &scn1, 1, None);
    let cam = camera::Camera {
        projection: Projection::Ortho,
        target: req.effective_camera.target_m,
        yaw_deg: req.effective_camera.yaw_deg,
        pitch_deg: req.effective_camera.pitch_deg,
        distance_m: req.effective_camera.distance_m,
        ortho_height_m: req.effective_camera.ortho_height_m.unwrap_or(1.0),
        fov_deg: 45.0,
    };
    let projector: camera::Projector = camera::projector(&cam, scn1.origin_m, width as f64, height as f64, &scn1.rel_m);
    let (types, mask) = crate::instancing::build_inst_types(&scn1, &req);
    let mesh_i = render::build_mesh_masked(&scn1, &req, Some(&mask));
    let (prep_i, _) = render::prepare_render(&req, &scn1, &projector, &mesh_i, &types, &[], &atlas.pixels, crate::text::ATLAS_W, crate::text::ATLAS_H, adapter, start).map_err(|f| f.message())?;
    let out_i = prep_i.render(1, 0).map_err(|f| f.message())?;
    let mesh_m = render::build_mesh(&scn1, &req);
    let (prep_m, _) = render::prepare_render(&req, &scn1, &projector, &mesh_m, &[], &[], &atlas.pixels, crate::text::ATLAS_W, crate::text::ATLAS_H, adapter, start).map_err(|f| f.message())?;
    let out_m = prep_m.render(1, 0).map_err(|f| f.message())?;
    let n = out_i.rgba.len().min(out_m.rgba.len());
    let mut max_diff: i32 = 0;
    let mut changed_px: u64 = 0;
    let mut changed: Vec<[u32; 2]> = Vec::new();
    for px in 0..(n / 4) {
        let mut hit = false;
        for k in 0..4 {
            let d = (out_i.rgba[px * 4 + k] as i32 - out_m.rgba[px * 4 + k] as i32).abs();
            if d > max_diff {
                max_diff = d;
            }
            if d > 0 {
                hit = true;
            }
        }
        if hit {
            changed_px += 1;
            if changed.len() < 12 {
                changed.push([(px as u32) % width, (px as u32) / width]);
            }
        }
    }
    let total_px = (n / 4) as u64;
    let id_equal = out_i.ids == out_m.ids;
    let id_diff: u64 = out_i.ids.iter().zip(out_m.ids.iter()).filter(|(a, b)| a != b).count() as u64;
    Ok(json!({
        "schema": "scarpa.view.bench/1",
        "mode": "compare",
        "adapter": render::adapter_kind_name(prep_i.info.device_type),
        "adapter_name": prep_i.info.name,
        "backend": render::backend_name(prep_i.info.backend),
        "width": width,
        "height": height,
        "instances": instances,
        "triangles": scn1.triangles.len(),
        "instanced_types": prep_i.instanced_types,
        "instanced_visible_instances": prep_i.instanced_instances,
        "instanced_draws": prep_i.instanced_draws,
        "reference_draws": prep_m.draw_calls,
        "rgba_bytes": n,
        "rgba_identical": max_diff == 0 && out_i.rgba.len() == out_m.rgba.len(),
        "max_channel_diff": max_diff,
        "changed_px": changed_px,
        "changed_pct": if total_px > 0 { (changed_px as f64) * 100.0 / (total_px as f64) } else { 0.0 },
        "changed_sample_px": changed,
        "id_identical": id_equal,
        "id_changed": id_diff,
        "id_pixels": out_i.ids.len(),
    }))
}

fn pct_ms(vals: &[f64], p: f64) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    let mut v = vals.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((v.len() as f64 - 1.0) * p).round() as usize;
    v[idx.min(v.len() - 1)]
}

/// RQ-171 scale bench: steady-state frame time on the synthetic box grid at
/// each requested instance count (83 334 boxes = 1 000 008 triangles; 416 667
/// boxes = 5 000 004 triangles). One frame is exactly the capture path's
/// definition: encode the frame, submit it, wait for the GPU to finish it.
/// Reports p50/p95/max ms, draw calls per frame, and the load-to-first-frame
/// time from the model's vertices to the prepared device state.
fn run_frame_bench(spec: &Value) -> Result<Value, String> {
    let width = spec.get("width").and_then(|v| v.as_u64()).unwrap_or(1600) as u32;
    let height = spec.get("height").and_then(|v| v.as_u64()).unwrap_or(1000) as u32;
    let frames = spec.get("frames").and_then(|v| v.as_u64()).unwrap_or(60) as u32;
    let warmup = spec.get("warmup").and_then(|v| v.as_u64()).unwrap_or(10) as u32;
    let adapter = spec.get("adapter").and_then(|v| v.as_str()).unwrap_or("gpu");
    // "merged": true renders the same model through the pre-RQ-171 merged
    // mesh (no instanced types) so the two paths can be measured back to back
    // on the same host conditions.
    let merged_path = spec.get("merged").and_then(|v| v.as_bool()).unwrap_or(false);
    let sizes: Vec<usize> = spec
        .get("instances")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect())
        .unwrap_or_else(|| vec![10_000usize, 83_334usize, 416_667usize]);
    let fonts = crate::text::Fonts::load().map_err(|e| format!("fonts: {e}"))?;
    let atlas = crate::text::GlyphAtlas::build(&fonts, &[]).map_err(|e| format!("atlas: {e}"))?;
    let mut rows: Vec<Value> = Vec::new();
    let mut adapter_doc = Value::Null;
    for instances in sizes {
        let start = Instant::now();
        let scn1 = synth_boxes(instances);
        let triangles = scn1.triangles.len();
        let edges = scn1.edges.len();
        let req = bench_request(width, height, 1, adapter, &scn1, frames, None);
        let cam = camera::Camera {
            projection: Projection::Ortho,
            target: req.effective_camera.target_m,
            yaw_deg: req.effective_camera.yaw_deg,
            pitch_deg: req.effective_camera.pitch_deg,
            distance_m: req.effective_camera.distance_m,
            ortho_height_m: req.effective_camera.ortho_height_m.unwrap_or(1.0),
            fov_deg: 45.0,
        };
        let build_start = Instant::now();
        let projector: camera::Projector = camera::projector(&cam, scn1.origin_m, width as f64, height as f64, &scn1.rel_m);
        let (types, instanced_mask) = if merged_path {
            (Vec::new(), vec![false; scn1.items.len()])
        } else {
            crate::instancing::build_inst_types(&scn1, &req)
        };
        let mesh = render::build_mesh_masked(&scn1, &req, if merged_path { None } else { Some(&instanced_mask) });
        let mesh_ms = build_start.elapsed().as_secs_f64() * 1000.0;
        let (prepared, load_ms) = render::prepare_render(&req, &scn1, &projector, &mesh, &types, &[], &atlas.pixels, crate::text::ATLAS_W, crate::text::ATLAS_H, adapter, start).map_err(|f| f.message())?;
        let mut times: Vec<f64> = Vec::with_capacity(frames as usize);
        let mut first_frame_ms = 0.0f64;
        for f in 0..(warmup + frames) {
            let t0 = Instant::now();
            let cmd = prepared.encode_frame(&prepared.colour_view, false);
            prepared.queue.submit(std::iter::once(cmd));
            let _ = prepared.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
            if f == 0 {
                // Model -> first rendered frame on the device (RQ-171: <= 1 s).
                first_frame_ms = start.elapsed().as_secs_f64() * 1000.0;
            }
            if f >= warmup {
                times.push(t0.elapsed().as_secs_f64() * 1000.0);
            }
        }
        let info = &prepared.info;
        adapter_doc = json!({
            "kind": render::adapter_kind_name(info.device_type),
            "name": info.name,
            "backend": render::backend_name(info.backend),
            "driver": info.driver,
        });
        let max = times.iter().cloned().fold(0.0f64, f64::max);
        rows.push(json!({
            "instances": instances,
            "triangles": triangles,
            "edges": edges,
            "path": if merged_path { "merged" } else { "instanced" },
            "draw_calls": prepared.draw_calls,
            "instanced_types": prepared.instanced_types,
            "instanced_visible_instances": prepared.instanced_instances,
            "instanced_draws": prepared.instanced_draws,
            "frames": frames,
            "warmup": warmup,
            "frame_p50_ms": rnd3(pct_ms(&times, 0.50)),
            "frame_p95_ms": rnd3(pct_ms(&times, 0.95)),
            "frame_max_ms": rnd3(max),
            "mesh_build_ms": rnd3(mesh_ms),
            "load_to_first_frame_ms": rnd3(load_ms),
            // Model -> first rendered frame on the device (the RQ-171 <= 1 s
            // target), captured after the first frame is submitted and waited.
            "first_frame_ms": rnd3(first_frame_ms),
        }));
    }
    Ok(json!({
        "schema": "scarpa.view.bench/1",
        "mode": "frame",
        "path": if merged_path { "merged" } else { "instanced" },
        "adapter": adapter_doc,
        "width": width,
        "height": height,
        "dpr": 1,
        "rows": rows,
    }))
}

/// A ring of `MAP_READ` staging buffers over the viewport id texture.
/// `copy_into` queues the copy after the frame; `map` registers the
/// asynchronous map; `drain` reads every slot whose callback fired, unmaps it
/// and records the latency from request to readable. Nothing in `map` or
/// `drain` blocks.
/// RQ-142 hover pick-latency bench. Renders `frames` frames of the synthetic
/// model, copying the id buffer into a 4-slot readback ring and mapping it
/// asynchronously. The hover pick requested at frame N is read from the slot
/// when its map callback fires — normally during frame N+1, so one frame of
/// latency and no synchronous readback wait. The loop still blocks once per
/// frame on the previous submission's fence (the headless analogue of
/// present/vsync — pacing, not a readback wait); `sync_readback: true` blocks
/// on this frame's own map instead: the control the harness must flag.
fn run_pick_bench(spec: &Value) -> Result<Value, String> {
    let instances = spec.get("instances").and_then(|v| v.as_u64()).unwrap_or(83_334) as usize;
    let width = spec.get("width").and_then(|v| v.as_u64()).unwrap_or(1600) as u32;
    let height = spec.get("height").and_then(|v| v.as_u64()).unwrap_or(1000) as u32;
    let frames = spec.get("frames").and_then(|v| v.as_u64()).unwrap_or(120) as u32;
    let warmup = spec.get("warmup").and_then(|v| v.as_u64()).unwrap_or(10) as u32;
    let adapter = spec.get("adapter").and_then(|v| v.as_str()).unwrap_or("gpu");
    let sync_mode = spec.get("sync_readback").and_then(|v| v.as_bool()).unwrap_or(false);
    let start = Instant::now();
    let scn1 = synth_boxes(instances);
    let triangles = scn1.triangles.len();
    let req = bench_request(width, height, 1, adapter, &scn1, frames, None);
    let fonts = crate::text::Fonts::load().map_err(|e| format!("fonts: {e}"))?;
    let atlas = crate::text::GlyphAtlas::build(&fonts, &[]).map_err(|e| format!("atlas: {e}"))?;
    let cam = camera::Camera {
        projection: Projection::Ortho,
        target: req.effective_camera.target_m,
        yaw_deg: req.effective_camera.yaw_deg,
        pitch_deg: req.effective_camera.pitch_deg,
        distance_m: req.effective_camera.distance_m,
        ortho_height_m: req.effective_camera.ortho_height_m.unwrap_or(1.0),
        fov_deg: 45.0,
    };
    let build_start = Instant::now();
    let projector: camera::Projector = camera::projector(&cam, scn1.origin_m, width as f64, height as f64, &scn1.rel_m);
    let (types, instanced_mask) = crate::instancing::build_inst_types(&scn1, &req);
    let mesh = render::build_mesh_masked(&scn1, &req, Some(&instanced_mask));
    let mesh_ms = build_start.elapsed().as_secs_f64() * 1000.0;
    let (prepared, _load_ms) = render::prepare_render(&req, &scn1, &projector, &mesh, &types, &[], &atlas.pixels, crate::text::ATLAS_W, crate::text::ATLAS_H, adapter, start).map_err(|f| f.message())?;
    let load_to_first_frame_ms = start.elapsed().as_secs_f64() * 1000.0;

    // Readback ring over the viewport id texture: four MAP_READ staging
    // buffers, each mapped asynchronously right after the frame it copies. The
    // async path never blocks: an answer is read (and its slot unmapped) on a
    // later loop turn, once the map callback has fired. Any blocking wait is
    // counted in `ring.sync_waits`; the async path must leave it at 0.
    const SLOTS: usize = 4;
    let w = prepared.vp_px[2];
    let h = prepared.vp_px[3];
    // The hover point: the viewport centre (the model's centre projects there).
    // The picker is `crate::hover::HoverPicker`, the type an interactive
    // window's hover is meant to use once a window exists (none is built yet):
    // it copies a 5 x 5 texel tile around the pick
    // point into a 1 280-byte staging buffer, never the whole 6.4 MB id texture.
    let (pick_px, pick_py) = (w / 2, h / 2);
    let mut ring = crate::hover::HoverPicker::new(&prepared.device, SLOTS);
    let mut frame_times: Vec<f64> = Vec::with_capacity(frames as usize);
    let mut last_submit: Option<wgpu::SubmissionIndex> = None;
    for f in 0..(warmup + frames) {
        let t0 = Instant::now();
        let slot = (f as usize) % SLOTS;
        if !sync_mode {
            // Frame pacing: the headless analogue of present / vsync. The loop
            // waits for the frame submitted one step earlier to finish on the
            // GPU (the frame fence, never the readback map). When it returns,
            // the previous frame's id copy is done and its map callback has
            // fired, so the answer is read on this loop turn: one frame of
            // latency, zero blocking readback waits (one fence wait per frame is pacing).
            if let Some(prev) = last_submit.take() {
                let _ = prepared.device.poll(wgpu::PollType::Wait { submission_index: Some(prev), timeout: None });
            }
        }
        if ring.in_flight(slot) {
            // A straggler: the slot's previous map has not fired after
            // SLOTS-1 frames. The async path must not need this branch; every
            // wait it takes is counted as a stall.
            ring.sync_waits += 1;
            for _ in 0..1000 {
                let _ = prepared.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
                ring.drain(f, warmup);
                if !ring.in_flight(slot) {
                    break;
                }
            }
        }
        let cmd = prepared.encode_frame(&prepared.colour_view, false);
        let mut enc = prepared.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pick-copy") });
        let (col, row) = ring.copy_at(&mut enc, &prepared.id_tex, w, h, pick_px, pick_py, slot);
        let copy = enc.finish();
        let submitted = prepared.queue.submit([cmd, copy]);
        ring.map(slot, f, col, row);
        if sync_mode {
            // Control: block until this frame's map has fired, then read it
            // (the synchronous same-frame readback the predicate flags).
            let _ = prepared.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
            ring.sync_waits += 1;
            ring.drain(f, warmup);
        } else {
            // Non-blocking pump: read whatever earlier frames' maps completed.
            let _ = prepared.device.poll(wgpu::PollType::Poll);
            ring.drain(f, warmup);
        }
        if !sync_mode {
            last_submit = submitted;
        }
        let dt = t0.elapsed().as_secs_f64() * 1000.0;
        if f >= warmup {
            frame_times.push(dt);
        }
    }
    let resolved = ring.resolved;
    let picks_nonzero = ring.picks_nonzero;
    let last_pick = ring.last_item;
    let sync_waits = ring.sync_waits;
    let latencies = ring.latencies_ms.clone();
    let wait_frames = ring.wait_frames.clone();

    let info = &prepared.info;
    let pct = |vals: &[f64], p: f64| -> f64 {
        if vals.is_empty() {
            return 0.0;
        }
        let mut v = vals.to_vec();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let idx = ((v.len() as f64 - 1.0) * p).round() as usize;
        v[idx.min(v.len() - 1)]
    };
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    Ok(json!({
        "schema": "scarpa.view.bench/1",
        "mode": "pick",
        "readback": if sync_mode { "sync_same_frame" } else { "async_previous_frame" },
        "adapter": {
            "kind": render::adapter_kind_name(info.device_type),
            "name": info.name,
            "backend": render::backend_name(info.backend),
            "driver": info.driver,
        },
        "width": width, "height": height, "dpr": 1,
        "instances": instances,
        "triangles": triangles,
        "frames": frames, "warmup": warmup,
        "frame_time_p50_ms": r3(pct(&frame_times, 0.50)),
        "frame_time_p95_ms": r3(pct(&frame_times, 0.95)),
        "frame_time_max_ms": r3(frame_times.iter().cloned().fold(0.0, f64::max)),
        "pick_latency_p50_ms": r3(pct(&latencies, 0.50)),
        "pick_latency_p95_ms": r3(pct(&latencies, 0.95)),
        "pick_latency_max_ms": r3(latencies.iter().cloned().fold(0.0, f64::max)),
        // `pick_latency_frames_max` is the max over the 120 recorded frames
        // of `wait_frames` (frames between the request and the resolved
        // readback), one frame on the async path. It is a maximum, not a p95.
        "pick_latency_frames_max": wait_frames.iter().cloned().max().unwrap_or(0),
        "picks_resolved": resolved,
        "picks_nonzero": picks_nonzero,
        "readback_tile_px": [crate::hover::TILE, crate::hover::TILE],
        "readback_bytes_per_pick": ring.bytes_per_pick(),
        "last_picked_id": last_pick,
        "sync_readback_count": sync_waits,
        "mesh_build_ms": r3(mesh_ms),
        "load_to_first_frame_ms": r3(load_to_first_frame_ms),
    }))
}

/// RQ-171 CPU frustum-cull cost and the sub-pixel omission control. Builds
/// the instanced types of the synthetic box grid at each instance count,
/// classifies them with `instancing::Culler` (the same clip test, area floor
/// and shell choice the GPU compute cull would run), and times the CPU cull.
/// `control_max_culled_area_px2` is the same cull with the deliberate
/// omission switched on: an instance at >= 4 px2 is dropped and its area
/// recorded, so a predicate can flag it.
fn run_cull_bench(spec: &Value) -> Result<Value, String> {
    let width = spec.get("width").and_then(|v| v.as_u64()).unwrap_or(1600) as u32;
    let height = spec.get("height").and_then(|v| v.as_u64()).unwrap_or(1000) as u32;
    let frames = spec.get("frames").and_then(|v| v.as_u64()).unwrap_or(30) as u32;
    let sizes: Vec<usize> = spec
        .get("instances")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect())
        .unwrap_or_else(|| vec![10_000usize, 100_000usize, 416_667usize]);
    let mut rows: Vec<Value> = Vec::new();
    for instances in sizes {
        let scn1 = synth_boxes(instances);
        let req = bench_request(width, height, 1, "cpu", &scn1, 1, None);
        let cam = camera::Camera {
            projection: Projection::Ortho,
            target: req.effective_camera.target_m,
            yaw_deg: req.effective_camera.yaw_deg,
            pitch_deg: req.effective_camera.pitch_deg,
            distance_m: req.effective_camera.distance_m,
            ortho_height_m: req.effective_camera.ortho_height_m.unwrap_or(1.0),
            fov_deg: 45.0,
        };
        let projector: camera::Projector = camera::projector(&cam, scn1.origin_m, width as f64, height as f64, &scn1.rel_m);
        let (types, _mask) = crate::instancing::build_inst_types(&scn1, &req);
        let culler = crate::instancing::Culler::new(&projector, width, height);
        let mut vis: [Vec<crate::instancing::Inst>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut times: Vec<f64> = Vec::with_capacity(frames as usize);
        let mut stats = crate::instancing::CullStats::default();
        for f in 0..(frames + 5) {
            let t0 = Instant::now();
            let mut frame_stats = crate::instancing::CullStats::default();
            for ty in &types {
                frame_stats.add(&crate::instancing::cull_type_cpu(&culler, ty, &mut vis, false));
            }
            if f >= 5 {
                times.push(t0.elapsed().as_secs_f64() * 1000.0);
                stats = frame_stats;
            }
        }
        let mut ctrl = crate::instancing::CullStats::default();
        for ty in &types {
            ctrl.add(&crate::instancing::cull_type_cpu(&culler, ty, &mut vis, true));
        }
        rows.push(json!({
            "instances": instances,
            "types": types.len(),
            "cull_p50_ms": rnd3(pct_ms(&times, 0.50)),
            "cull_p95_ms": rnd3(pct_ms(&times, 0.95)),
            "cull_max_ms": rnd3(times.iter().cloned().fold(0.0f64, f64::max)),
            "visible": stats.visible,
            "culled_outside": stats.culled_outside,
            "culled_subpixel": stats.culled_subpixel,
            "max_culled_area_px2": rnd3(stats.max_culled_area_px2),
            "control_max_culled_area_px2": rnd3(ctrl.max_culled_area_px2),
            "control_flags": ctrl.max_culled_area_px2 >= 4.0,
            "frames": frames,
        }));
    }
    // Large-count sweep on the cylinder LOD type (no SCN1 needed): the
    // instance count at which the CPU frustum cull first exceeds one 60 Hz
    // frame (instancing::CPU_CULL_BUDGET_MS) is the declared compute-cull
    // threshold for RQ-171.
    let type_sizes: Vec<usize> = spec
        .get("type_instances")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect())
        .unwrap_or_else(|| vec![65_536usize, 262_144, 1_048_576, 4_194_304]);
    let base = synth_boxes(1024);
    let breq = bench_request(width, height, 1, "cpu", &base, 1, None);
    let bcam = camera::Camera {
        projection: Projection::Ortho,
        target: breq.effective_camera.target_m,
        yaw_deg: breq.effective_camera.yaw_deg,
        pitch_deg: breq.effective_camera.pitch_deg,
        distance_m: breq.effective_camera.distance_m,
        ortho_height_m: breq.effective_camera.ortho_height_m.unwrap_or(1.0),
        fov_deg: 45.0,
    };
    let bproj: camera::Projector = camera::projector(&bcam, base.origin_m, width as f64, height as f64, &base.rel_m);
    let bculler = crate::instancing::Culler::new(&bproj, width, height);
    let mut type_rows: Vec<Value> = Vec::new();
    let budget = crate::instancing::CPU_CULL_BUDGET_MS;
    for instances in type_sizes {
        let ty = crate::instancing::cylinder_lod_type(instances);
        let mut vis: [Vec<crate::instancing::Inst>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut times: Vec<f64> = Vec::with_capacity(frames as usize);
        let mut stats = crate::instancing::CullStats::default();
        for f in 0..(frames + 5) {
            let t0 = Instant::now();
            let st = crate::instancing::cull_type_cpu(&bculler, &ty, &mut vis, false);
            if f >= 5 {
                times.push(t0.elapsed().as_secs_f64() * 1000.0);
                stats = st;
            }
        }
        let p50 = pct_ms(&times, 0.50);
        type_rows.push(json!({
            "instances": instances,
            "shells": ty.shells.len(),
            "cull_p50_ms": rnd3(p50),
            "cull_p95_ms": rnd3(pct_ms(&times, 0.95)),
            "over_frame_budget": p50 > budget,
            "visible": stats.visible,
            "culled_outside": stats.culled_outside,
            "culled_subpixel": stats.culled_subpixel,
            "max_culled_area_px2": rnd3(stats.max_culled_area_px2),
            "frames": frames,
        }));
    }
    Ok(json!({
        "schema": "scarpa.view.bench/1",
        "mode": "cull",
        "width": width,
        "height": height,
        "budget_ms": budget,
        "rows": rows,
        "type_rows": type_rows,
    }))
}

fn empty_scn1() -> Scn1 {
    Scn1 {
        origin_um: [0, 0, 0],
        origin_m: [0.0, 0.0, 0.0],
        rel_m: vec![[0.0, 0.0, 0.0]],
        triangles: Vec::new(),
        edges: Vec::new(),
        items: Vec::new(),
        materials: Vec::new(),
        colours: Vec::new(),
        total_bytes: 0,
        checksum: 0,
    }
}

fn empty_mesh() -> render::MeshData {
    render::MeshData { tri_verts: Vec::new(), tint_sel: Vec::new(), tint_hov: Vec::new(), edge_base: Vec::new(), edge_sel: Vec::new(), edge_hov: Vec::new(), triangles: 0, edges_all_items: false }
}

fn stats_visible(idx: &[Vec<u32>; 3]) -> [u64; 3] {
    [idx[0].len() as u64, idx[1].len() as u64, idx[2].len() as u64]
}

/// RQ-171 measured compute-cull threshold + GPU compaction verification.
///
/// Part 1 (`rows`): sweeps instance counts of the synthetic cylinder LOD type
/// and times one CPU frustum cull (`instancing::cull_type_cpu`) per frame
/// in-process on the calling thread, 1600x1000 dpr 1, under the same fixed
/// ortho camera bench mode "cull" uses for its type sweep (fitted to a
/// 1024-box reference grid; the type's grid grows past the fixed view). The
/// frame budget is one 60 Hz frame (`instancing::CPU_CULL_BUDGET_MS` = 16.667
/// ms); `threshold_instances` is the first sweep count whose p50 cull time
/// exceeds it, `largest_within_budget` the largest sweep count below it.
///
/// Part 2 (`gpu_rows`): for each count in `gpu_instances` builds the same
/// type three ways through `render::prepare_render_cull`: forced CPU cull +
/// direct instanced draw, forced GPU compute compaction + indirect draw, and
/// the product `CullPath::Auto` (GPU only at or above the declared threshold).
/// Compares the GPU compacted visible instance indices against the CPU cull set
/// per shell, compares the rendered frames (RGBA bytes and the id buffer) and
/// checks the omit rule: no instance at >= 4 px² may be absent from the drawn
/// set. The positive control culls an instance at >= 4 px² on purpose and
/// reports its area so the predicate flags it.
fn run_gpucull_bench(spec: &Value) -> Result<Value, String> {
    let width = spec.get("width").and_then(|v| v.as_u64()).unwrap_or(1600) as u32;
    let height = spec.get("height").and_then(|v| v.as_u64()).unwrap_or(1000) as u32;
    let frames = spec.get("frames").and_then(|v| v.as_u64()).unwrap_or(30) as u32;
    let warmup = spec.get("warmup").and_then(|v| v.as_u64()).unwrap_or(5) as u32;
    let adapter = spec.get("adapter").and_then(|v| v.as_str()).unwrap_or("gpu");
    let sizes: Vec<usize> = spec
        .get("instances")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect())
        .unwrap_or_else(|| vec![10_000usize, 83_334, 100_000, 416_667, 1_000_000, 1_250_000, 1_500_000, 2_000_000, 2_500_000, 3_000_000, 4_000_000, 5_000_000]);
    let gpu_sizes: Vec<usize> = spec
        .get("gpu_instances")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect())
        .unwrap_or_else(|| vec![10_000usize, 100_000, 1_500_000, 3_000_000, 5_000_000]);

    // ---- Part 1: CPU frustum-cull cost per frame vs instance count ----
    let base = synth_boxes(1024);
    let breq = bench_request(width, height, 1, adapter, &base, 1, None);
    let bcam = camera::Camera {
        projection: Projection::Ortho,
        target: breq.effective_camera.target_m,
        yaw_deg: breq.effective_camera.yaw_deg,
        pitch_deg: breq.effective_camera.pitch_deg,
        distance_m: breq.effective_camera.distance_m,
        ortho_height_m: breq.effective_camera.ortho_height_m.unwrap_or(1.0),
        fov_deg: 45.0,
    };
    let bproj: camera::Projector = camera::projector(&bcam, base.origin_m, width as f64, height as f64, &base.rel_m);
    let bculler = crate::instancing::Culler::new(&bproj, width, height);
    let budget = crate::instancing::CPU_CULL_BUDGET_MS;
    let mut rows: Vec<Value> = Vec::new();
    for &instances in &sizes {
        let ty = crate::instancing::cylinder_lod_type(instances);
        let mut vis: [Vec<crate::instancing::Inst>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut times: Vec<f64> = Vec::with_capacity(frames as usize);
        let mut first_ms = 0.0f64;
        let mut stats = crate::instancing::CullStats::default();
        for f in 0..(frames + warmup) {
            let t0 = Instant::now();
            let st = crate::instancing::cull_type_cpu(&bculler, &ty, &mut vis, false);
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            if f == 0 {
                first_ms = ms;
            }
            if f >= warmup {
                times.push(ms);
                stats = st;
            }
        }
        let p50 = pct_ms(&times, 0.50);
        let over = p50 > budget;
        // Positive control: the cull drops the first visible instance at
        // >= 4 px² on purpose and records its area so the predicate flags it.
        let ctrl = crate::instancing::cull_type_cpu(&bculler, &ty, &mut vis, true);
        rows.push(json!({
            "instances": instances,
            "shells": ty.shells.len(),
            "triangles_finest": ty.tri_total,
            "cull_first_ms": rnd3(first_ms),
            "cull_p50_ms": rnd3(p50),
            "cull_p95_ms": rnd3(pct_ms(&times, 0.95)),
            "cull_max_ms": rnd3(times.iter().cloned().fold(0.0f64, f64::max)),
            "over_frame_budget": over,
            "visible": stats.visible,
            "culled_outside": stats.culled_outside,
            "culled_subpixel": stats.culled_subpixel,
            "max_culled_area_px2": rnd3(stats.max_culled_area_px2),
            "omits_nothing_ge_4px2": stats.max_culled_area_px2 < 4.0,
            "control_max_culled_area_px2": rnd3(ctrl.max_culled_area_px2),
            "control_flags": ctrl.max_culled_area_px2 >= 4.0,
            "frames": frames,
            "warmup": warmup,
        }));
    }
    let threshold_measured: Option<usize> = rows
        .iter()
        .find(|r| r["over_frame_budget"].as_bool().unwrap_or(false))
        .and_then(|r| r["instances"].as_u64())
        .map(|v| v as usize);
    let largest_within: Option<usize> = rows
        .iter()
        .filter(|r| !r["over_frame_budget"].as_bool().unwrap_or(true))
        .filter(|r| threshold_measured.map(|t| (r["instances"].as_u64().unwrap_or(u64::MAX) as usize) < t).unwrap_or(true))
        .filter_map(|r| r["instances"].as_u64())
        .max()
        .map(|v| v as usize);
    let declared = crate::instancing::GPU_CULL_THRESHOLD;

    // ---- Part 2: GPU compaction + indirect draw vs CPU cull, per count ----
    let cam_spec = spec.get("camera");
    let cam_proj = cam_spec.and_then(|c| c.get("projection")).and_then(|v| v.as_str()).unwrap_or("perspective").to_string();
    let cam_yaw = cam_spec.and_then(|c| c.get("yaw_deg")).and_then(|v| v.as_f64()).unwrap_or(35.0);
    let cam_pitch = cam_spec.and_then(|c| c.get("pitch_deg")).and_then(|v| v.as_f64()).unwrap_or(25.0);
    let cam_dist = cam_spec.and_then(|c| c.get("distance_m")).and_then(|v| v.as_f64()).unwrap_or(60.0);
    let cam_ortho = cam_spec.and_then(|c| c.get("ortho_height_m")).and_then(|v| v.as_f64()).unwrap_or(40.0);
    let cam_fov = cam_spec.and_then(|c| c.get("fov_deg")).and_then(|v| v.as_f64()).unwrap_or(45.0);
    let atlas = [0u8; 1];
    let scn1 = empty_scn1();
    let mesh = empty_mesh();
    let mut gpu_rows: Vec<Value> = Vec::new();
    let mut device_doc = Value::Null;
    let mut all_equal = true;
    for &instances in &gpu_sizes {
        let ty = crate::instancing::cylinder_lod_type(instances);
        let side = (instances as f64).sqrt().ceil().max(1.0);
        let pitch_m = 2.0f64;
        let c = (side - 1.0) * pitch_m * 0.5 + 0.5;
        let target = [c, c, 0.5];
        let cam = camera::Camera {
            projection: if cam_proj == "ortho" { Projection::Ortho } else { Projection::Perspective },
            target,
            yaw_deg: cam_yaw,
            pitch_deg: cam_pitch,
            distance_m: cam_dist,
            ortho_height_m: cam_ortho,
            fov_deg: cam_fov,
        };
        let ext = (side - 1.0) * pitch_m + 1.0;
        let pts = [[0.0, 0.0, 0.0], [ext, 0.0, 0.0], [0.0, ext, 0.0], [ext, ext, 0.0], [0.0, 0.0, 1.0], [ext, 0.0, 1.0], [0.0, ext, 1.0], [ext, ext, 1.0]];
        let projector: camera::Projector = camera::projector(&cam, [0.0, 0.0, 0.0], width as f64, height as f64, &pts);
        let culler = crate::instancing::Culler::new(&projector, width, height);
        let req = bench_request(width, height, 1, adapter, &scn1, 1, None);
        let shells = ty.shells.len();
        // CPU cull reference: the visible instance indices per shell, and the
        // largest projected area of an instance the sub-pixel floor culled.
        let mut cpu_idx: [Vec<u32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut max_culled_area = 0.0f64;
        let mut culled_outside = 0u64;
        let mut culled_subpixel = 0u64;
        for (i, inst) in ty.instances.iter().enumerate() {
            match culler.classify(inst.origin, ty.centre, ty.radius, shells) {
                crate::instancing::Class::Outside => culled_outside += 1,
                crate::instancing::Class::SubPixel(a) => {
                    culled_subpixel += 1;
                    if a > max_culled_area {
                        max_culled_area = a;
                    }
                }
                crate::instancing::Class::Visible(_, sh) => cpu_idx[sh as usize].push(i as u32),
            }
        }
        let mut ctrl_vis: [Vec<crate::instancing::Inst>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let ctrl = crate::instancing::cull_type_cpu(&culler, &ty, &mut ctrl_vis, true);

        // Reference: CPU cull + direct instanced draw.
        let start = Instant::now();
        let (prep_c, _) = render::prepare_render_cull(&req, &scn1, &projector, &mesh, std::slice::from_ref(&ty), &[], &atlas, 1, 1, adapter, start, render::CullPath::ForceCpu).map_err(|f| f.message())?;
        let out_c = prep_c.render(1, 1).map_err(|f| f.message())?;
        let cpu_draw_calls = prep_c.draw_calls;
        let cpu_gpu_types = prep_c.gpu_types;
        drop(prep_c);

        // GPU compute compaction + indirect draw.
        let start = Instant::now();
        let (prep_g, _) = render::prepare_render_cull(&req, &scn1, &projector, &mesh, std::slice::from_ref(&ty), &[], &atlas, 1, 1, adapter, start, render::CullPath::ForceGpu).map_err(|f| f.message())?;
        let out_g = prep_g.render(1, 1).map_err(|f| f.message())?;
        let gpu_draw_calls = prep_g.draw_calls;
        let gpu_types = prep_g.gpu_types;
        let rb = prep_g.read_gpu_cull().map_err(|f| f.message())?;
        let info = &prep_g.info;
        let adapter_doc = json!({
            "kind": render::adapter_kind_name(info.device_type),
            "name": info.name,
            "backend": render::backend_name(info.backend),
            "driver": info.driver,
        });
        if device_doc.is_null() {
            device_doc = adapter_doc.clone();
        }
        drop(prep_g);

        // Compacted visible-instance comparison, per shell.
        let mut shell_docs: Vec<Value> = Vec::new();
        let mut sets_equal = rb.len() == 1;
        let mut args_counts_ok = rb.len() == 1;
        let mut gpu_visible: [Vec<u32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        if let Some(r) = rb.first() {
            for si in 0..3 {
                let gv = &r.visible[si];
                let c = r.args.get(si * 8 + 1).copied().unwrap_or(u32::MAX) as usize;
                let vc_tri = r.args.get(si * 8).copied().unwrap_or(0);
                let vc_edge = r.args.get(si * 8 + 4).copied().unwrap_or(0);
                if si < shells {
                    let want_tri = if ty.shells[si].tri_verts.is_empty() { 0 } else { ty.shells[si].tri_verts.len() as u32 };
                    let want_edge = (ty.shells[si].edge_tpl.len() * 6) as u32;
                    if vc_tri != want_tri || vc_edge != want_edge {
                        args_counts_ok = false;
                    }
                } else if c != 0 {
                    args_counts_ok = false;
                }
                let mut a = cpu_idx[si].clone();
                a.sort_unstable();
                let mut b = gv.clone();
                b.sort_unstable();
                let in_range = b.iter().all(|&x| (x as usize) < instances);
                let dup_free = b.windows(2).all(|w| w[0] != w[1]);
                let equal = a == b && c == b.len() && in_range;
                let order_equal = &cpu_idx[si] == gv;
                sets_equal &= equal && order_equal;
                gpu_visible[si] = gv.clone();
                shell_docs.push(json!({
                    "shell": si,
                    "cpu_visible": a.len(),
                    "gpu_visible": b.len(),
                    "args_instance_count": c,
                    "indices_equal": equal,
                    "order_equal_cpu": order_equal,
                    "in_range": in_range,
                    "duplicate_free": dup_free,
                }));
            }
        } else {
            sets_equal = false;
            args_counts_ok = false;
        }

        // Omit rule on the GPU set: an instance the classify rule says is
        // visible (>= 1 px²) and is absent from the compacted lists.
        let mut present = vec![false; instances];
        for si in 0..3 {
            for &ix in &gpu_visible[si] {
                if (ix as usize) < instances {
                    present[ix as usize] = true;
                }
            }
        }
        let mut gpu_omitted_visible = 0u64;
        let mut gpu_max_omitted_area = 0.0f64;
        for (i, inst) in ty.instances.iter().enumerate() {
            if let crate::instancing::Class::Visible(area, _) = culler.classify(inst.origin, ty.centre, ty.radius, shells) {
                if !present[i] {
                    gpu_omitted_visible += 1;
                    if area > gpu_max_omitted_area {
                        gpu_max_omitted_area = area;
                    }
                }
            }
        }

        // Frame comparison: colour RGBA bytes + the viewport id buffer.
        let frame_cmp = |a: &render::RenderOutput, b: &render::RenderOutput| -> Value {
            let n = a.rgba.len().min(b.rgba.len());
            let mut max_diff = 0i32;
            let mut changed_px = 0u64;
            for px in 0..(n / 4) {
                let mut hit = false;
                for k in 0..4 {
                    let d = (a.rgba[px * 4 + k] as i32 - b.rgba[px * 4 + k] as i32).abs();
                    if d > max_diff {
                        max_diff = d;
                    }
                    if d > 0 {
                        hit = true;
                    }
                }
                if hit {
                    changed_px += 1;
                }
            }
            let total_px = (n / 4) as u64;
            let id_changed = a.ids.iter().zip(b.ids.iter()).filter(|(x, y)| x != y).count() as u64;
            json!({
                "rgba_bytes": n,
                "rgba_identical": max_diff == 0 && a.rgba.len() == b.rgba.len(),
                "max_channel_diff": max_diff,
                "changed_px": changed_px,
                "changed_pct": if total_px > 0 { (changed_px as f64) * 100.0 / (total_px as f64) } else { 0.0 },
                "id_identical": a.ids == b.ids,
                "id_changed": id_changed,
                "id_pixels": a.ids.len(),
            })
        };
        let gpu_vs_cpu = frame_cmp(&out_c, &out_g);

        // The product path: CullPath::Auto must pick GPU only at/above the
        // declared threshold and render exactly the CPU-path frame.
        let start = Instant::now();
        let (prep_a, _) = render::prepare_render_cull(&req, &scn1, &projector, &mesh, std::slice::from_ref(&ty), &[], &atlas, 1, 1, adapter, start, render::CullPath::Auto).map_err(|f| f.message())?;
        let auto_gpu_types = prep_a.gpu_types;
        let auto_draw_calls = prep_a.draw_calls;
        let out_a = prep_a.render(1, 1).map_err(|f| f.message())?;
        drop(prep_a);
        let auto_vs_cpu = frame_cmp(&out_c, &out_a);
        let expect_gpu = instances >= declared;
        let auto_uses_gpu = auto_gpu_types > 0;
        let auto_switch_ok = auto_uses_gpu == expect_gpu && gpu_types > 0 && cpu_gpu_types == 0;

        drop(out_a);
        drop(out_g);
        drop(out_c);

        let gpu_rgba_eq = gpu_vs_cpu["rgba_identical"].as_bool().unwrap_or(false);
        let gpu_id_eq = gpu_vs_cpu["id_identical"].as_bool().unwrap_or(false);
        let auto_rgba_eq = auto_vs_cpu["rgba_identical"].as_bool().unwrap_or(false);
        let auto_id_eq = auto_vs_cpu["id_identical"].as_bool().unwrap_or(false);
        let row_equal = sets_equal
            && args_counts_ok
            && gpu_rgba_eq
            && gpu_id_eq
            && auto_switch_ok
            && auto_rgba_eq
            && auto_id_eq
            && gpu_max_omitted_area < 4.0
            && max_culled_area < 4.0;
        all_equal &= row_equal;
        gpu_rows.push(json!({
            "instances": instances,
            "triangles_finest": ty.tri_total,
            "shells": shells,
            "adapter": adapter_doc,
            "camera": {
                "projection": cam_proj,
                "target_m": target,
                "yaw_deg": cam_yaw,
                "pitch_deg": cam_pitch,
                "distance_m": cam_dist,
                "ortho_height_m": cam_ortho,
                "fov_deg": cam_fov,
            },
            "cpu_path": {
                "draw_calls": cpu_draw_calls,
                "gpu_types": cpu_gpu_types,
                "visible": stats_visible(&cpu_idx),
                "culled_outside": culled_outside,
                "culled_subpixel": culled_subpixel,
                "max_culled_area_px2": rnd3(max_culled_area),
                "control_max_culled_area_px2": rnd3(ctrl.max_culled_area_px2),
                "control_flags": ctrl.max_culled_area_px2 >= 4.0,
                "omits_nothing_ge_4px2": max_culled_area < 4.0,
            },
            "gpu_path": {
                "draw_calls": gpu_draw_calls,
                "gpu_types": gpu_types,
                "args_vertex_counts_ok": args_counts_ok,
                "gpu_omitted_visible": gpu_omitted_visible,
                "gpu_max_omitted_visible_area_px2": rnd3(gpu_max_omitted_area),
                "omits_nothing_ge_4px2": gpu_max_omitted_area < 4.0 && sets_equal,
            },
            "visible_sets": {
                "all_equal": sets_equal,
                "shells": shell_docs,
            },
            "frame_gpu_vs_cpu": gpu_vs_cpu,
            "auto": {
                "gpu_types": auto_gpu_types,
                "draw_calls": auto_draw_calls,
                "uses_gpu": auto_uses_gpu,
                "expected_uses_gpu": expect_gpu,
                "switch_ok": auto_switch_ok,
                "frame_vs_cpu": auto_vs_cpu,
            },
            "row_equal": row_equal,
        }));
    }

    Ok(json!({
        "schema": "scarpa.view.bench/1",
        "mode": "gpucull",
        "instrument": {
            "method": "in-process; one CPU frustum cull (instancing::cull_type_cpu) per frame on the calling thread for the sweep; frames rendered headless through PreparedRender::render(1, 1) for the GPU rows",
            "adapter": adapter,
            "adapter_device": device_doc,
            "width": width,
            "height": height,
            "dpr": 1,
            "viewport_px": [width, height],
            "frames": frames,
            "warmup": warmup,
            "budget_ms": budget,
            "budget_note": "one 60 Hz frame = 16.7 ms",
            "host_logical_cpus": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
            "sweep_model": "instancing::cylinder_lod_type: 3 pre-tessellated shells (32/12/6 sides), radius 0.5 m, height 1 m, grid pitch 2 m",
            "sweep_camera": {
                "projection": "ortho",
                "yaw_deg": bcam.yaw_deg,
                "pitch_deg": bcam.pitch_deg,
                "distance_m": bcam.distance_m,
                "ortho_height_m": bcam.ortho_height_m,
                "fitted_to": "a 1024-box (63 m) reference grid, the same fixed camera as bench mode cull's type sweep; the type grid grows past the fixed view",
            },
        },
        "budget_ms": budget,
        "threshold_basis": "p50 of the CPU frustum-cull ms per frame over the sweep's instance counts exceeds budget_ms",
        "threshold_instances": threshold_measured,
        "largest_within_budget": largest_within,
        "declared_gpu_cull_threshold": declared,
        "declared_matches_measured": threshold_measured.map(|t| t == declared).unwrap_or(false),
        "rows": rows,
        "gpu_rows": gpu_rows,
        "all_gpu_rows_equal": all_equal,
    }))
}
