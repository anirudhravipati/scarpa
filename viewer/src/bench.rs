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
        "compare" => run_compare_bench(&spec),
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
        let (types, instanced_mask) = crate::instancing::build_inst_types(&scn1, &req);
        let mesh = render::build_mesh_masked(&scn1, &req, Some(&instanced_mask));
        let mesh_ms = build_start.elapsed().as_secs_f64() * 1000.0;
        let (prepared, load_ms) = render::prepare_render(&req, &scn1, &projector, &mesh, &types, &[], &atlas.pixels, crate::text::ATLAS_W, crate::text::ATLAS_H, adapter, start).map_err(|f| f.message())?;
        let mut times: Vec<f64> = Vec::with_capacity(frames as usize);
        let mut first_frame_ms = 0.0f64;
        for f in 0..(warmup + frames) {
            let t0 = Instant::now();
            let cmd = prepared.encode_frame(false);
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
            "first_frame_ms": rnd3(first_frame_ms),
            "model_to_first_frame_ms": rnd3(start.elapsed().as_secs_f64() * 1000.0),
        }));
    }
    Ok(json!({
        "schema": "scarpa.view.bench/1",
        "mode": "frame",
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
struct PickRing {
    bufs: Vec<wgpu::Buffer>,
    bpr: u32,
    w: u32,
    h: u32,
    px: u32,
    py: u32,
    tx: std::sync::mpsc::Sender<usize>,
    rx: std::sync::mpsc::Receiver<usize>,
    /// Per slot: (request instant, request frame) while its map is in flight.
    pending: Vec<Option<(Instant, u32)>>,
    resolved: u64,
    picks_nonzero: u64,
    last_pick: u32,
    latencies: Vec<f64>,
    wait_frames: Vec<u32>,
    sync_waits: u64,
}

impl PickRing {
    fn new(device: &wgpu::Device, w: u32, h: u32, slots: usize, px: u32, py: u32) -> PickRing {
        let bpr = ((w * 4 + 255) / 256) * 256;
        let mut bufs = Vec::with_capacity(slots);
        for i in 0..slots {
            bufs.push(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("pick-ring-{i}")),
                size: (bpr as u64) * (h as u64),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }));
        }
        let (tx, rx) = std::sync::mpsc::channel::<usize>();
        PickRing {
            bufs,
            bpr,
            w,
            h,
            px: px.min(w.saturating_sub(1)),
            py: py.min(h.saturating_sub(1)),
            tx,
            rx,
            pending: vec![None; slots],
            resolved: 0,
            picks_nonzero: 0,
            last_pick: 0,
            latencies: Vec::new(),
            wait_frames: Vec::new(),
            sync_waits: 0,
        }
    }

    fn in_flight(&self, slot: usize) -> bool {
        self.pending[slot].is_some()
    }

    fn copy_into(&self, encoder: &mut wgpu::CommandEncoder, id_tex: &wgpu::Texture, slot: usize) {
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: id_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &self.bufs[slot], layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.bpr), rows_per_image: Some(self.h) } },
            wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
        );
    }

    /// Register the map for the copy that was just submitted. Never waits.
    fn map(&mut self, slot: usize, frame: u32) {
        self.pending[slot] = Some((Instant::now(), frame));
        let tx = self.tx.clone();
        let slice = self.bufs[slot].slice(..);
        slice.map_async(wgpu::MapMode::Read, move |r| {
            if r.is_ok() {
                let _ = tx.send(slot);
            }
        });
    }

    /// Read every completed slot: copy the picked pixel out, unmap the slot and
    /// record the latency. Answers read during warm-up are dropped.
    fn drain(&mut self, now_frame: u32, warmup: u32) {
        while let Ok(done) = self.rx.try_recv() {
            let Some((t_req, f_req)) = self.pending[done].take() else { continue };
            let value = {
                let slice = self.bufs[done].slice(..);
                match slice.get_mapped_range() {
                    Ok(data) => {
                        let off = self.py as usize * self.bpr as usize + self.px as usize * 4;
                        u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
                    }
                    Err(_) => 0,
                }
            };
            self.bufs[done].unmap();
            self.last_pick = value;
            if now_frame >= warmup {
                self.resolved += 1;
                if value != 0 {
                    self.picks_nonzero += 1;
                }
                self.latencies.push((Instant::now() - t_req).as_secs_f64() * 1000.0);
                self.wait_frames.push(now_frame.saturating_sub(f_req));
            }
        }
    }
}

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
    let mut ring = PickRing::new(&prepared.device, w, h, SLOTS, w / 2, h / 2);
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
        let cmd = prepared.encode_frame(false);
        let mut enc = prepared.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pick-copy") });
        ring.copy_into(&mut enc, &prepared.id_tex, slot);
        let copy = enc.finish();
        let submitted = prepared.queue.submit([cmd, copy]);
        ring.map(slot, f);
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
    let last_pick = ring.last_pick;
    let sync_waits = ring.sync_waits;
    let latencies = ring.latencies.clone();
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
