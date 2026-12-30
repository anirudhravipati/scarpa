//! The wgpu renderer: DX12 adapter selection, offscreen colour + id-buffer
//! rendering, readback. Flat material colours, depth buffer, semantic feature
//! edges (hard outline always on front-facing faces; smooth seams only when
//! the neighbour faces away), hover/selected/clip indicators, chrome overlay.

use crate::camera::Projector;
use crate::instancing::{cull_type_cpu, Culler, Inst, InstType};
use crate::request::Request;
use crate::scn1::{face_group_name, is_cut_role, Scn1};
use crate::text::{hex_f32, UiVertex};
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;
use std::time::Instant;

pub const EDGE_INK: [u8; 4] = [0x20, 0x26, 0x2C, 255];
pub const HOVER_COLOUR: [u8; 4] = [0x2F, 0x7F, 0xD1, 255];
pub const SELECTED_COLOUR: [u8; 4] = [0x8E, 0x2A, 0x1E, 255];
pub const CLIP_COLOUR: [u8; 4] = [0x7C, 0x3A, 0xED, 255];

pub const SHADER: &str = r#"
struct Globals {
    view_proj: mat4x4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    eye: vec4<f32>,
    origin: vec4<f32>,
    cam_target: vec4<f32>,
    params: vec4<f32>,
    screen: vec4<f32>,
    target_size: vec4<f32>,
    vp_origin: vec4<f32>,
};
@group(0) @binding(0) var<uniform> G: Globals;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

fn to_eye_at(world: vec3<f32>) -> vec3<f32> {
    if (G.params.w > 0.5) {
        return normalize(G.eye.xyz - world);
    }
    return -G.forward.xyz;
}

fn depth_of_t(t: f32) -> f32 {
    if (G.params.w > 0.5) {
        let tt = max(t, G.params.y * 0.5);
        return G.params.z * (tt - G.params.y) / ((G.params.z - G.params.y) * tt);
    }
    return (t - G.params.y) / (G.params.z - G.params.y);
}

// RQ-171 exact world reconstruction. A type template stores each vertex
// offset from the exemplar origin as a double-float (hi + lo, 48 bits), and
// every instance stores its origin the same way. The double-double sum below
// rounds to f32 once and reproduces the merged-mesh vertex position bit for
// bit (fl32(rel_m) for the item's own vertex), so an instanced draw
// rasterises to the same pixels as the same triangle in the merged buffer.
fn two_sum(a: f32, b: f32) -> vec2<f32> {
    let s = a + b;
    let bb = s - a;
    let e = (a - (s - bb)) + (b - bb);
    return vec2<f32>(s, e);
}

fn dd_add(hi: f32, lo: f32, ohi: f32, olo: f32) -> f32 {
    let p = two_sum(hi, ohi);
    let q = two_sum(lo, olo);
    let r = two_sum(p.x, q.x);
    return r.x + (r.y + (p.y + q.y));
}

fn dd_vec(hi: vec3<f32>, lo: vec3<f32>, ohi: vec3<f32>, olo: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dd_add(hi.x, lo.x, ohi.x, olo.x), dd_add(hi.y, lo.y, ohi.y, olo.y), dd_add(hi.z, lo.z, ohi.z, olo.z));
}

struct TriOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) world: vec3<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) @interpolate(flat) item: u32,
};

fn tri_vertex(p: vec3<f32>, n: vec3<f32>, c: vec4<f32>, item: u32) -> TriOut {
    var o: TriOut;
    o.pos = G.view_proj * vec4<f32>(p, 1.0);
    o.normal = n;
    o.world = p + G.origin.xyz;
    o.colour = c;
    o.item = item;
    return o;
}

@vertex fn vs_tri(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) c: vec4<f32>, @location(3) item: u32) -> TriOut {
    return tri_vertex(p, n, c, item);
}

// RQ-171 instanced triangle: the type geometry is per vertex (locations 0-3),
// the instance origin and item index come from the instance-rate buffer
// (locations 4-5).
@vertex fn vs_tri_inst(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) c: vec4<f32>, @location(3) item: u32, @location(6) p_lo: vec3<f32>, @location(4) origin: vec3<f32>, @location(5) inst_item: u32, @location(7) origin_lo: vec3<f32>) -> TriOut {
    return tri_vertex(dd_vec(p, p_lo, origin, origin_lo), n, c, inst_item);
}

@fragment fn fs_tri(i: TriOut) -> @location(0) vec4<f32> {
    if (dot(normalize(i.normal), to_eye_at(i.world)) <= 0.0) { discard; }
    return vec4<f32>(i.colour.rgb, 1.0);
}

@fragment fn fs_tint(i: TriOut) -> @location(0) vec4<f32> {
    if (dot(normalize(i.normal), to_eye_at(i.world)) <= 0.0) { discard; }
    return i.colour;
}

@fragment fn fs_id(i: TriOut) -> @location(0) u32 {
    if (dot(normalize(i.normal), to_eye_at(i.world)) <= 0.0) { discard; }
    return i.item + 1u;
}

struct EdgeOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) world: vec3<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) seam: vec3<f32>,
    @location(4) @interpolate(flat) kind: u32,
    @location(5) @interpolate(flat) pattern: u32,
    @location(6) @interpolate(flat) seg_a: vec2<f32>,
    @location(7) @interpolate(flat) seg_b: vec2<f32>,
    @location(8) @interpolate(flat) half_px: f32,
};

fn edge_vertex(vi: u32, a: vec3<f32>, b: vec3<f32>, normal: vec3<f32>, seam: vec3<f32>, colour: vec4<f32>, width_px: f32, item: u32, flags: u32) -> EdgeOut {
    var along_arr = array<f32, 6>(0.0, 1.0, 1.0, 0.0, 1.0, 0.0);
    var side_arr = array<f32, 6>(1.0, 1.0, -1.0, 1.0, -1.0, -1.0);
    let along = along_arr[vi];
    let side = side_arr[vi];
    let ca = G.view_proj * vec4<f32>(a, 1.0);
    let cb = G.view_proj * vec4<f32>(b, 1.0);
    let wa = max(ca.w, 0.0001);
    let wb = max(cb.w, 0.0001);
    let ndc_a = ca.xy / wa;
    let ndc_b = cb.xy / wb;
    let W = G.screen.x;
    let H = G.screen.y;
    let pa = vec2<f32>((ndc_a.x * 0.5 + 0.5) * W, (0.5 - ndc_a.y * 0.5) * H);
    let pb = vec2<f32>((ndc_b.x * 0.5 + 0.5) * W, (0.5 - ndc_b.y * 0.5) * H);
    var dir = pb - pa;
    let len = length(dir);
    if (len < 0.0001) { dir = vec2<f32>(1.0, 0.0); } else { dir = dir / len; }
    let perp = vec2<f32>(-dir.y, dir.x);
    // The quad is widened by 1 device px on each side so the pixel-square
    // box filter has geometry to land on: a thin stroke (0.9 px) whose quad
    // were exactly its width would only cover pixels whose CENTRES lie inside
    // it, which reads as a dotted line on diagonals. The fragment shader
    // computes the true distance to the centre segment for the coverage.
    let quad_half = width_px * 0.5 + 1.0;
    // Extend the quad by quad_half past BOTH endpoints along the segment so
    // the rounded caps of the analytic coverage (distance to the clamped
    // segment, radius half_px + 0.5) have geometry to land on — otherwise up
    // to half_px + 0.5 of each end cap is clipped by the quad boundary.
    let ext = select(quad_half / max(len, 0.0001), 0.0, len < 0.0001);
    let al = mix(0.0 - ext, 1.0 + ext, along);
    let p = mix(pa, pb, al) + perp * side * quad_half;
    let out_ndc = vec2<f32>(p.x / W * 2.0 - 1.0, 1.0 - p.y / H * 2.0);
    let wa_world = a + G.origin.xyz;
    let wb_world = b + G.origin.xyz;
    let ta = dot(G.forward.xyz, wa_world - G.cam_target.xyz) + G.params.x;
    let tb = dot(G.forward.xyz, wb_world - G.cam_target.xyz) + G.params.x;
    let bias = select(G.screen.z, G.screen.z * 3.0, (flags & 4u) != 0u);
    let za = depth_of_t(ta - bias);
    let zb = depth_of_t(tb - bias);
    let w = mix(wa, wb, al);
    // Depth (and world) are clamped to the segment endpoints: the extended
    // caps past each end must carry the endpoint's depth so two edges meeting
    // at a vertex overlap at EXACTLY the same depth (equal-depth Less -> the
    // first drawn wins, identical on WARP and the GPU); extrapolated depths
    // would differ between the two caps and flip the blend per adapter.
    let alc = clamp(al, 0.0, 1.0);
    let z = mix(za, zb, alc);
    var o: EdgeOut;
    o.pos = vec4<f32>(out_ndc.x * w, out_ndc.y * w, z * w, w);
    o.normal = normal;
    o.world = mix(wa_world, wb_world, alc);
    o.colour = colour;
    o.seam = seam;
    o.kind = flags & 1u;
    o.pattern = (flags >> 1u) & 1u;
    o.seg_a = pa;
    o.seg_b = pb;
    o.half_px = width_px * 0.5;
    return o;
}

@vertex fn vs_edge(@builtin(vertex_index) vi: u32,
    @location(0) a: vec3<f32>, @location(1) b: vec3<f32>, @location(2) normal: vec3<f32>, @location(3) seam: vec3<f32>,
    @location(4) colour: vec4<f32>, @location(5) width_px: f32, @location(6) item: u32, @location(7) flags: u32) -> EdgeOut {
    return edge_vertex(vi, a, b, normal, seam, colour, width_px, item, flags);
}

// RQ-171 instanced edge: the edge template comes from the storage buffer (one
// array of templates per shell), the object instance from the instance-rate
// vertex buffer (locations 4-5). Vertex index k*6+corner walks template k.
struct EdgeTpl {
    a: vec4<f32>,
    b: vec4<f32>,
    a_lo: vec4<f32>,
    b_lo: vec4<f32>,
    normal: vec4<f32>,
    seam: vec4<f32>,
    colour: vec4<f32>,
    width_px: f32,
    item: u32,
    flags: u32,
    pad: u32,
};
@group(1) @binding(3) var<storage, read> edge_tpl: array<EdgeTpl>;

@vertex fn vs_edge_inst(@builtin(vertex_index) vi: u32, @location(4) origin: vec3<f32>, @location(5) inst_item: u32, @location(7) origin_lo: vec3<f32>) -> EdgeOut {
    let k = vi / 6u;
    let corner = vi % 6u;
    let t = edge_tpl[k];
    let a = dd_vec(t.a.xyz, t.a_lo.xyz, origin, origin_lo);
    let b = dd_vec(t.b.xyz, t.b_lo.xyz, origin, origin_lo);
    return edge_vertex(corner, a, b, t.normal.xyz, t.seam.xyz, t.colour, t.width_px, inst_item, t.flags);
}

// RQ-171 GPU cull path (types above the measured CPU-cull threshold): the
// compute shader compacts the visible instance indices per shell into `vis_g`
// and writes the indirect draw arguments; these vertex shaders read the
// object instance through that indirection (inst_g[vis_g[instance_index]]).
struct InstG {
    origin: vec3<f32>,
    item: u32,
    origin_lo: vec3<f32>,
    pad: u32,
};
@group(1) @binding(0) var<storage, read> inst_g: array<InstG>;
@group(1) @binding(1) var<storage, read> vis_g: array<u32>;
@group(1) @binding(2) var<storage, read> edge_tpl_g: array<EdgeTpl>;

@vertex fn vs_tri_inst_gpu(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) c: vec4<f32>, @location(3) item: u32, @location(6) p_lo: vec3<f32>, @builtin(instance_index) ii: u32) -> TriOut {
    let inst = inst_g[vis_g[ii]];
    return tri_vertex(dd_vec(p, p_lo, inst.origin, inst.origin_lo), n, c, inst.item);
}

@vertex fn vs_edge_inst_gpu(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> EdgeOut {
    let inst = inst_g[vis_g[ii]];
    let k = vi / 6u;
    let corner = vi % 6u;
    let t = edge_tpl_g[k];
    let a = dd_vec(t.a.xyz, t.a_lo.xyz, inst.origin, inst.origin_lo);
    let b = dd_vec(t.b.xyz, t.b_lo.xyz, inst.origin, inst.origin_lo);
    return edge_vertex(corner, a, b, t.normal.xyz, t.seam.xyz, t.colour, t.width_px, inst.item, t.flags);
}

@fragment fn fs_edge(i: EdgeOut) -> @location(0) vec4<f32> {
    let to_eye = to_eye_at(i.world);
    if (dot(normalize(i.normal), to_eye) <= 0.0) { discard; }
    if (i.kind == 1u) {
        if (dot(i.seam, i.seam) < 0.5) { discard; }
        if (dot(normalize(i.seam), -to_eye) < 0.0) { discard; }
    }
    if (i.pattern == 1u) {
        let phase = (i.pos.x + i.pos.y) / 10.0;
        if ((i32(floor(phase)) & 1) == 0) { discard; }
    }
    // Analytic box-filter coverage across the stroke: distance from the pixel
    // centre (the framebuffer position) to the stroke's centre segment, in
    // device px; a 1 px box around the pixel gives coverage = half + 0.5 - d.
    // Exact for ortho and perspective alike; deterministic; no MSAA, no
    // temporal accumulation.
    // i.pos.xy is framebuffer-space (viewport origin offset); seg_a/seg_b are
    // viewport-local device px — shift back to the viewport space.
    let q = i.pos.xy - G.vp_origin.xy;
    let ab = i.seg_b - i.seg_a;
    let t = clamp(dot(q - i.seg_a, ab) / max(dot(ab, ab), 0.0001), 0.0, 1.0);
    let d = length(q - (i.seg_a + ab * t));
    let cov = clamp(i.half_px + 0.5 - d, 0.0, 1.0);
    if (cov <= 0.0) { discard; }
    return vec4<f32>(i.colour.rgb, cov);
}

struct UiOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) colour: vec4<f32>,
};

@vertex fn vs_ui(@location(0) p: vec2<f32>, @location(1) uv: vec2<f32>, @location(2) c: vec4<f32>) -> UiOut {
    var o: UiOut;
    o.pos = vec4<f32>(p.x / G.target_size.x * 2.0 - 1.0, 1.0 - p.y / G.target_size.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    o.colour = c;
    return o;
}

@fragment fn fs_ui(i: UiOut) -> @location(0) vec4<f32> {
    let cov = textureSample(atlas, atlas_sampler, i.uv).r;
    return vec4<f32>(i.colour.rgb, i.colour.a * cov);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Globals {
    pub view_proj: [[f32; 4]; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub forward: [f32; 4],
    pub eye: [f32; 4],
    pub origin: [f32; 4],
    pub target: [f32; 4],
    pub params: [f32; 4],
    pub screen: [f32; 4],
    pub target_size: [f32; 4],
    pub vp_origin: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TriVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub colour: [f32; 4],
    pub item: u32,
    pub pad: u32,
    /// RQ-171: low part of a type template's local position (double-float
    /// with `pos`); zero for merged-mesh vertices, which are absolute.
    pub pos_lo: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct EdgeInst {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub normal: [f32; 3],
    pub seam: [f32; 3],
    pub colour: [f32; 4],
    pub width_px: f32,
    pub item: u32,
    pub flags: u32,
    pub pad: u32,
}

pub struct MeshData {
    pub tri_verts: Vec<TriVertex>,
    pub tint_sel: Vec<TriVertex>,
    pub tint_hov: Vec<TriVertex>,
    pub edge_base: Vec<EdgeInst>,
    pub edge_sel: Vec<EdgeInst>,
    pub edge_hov: Vec<EdgeInst>,
    pub triangles: usize,
    /// RQ-171: true when `edge_base` holds every item's edges (in item
    /// order), so the instanced shells build no edge resources of their own
    /// (see `PreparedRender::merged_edges_cover`). False only for a synthetic
    /// mesh that has no edges at all (the scale bench), whose instances are
    /// therefore drawn with their instanced edge templates.
    pub edges_all_items: bool,
}

fn unit3(m: [i64; 3]) -> [f32; 3] {
    let v = [m[0] as f64 / 1000.0, m[1] as f64 / 1000.0, m[2] as f64 / 1000.0];
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    [(v[0] / l) as f32, (v[1] / l) as f32, (v[2] / l) as f32]
}

/// Lineweight hierarchy by drawn role (the diagnostic convention, logical px
/// at DPR 1): cut poche / section bands 1.2, surface faces 0.9, BeyondCut 0.5.
pub fn role_weight_px(role: u8, face_group: u8, cut_active: bool) -> f32 {
    if role == 4 {
        0.5
    } else if cut_active && (is_cut_role(role) || face_group == 2) {
        1.2
    } else {
        0.9
    }
}

/// Build the vertex data from SCN1 and the state (hover pick, selected ids,
/// clip active). Hover/selected items get a fill tint and an outline overlay.
pub fn build_mesh(scn1: &Scn1, req: &Request) -> MeshData {
    build_mesh_masked(scn1, req, None)
}

/// RQ-171: `skip` marks items whose triangles the instanced path draws, so
/// their triangles leave the merged mesh; every other item is built exactly
/// as before. Edges are never skipped: they stay in the merged buffer for
/// every item in item order, which is the order the pre-instancing reference
/// drew them in, so coincident edges blend exactly as the reference does.
pub fn build_mesh_masked(scn1: &Scn1, req: &Request, skip: Option<&[bool]>) -> MeshData {
    let dpr = req.dpr as f32;
    let cut_active = req.scene.cut_active;
    let hover_id: Option<&str> = req.hover.as_ref().map(|h| h.item_id.as_str());
    let selected: Vec<&str> = req.state.selected.iter().map(|s| s.as_str()).collect();
    let hover_rgb = [HOVER_COLOUR[0] as f32 / 255.0, HOVER_COLOUR[1] as f32 / 255.0, HOVER_COLOUR[2] as f32 / 255.0, 0.30];
    let sel_rgb = [SELECTED_COLOUR[0] as f32 / 255.0, SELECTED_COLOUR[1] as f32 / 255.0, SELECTED_COLOUR[2] as f32 / 255.0, 0.30];
    let item_normals: Vec<[f32; 3]> = scn1.items.iter().map(|it| unit3(it.normal_milli)).collect();
    let mut mesh = MeshData {
        tri_verts: Vec::with_capacity(scn1.triangles.len() * 3),
        tint_sel: Vec::new(),
        tint_hov: Vec::new(),
        edge_base: Vec::with_capacity(scn1.edges.len()),
        edge_sel: Vec::new(),
        edge_hov: Vec::new(),
        triangles: scn1.triangles.len(),
        edges_all_items: true,
    };
    for t in &scn1.triangles {
        if skip.map(|m| m[t.item as usize]).unwrap_or(false) {
            continue;
        }
        let it = &scn1.items[t.item as usize];
        let n = item_normals[t.item as usize];
        let col = [it.colour[0] as f32 / 255.0, it.colour[1] as f32 / 255.0, it.colour[2] as f32 / 255.0, 1.0];
        let is_sel = selected.iter().any(|s| *s == it.item_id);
        let is_hov = hover_id.map(|h| h == it.item_id).unwrap_or(false);
        for k in 0..3 {
            let p = scn1.rel_m[t.v[k] as usize];
            let v = TriVertex { pos: [p[0] as f32, p[1] as f32, p[2] as f32], normal: n, colour: col, item: t.item, pad: 0, pos_lo: [0.0, 0.0, 0.0] };
            mesh.tri_verts.push(v);
            if is_sel {
                mesh.tint_sel.push(TriVertex { colour: sel_rgb, ..v });
            }
            if is_hov {
                mesh.tint_hov.push(TriVertex { colour: hover_rgb, ..v });
            }
        }
    }
    let edge_for = |e: &crate::scn1::Edge, colour: [f32; 4], width_logical: f32, flags: u32| -> EdgeInst {
        let pa = scn1.rel_m[e.a as usize];
        let pb = scn1.rel_m[e.b as usize];
        EdgeInst {
            a: [pa[0] as f32, pa[1] as f32, pa[2] as f32],
            b: [pb[0] as f32, pb[1] as f32, pb[2] as f32],
            normal: item_normals[e.item as usize],
            seam: unit3(e.seam_milli),
            colour,
            width_px: width_logical * dpr,
            item: e.item,
            flags,
            pad: 0,
        }
    };
    for e in &scn1.edges {
        let it = &scn1.items[e.item as usize];
        let is_sel = selected.iter().any(|s| *s == it.item_id);
        let is_hov = hover_id.map(|h| h == it.item_id).unwrap_or(false);
        let w = role_weight_px(it.role, it.face_group, cut_active);
        let clip_item = cut_active && it.face_group == 2 && is_cut_role(it.role);
        let base_colour = if clip_item { CLIP_COLOUR } else { EDGE_INK };
        let smooth = if e.kind == 1 { 1u32 } else { 0u32 };
        mesh.edge_base.push(edge_for(e, hex_f32(base_colour, 1.0), w, smooth));
        if is_sel {
            mesh.edge_sel.push(edge_for(e, hex_f32(SELECTED_COLOUR, 1.0), 3.0, smooth | 4));
        }
        if is_hov {
            mesh.edge_hov.push(edge_for(e, hex_f32(HOVER_COLOUR, 1.0), 2.0, smooth | 2 | 4));
        }
    }
    mesh
}

pub fn adapter_kind_name(dt: wgpu::DeviceType) -> &'static str {
    match dt {
        wgpu::DeviceType::Cpu => "cpu",
        _ => "gpu",
    }
}

pub fn device_type_name(dt: wgpu::DeviceType) -> &'static str {
    match dt {
        wgpu::DeviceType::DiscreteGpu => "discrete_gpu",
        wgpu::DeviceType::IntegratedGpu => "integrated_gpu",
        wgpu::DeviceType::VirtualGpu => "virtual_gpu",
        wgpu::DeviceType::Cpu => "cpu",
        wgpu::DeviceType::Other => "other",
    }
}

pub fn backend_name(b: wgpu::Backend) -> &'static str {
    match b {
        wgpu::Backend::Dx12 => "dx12",
        wgpu::Backend::Vulkan => "vulkan",
        wgpu::Backend::Metal => "metal",
        wgpu::Backend::Gl => "gl",
        wgpu::Backend::BrowserWebGpu => "webgpu",
        _ => "other",
    }
}

/// One wgpu Instance with DX12 enabled. `display` is the platform display
/// handle a window surface is created against: wgpu 31 refuses to create a
/// surface when neither the instance nor the surface target carries one
/// (`CreateSurfaceError::MissingDisplayHandle`), so the window path passes
/// the winit event loop's `OwnedDisplayHandle` here. The headless capture,
/// scripted and bench paths pass `None` and never create a surface.
fn new_instance(display: Option<Box<dyn wgpu::wgt::WgpuHasDisplayHandle>>) -> wgpu::Instance {
    let descriptor = match display {
        Some(handle) => wgpu::InstanceDescriptor::new_with_display_handle(handle),
        None => wgpu::InstanceDescriptor::new_without_display_handle(),
    };
    wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::DX12, ..descriptor })
}

/// `--adapter-probe`: print every DX12 adapter (name, backend, device type)
/// and return 0.
pub fn probe_adapters() -> i32 {
    let instance = new_instance(None);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
    println!("adapter-probe: {} DX12 adapter(s)", adapters.len());
    for (i, a) in adapters.iter().enumerate() {
        let info = a.get_info();
        println!(
            "adapter[{}]: name=\"{}\" | backend={} | device_type={} | kind={} | driver=\"{}\" | vendor=0x{:x} device=0x{:x}",
            i,
            info.name,
            backend_name(info.backend),
            device_type_name(info.device_type),
            adapter_kind_name(info.device_type),
            info.driver,
            info.vendor,
            info.device
        );
    }
    if adapters.is_empty() {
        return 1;
    }
    0
}

pub enum RenderFailure {
    AdapterUnavailable(String),
    Failed(String),
}

impl RenderFailure {
    pub fn message(&self) -> String {
        match self {
            RenderFailure::AdapterUnavailable(kind) => format!("adapter {kind} unavailable"),
            RenderFailure::Failed(reason) => reason.clone(),
        }
    }
}

pub struct RenderOutput {
    pub adapter_kind: String,
    pub adapter_name: String,
    pub adapter_backend: String,
    pub adapter_driver: String,
    pub width_px: u32,
    pub height_px: u32,
    pub rgba: Vec<u8>,
    pub id_w: u32,
    pub id_h: u32,
    pub ids: Vec<u32>,
    pub frame_times_ms: Vec<f64>,
    pub load_to_first_frame_ms: f64,
    pub draw_calls: u64,
}

pub fn pick_adapter(instance: &wgpu::Instance, want: &str) -> Result<(), ()> {
    let _ = (instance, want);
    Ok(())
}

/// Render + compute pipelines for one colour target format. Built once per
/// device (`GpuContext`) and shared by every frame of a window session; the
/// capture path builds one context per capture. `Rgba8Unorm` is the capture
/// and offscreen format; a swapchain uses `Rgba8Unorm` when its capabilities
/// list it, else the format the context was built for.
pub struct Pipelines {
    tri_colour: wgpu::RenderPipeline,
    tri_id: wgpu::RenderPipeline,
    tint: wgpu::RenderPipeline,
    edge: wgpu::RenderPipeline,
    ui: wgpu::RenderPipeline,
    tri_inst_colour: wgpu::RenderPipeline,
    tri_inst_id: wgpu::RenderPipeline,
    edge_inst: wgpu::RenderPipeline,
    // RQ-171 GPU cull path pipelines (compact + indirect).
    tri_inst_gpu_colour: wgpu::RenderPipeline,
    tri_inst_gpu_id: wgpu::RenderPipeline,
    edge_inst_gpu: wgpu::RenderPipeline,
    cull_classify: wgpu::ComputePipeline,
    cull_scan: wgpu::ComputePipeline,
    cull_scatter: wgpu::ComputePipeline,
    cull_finish: wgpu::ComputePipeline,
    globals_layout: wgpu::BindGroupLayout,
    ui_layout: wgpu::BindGroupLayout,
    inst_layout: wgpu::BindGroupLayout,
    gpu_inst_layout: wgpu::BindGroupLayout,
    cull_layout: wgpu::BindGroupLayout,
}

const TRI_ATTRS: [wgpu::VertexAttribute; 4] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 24, shader_location: 2 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 40, shader_location: 3 },
];
const EDGE_ATTRS: [wgpu::VertexAttribute; 8] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 24, shader_location: 2 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 36, shader_location: 3 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 4 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 64, shader_location: 5 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 68, shader_location: 6 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 72, shader_location: 7 },
];
/// RQ-171: type-template triangles also carry the low part of the local
/// position at location 6 (the merged pipelines above never read it).
const TRI_TPL_ATTRS: [wgpu::VertexAttribute; 5] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 24, shader_location: 2 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 40, shader_location: 3 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 48, shader_location: 6 },
];
const INST_ATTRS: [wgpu::VertexAttribute; 3] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 4 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 12, shader_location: 5 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 16, shader_location: 7 },
];
const UI_ATTRS: [wgpu::VertexAttribute; 3] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 8, shader_location: 1 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 2 },
];

fn build_pipelines(device: &wgpu::Device, shader: &wgpu::ShaderModule, cull_shader: &wgpu::ShaderModule, format: wgpu::TextureFormat) -> Pipelines {
    let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("globals-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let ui_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ui-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                count: None,
            },
        ],
    });
    let inst_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("inst-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    // RQ-171 GPU cull path: group(1) carries the instance storage buffer (0),
    // the compacted visible-instance index list of one shell (1) and that
    // shell's edge templates (2) — all read-only storage.
    let gpu_inst_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("gpu-inst-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
        ],
    });
    let cull_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cull-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 6,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 8,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
        ],
    });
    let gpu_inst_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("gpu-inst-pl"),
        bind_group_layouts: &[Some(&globals_layout), Some(&gpu_inst_layout)],
        immediate_size: 0,
    });
    let cull_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("cull-pl"),
        bind_group_layouts: &[Some(&cull_layout)],
        immediate_size: 0,
    });
    let globals_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("globals-pl"),
        bind_group_layouts: &[Some(&globals_layout)],
        immediate_size: 0,
    });
    let inst_pl_tri = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("inst-pl-tri"),
        bind_group_layouts: &[Some(&globals_layout)],
        immediate_size: 0,
    });
    let inst_pl_edge = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("inst-pl-edge"),
        bind_group_layouts: &[Some(&globals_layout), Some(&inst_layout)],
        immediate_size: 0,
    });
    let ui_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ui-pl"),
        bind_group_layouts: &[Some(&globals_layout), Some(&ui_layout)],
        immediate_size: 0,
    });
    let tri_layout = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<TriVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &TRI_ATTRS };
    let edge_layout = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<EdgeInst>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &EDGE_ATTRS };
    let ui_layout_vb = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<UiVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &UI_ATTRS };
    let inst_vb = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Inst>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &INST_ATTRS };
    let depth = |write: bool, compare: wgpu::CompareFunction| wgpu::DepthStencilState {
        format: wgpu::TextureFormat::Depth32Float,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    };
    let pipeline = |label: &str, layout: &wgpu::PipelineLayout, vbufs: &[Option<wgpu::VertexBufferLayout>], vs: &str, fs: &str, target: wgpu::TextureFormat, blend: Option<wgpu::BlendState>, depth_stencil: Option<wgpu::DepthStencilState>| -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState { module: shader, entry_point: Some(vs), compilation_options: wgpu::PipelineCompilationOptions::default(), buffers: vbufs },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, strip_index_format: None, front_face: wgpu::FrontFace::Ccw, cull_mode: None, unclipped_depth: false, polygon_mode: wgpu::PolygonMode::Fill, conservative: false },
            depth_stencil,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fs),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState { format: target, blend, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let tri_tpl_layout = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<TriVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &TRI_TPL_ATTRS };
    let tri_buf = [Some(tri_layout)];
    let edge_buf = [Some(edge_layout)];
    let ui_buf = [Some(ui_layout_vb)];
    let tri_inst_buf = [Some(tri_tpl_layout.clone()), Some(inst_vb.clone())];
    let edge_inst_buf = [Some(inst_vb)];
    let tri_gpu_buf = [Some(tri_tpl_layout)];
    let compute = |label: &str, entry: &str| -> wgpu::ComputePipeline {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: Some(&cull_pl),
            module: cull_shader,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    };
    Pipelines {
        tri_inst_colour: pipeline("tri-inst-colour", &inst_pl_tri, &tri_inst_buf, "vs_tri_inst", "fs_tri", format, None, Some(depth(true, wgpu::CompareFunction::Less))),
        tri_inst_id: pipeline("tri-inst-id", &inst_pl_tri, &tri_inst_buf, "vs_tri_inst", "fs_id", wgpu::TextureFormat::R32Uint, None, Some(depth(true, wgpu::CompareFunction::Less))),
        edge_inst: pipeline("edge-inst", &inst_pl_edge, &edge_inst_buf, "vs_edge_inst", "fs_edge", format, Some(wgpu::BlendState::ALPHA_BLENDING), Some(depth(true, wgpu::CompareFunction::Less))),
        tri_inst_gpu_colour: pipeline("tri-inst-gpu-colour", &gpu_inst_pl, &tri_gpu_buf, "vs_tri_inst_gpu", "fs_tri", format, None, Some(depth(true, wgpu::CompareFunction::Less))),
        tri_inst_gpu_id: pipeline("tri-inst-gpu-id", &gpu_inst_pl, &tri_gpu_buf, "vs_tri_inst_gpu", "fs_id", wgpu::TextureFormat::R32Uint, None, Some(depth(true, wgpu::CompareFunction::Less))),
        edge_inst_gpu: pipeline("edge-inst-gpu", &gpu_inst_pl, &[], "vs_edge_inst_gpu", "fs_edge", format, Some(wgpu::BlendState::ALPHA_BLENDING), Some(depth(true, wgpu::CompareFunction::Less))),
        cull_classify: compute("cull-classify", "cs_classify"),
        cull_scan: compute("cull-scan", "cs_scan"),
        cull_scatter: compute("cull-scatter", "cs_scatter"),
        cull_finish: compute("cull-finish", "cs_finish"),
        gpu_inst_layout,
        cull_layout,
        inst_layout,
        tri_colour: pipeline("tri-colour", &globals_pl, &tri_buf, "vs_tri", "fs_tri", format, None, Some(depth(true, wgpu::CompareFunction::Less))),
        tri_id: pipeline("tri-id", &globals_pl, &tri_buf, "vs_tri", "fs_id", wgpu::TextureFormat::R32Uint, None, Some(depth(true, wgpu::CompareFunction::Less))),
        tint: pipeline("tri-tint", &globals_pl, &tri_buf, "vs_tri", "fs_tint", format, Some(wgpu::BlendState::ALPHA_BLENDING), Some(depth(false, wgpu::CompareFunction::LessEqual))),
        edge: pipeline("edge", &globals_pl, &edge_buf, "vs_edge", "fs_edge", format, Some(wgpu::BlendState::ALPHA_BLENDING), Some(depth(true, wgpu::CompareFunction::Less))),
        ui: pipeline("ui", &ui_pl, &ui_buf, "vs_ui", "fs_ui", format, Some(wgpu::BlendState::ALPHA_BLENDING), None),
        globals_layout,
        ui_layout,
    }
}

/// One (type, LOD shell) drawn instanced: the shell's geometry once, the
/// visible instances as a per-instance vertex buffer (RQ-171).
pub struct InstShellDraw {
    pub tri: Option<(wgpu::Buffer, u32)>,
    /// Edge template + draw range + bind group; always `None` when the merged
    /// edge buffer covers every item (see `PreparedRender::merged_edges_cover`).
    pub edge: Option<(wgpu::Buffer, u32, wgpu::BindGroup)>,
    pub inst: Option<(wgpu::Buffer, u32)>,
    pub visible_count: u32,
}

/// One LOD shell of a type whose cull runs on the GPU: the shell geometry,
/// the compacted visible-instance list the compute shader fills, and the
/// group(1) bind group that exposes the instance storage buffer, that list
/// and the shell's edge templates to the vertex shaders.
pub struct InstGpuShell {
    pub tri: Option<(wgpu::Buffer, u32)>,
    pub edge: Option<(wgpu::Buffer, u32)>,
    pub vis: wgpu::Buffer,
    pub bg: wgpu::BindGroup,
}

/// One instanced type whose frustum cull, compaction and indirect arguments
/// run in the compute shader (RQ-171: a type at or above the measured
/// `instancing::GPU_CULL_THRESHOLD` instances).
pub struct InstGpuType {
    pub insts: wgpu::Buffer,
    pub n: u32,
    pub shells: Vec<InstGpuShell>,
    /// 3 shells x [tri record, edge record] x 4 u32 indirect words (96 bytes).
    pub args: wgpu::Buffer,
    pub tmp: wgpu::Buffer,
    /// Per-workgroup per-shell visible counts (4 u32 per workgroup).
    pub counts: wgpu::Buffer,
    /// Exclusive block offsets per shell plus the totals row.
    pub offsets: wgpu::Buffer,
    pub uniform: wgpu::Buffer,
    pub cull_bg: wgpu::BindGroup,
}

/// Readback of one GPU-culled type after a frame.
pub struct InstGpuReadback {
    pub args: [u32; 24],
    pub visible: [Vec<u32>; 3],
}

/// How `prepare_render_cull` picks the cull path per instanced type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CullPath {
    /// RQ-171 default: the compute cull only for types with at least
    /// `instancing::GPU_CULL_THRESHOLD` instances, CPU cull below it.
    Auto,
    /// Force the CPU frustum cull + direct instanced draw at every count
    /// (the reference the bench compares the GPU path against).
    ForceCpu,
    /// Force the compute cull + indirect draw at every count.
    ForceGpu,
}

/// One prepared capture ready to render frames.
pub struct PreparedRender {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
    pub pipelines: Arc<Pipelines>,
    pub globals: wgpu::Buffer,
    pub globals_bg: wgpu::BindGroup,
    pub ui_bg: wgpu::BindGroup,
    pub colour_tex: wgpu::Texture,
    pub colour_view: wgpu::TextureView,
    pub depth_view: wgpu::TextureView,
    pub id_tex: wgpu::Texture,
    pub id_view: wgpu::TextureView,
    pub id_depth_view: wgpu::TextureView,
    pub width_px: u32,
    pub height_px: u32,
    pub vp_px: [u32; 4],
    pub tri_buf: Option<wgpu::Buffer>,
    pub tri_count: u32,
    pub sel_tint_buf: Option<(wgpu::Buffer, u32)>,
    pub hov_tint_buf: Option<(wgpu::Buffer, u32)>,
    pub edge_base_buf: Option<(wgpu::Buffer, u32)>,
    pub edge_sel_buf: Option<(wgpu::Buffer, u32)>,
    pub edge_hov_buf: Option<(wgpu::Buffer, u32)>,
    pub ui_buf: Option<(wgpu::Buffer, u32)>,
    pub ui_vertex_count: u32,
    pub inst_shells: Vec<InstShellDraw>,
    pub inst_gpu: Vec<InstGpuType>,
    /// RQ-171: true when the merged edge buffer holds every item's edges in
    /// item order (`MeshData::edges_all_items`). Instanced edge resources are
    /// then not built or drawn at all: the merged edge draw already paints
    /// every edge once, in the reference order (an instanced edge draw on
    /// top would blend coincident edges a second time and change pixels).
    pub merged_edges_cover: bool,
    pub instanced_types: usize,
    pub instanced_instances: u64,
    pub instanced_draws: u64,
    /// Types (and their input instance count) drawn through the compute cull
    /// + indirect draw path, and the draw calls they issue.
    pub gpu_types: usize,
    pub gpu_instances: u64,
    pub gpu_draws: u64,
    pub draw_calls: u64,
}

fn make_buf(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, usage: wgpu::BufferUsages, bytes: &[u8]) -> wgpu::Buffer {
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes.len().max(4) as u64,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    if !bytes.is_empty() {
        queue.write_buffer(&buf, 0, bytes);
    }
    buf
}

/// RQ-171 GPU cull path: build the instance storage buffer, the per-shell
/// compacted-index buffers, the indirect arguments buffer and the compute
/// bind group of one type. Returns the type's GPU resources and the number of
/// draw calls its indirect draws add (triangle: id + colour, edge: colour).
fn build_gpu_type(device: &wgpu::Device, queue: &wgpu::Queue, pipelines: &Pipelines, culler: &Culler, ty: &InstType, with_edges: bool) -> (InstGpuType, u64) {
    let n = ty.instances.len() as u32;
    let insts = make_buf(device, queue, "gpu-insts", wgpu::BufferUsages::STORAGE, bytemuck::cast_slice(&ty.instances));
    let nshells = ty.shells.len().min(3);
    let mut vc_tri = [0u32; 4];
    let mut vc_edge = [0u32; 4];
    for (si, shell) in ty.shells.iter().enumerate().take(3) {
        vc_tri[si] = shell.tri_verts.len() as u32;
        if with_edges {
            vc_edge[si] = (shell.edge_tpl.len() * 6) as u32;
        }
    }
    let mut vis_bufs: Vec<wgpu::Buffer> = Vec::with_capacity(3);
    for si in 0..3 {
        let size = if si < nshells { (n as u64) * 4 } else { 4 };
        vis_bufs.push(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gpu-vis"),
            size: size.max(4),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        }));
    }
    let args = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu-args"),
        size: crate::gpucull::ARGS_BYTES,
        usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let tmp = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu-cull-tmp"),
        size: crate::gpucull::tmp_bytes(n).max(4),
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let counts = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu-cull-counts"),
        size: crate::gpucull::counts_bytes(n),
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let offsets = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu-cull-offsets"),
        size: crate::gpucull::offsets_bytes(n),
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let u = crate::gpucull::CullU::new(culler, ty, nshells as u32, vc_tri, vc_edge);
    let uniform = make_buf(device, queue, "gpu-cull-u", wgpu::BufferUsages::UNIFORM, bytemuck::bytes_of(&u));
    let cull_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gpu-cull-bg"),
        layout: &pipelines.cull_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: insts.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: vis_bufs[0].as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: vis_bufs[1].as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: vis_bufs[2].as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: args.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 6, resource: tmp.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 7, resource: counts.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 8, resource: offsets.as_entire_binding() },
        ],
    });
    // A shell without edges still binds a storage buffer at binding 2 (unused
    // by the triangle vertex shader; a type with edges binds its templates).
    let dummy = make_buf(device, queue, "gpu-edge-dummy", wgpu::BufferUsages::STORAGE, &[0u8; 128]);
    let mut shells: Vec<InstGpuShell> = Vec::with_capacity(nshells);
    let mut draws: u64 = 0;
    for (si, shell) in ty.shells.iter().enumerate().take(3) {
        let tri = if shell.tri_verts.is_empty() {
            None
        } else {
            Some((make_buf(device, queue, "gpu-inst-tri", vbuf_usage(), bytemuck::cast_slice(&shell.tri_verts)), shell.tri_verts.len() as u32))
        };
        let (edge, edge_buf) = if !with_edges || shell.edge_tpl.is_empty() {
            (None, None)
        } else {
            let eb = make_buf(device, queue, "gpu-inst-edge-tpl", wgpu::BufferUsages::STORAGE, bytemuck::cast_slice(&shell.edge_tpl));
            (Some((eb.clone(), (shell.edge_tpl.len() * 6) as u32)), Some(eb))
        };
        let tpl_ref = edge_buf.as_ref().unwrap_or(&dummy);
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gpu-inst-bg"),
            layout: &pipelines.gpu_inst_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: insts.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: vis_bufs[si].as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: tpl_ref.as_entire_binding() },
            ],
        });
        if tri.is_some() {
            draws += 2;
        }
        if edge.is_some() {
            draws += 1;
        }
        shells.push(InstGpuShell { tri, edge, vis: vis_bufs[si].clone(), bg });
    }
    (InstGpuType { insts, n, shells, args, tmp, counts, offsets, uniform, cull_bg }, draws)
}

fn vbuf_usage() -> wgpu::BufferUsages {
    wgpu::BufferUsages::VERTEX
}

pub struct FrameTargets<'a> {
    pub globals: Globals,
    pub adapter_kind: &'a str,
}

pub fn prepare_render(
    req: &Request,
    scn1: &Scn1,
    projector: &Projector,
    mesh: &MeshData,
    types: &[InstType],
    ui_verts: &[UiVertex],
    atlas_pixels: &[u8],
    atlas_w: u32,
    atlas_h: u32,
    adapter_want: &str,
    start: Instant,
) -> Result<(PreparedRender, f64), RenderFailure> {
    prepare_render_cull(req, scn1, projector, mesh, types, ui_verts, atlas_pixels, atlas_w, atlas_h, adapter_want, start, CullPath::Auto)
}

/// RQ-171: `cull_path` selects the CPU or GPU cull per instanced type; the
/// product path is `CullPath::Auto` (GPU compute cull + indirect draw only at
/// or above the measured `instancing::GPU_CULL_THRESHOLD` instances).
pub fn prepare_render_cull(
    req: &Request,
    _scn1: &Scn1,
    projector: &Projector,
    mesh: &MeshData,
    types: &[InstType],
    ui_verts: &[UiVertex],
    atlas_pixels: &[u8],
    atlas_w: u32,
    atlas_h: u32,
    adapter_want: &str,
    start: Instant,
    cull_path: CullPath,
) -> Result<(PreparedRender, f64), RenderFailure> {
    let dev = GpuDevice::new(adapter_want)?;
    let ctx = dev.context(wgpu::TextureFormat::Rgba8Unorm)?;
    Ok(PreparedRender::build(&ctx, req, projector, mesh, types, ui_verts, atlas_pixels, atlas_w, atlas_h, cull_path, start))
}

/// The chosen DX12 adapter with its device and queue — before any pipeline
/// exists: a window needs the adapter first to query the surface's
/// capabilities (format, present modes, COPY_SRC) and then builds the
/// pipelines for the format the surface takes.
pub struct GpuDevice {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
}

impl GpuDevice {
    /// Adapter selection exactly as the capture path always did it:
    /// enumerate DX12 adapters, filter by `adapter_want` (auto | cpu | gpu),
    /// prefer discrete > integrated > virtual > cpu, request the adapter's own
    /// limits.
    pub fn new(adapter_want: &str) -> Result<GpuDevice, RenderFailure> {
        Self::with_display(adapter_want, None)
    }

    /// The window path's device: the same adapter selection, on an Instance
    /// created with the event loop's display handle so `create_surface` can
    /// build the swapchain surface (wgpu 31 needs a display handle on either
    /// `InstanceDescriptor::display` or the surface target).
    pub fn new_with_display_handle(adapter_want: &str, display: Box<dyn wgpu::wgt::WgpuHasDisplayHandle>) -> Result<GpuDevice, RenderFailure> {
        Self::with_display(adapter_want, Some(display))
    }

    fn with_display(adapter_want: &str, display: Option<Box<dyn wgpu::wgt::WgpuHasDisplayHandle>>) -> Result<GpuDevice, RenderFailure> {
        let instance = new_instance(display);
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
        let pref = |dt: wgpu::DeviceType| -> u32 {
            match dt {
                wgpu::DeviceType::DiscreteGpu => 0,
                wgpu::DeviceType::IntegratedGpu => 1,
                wgpu::DeviceType::VirtualGpu => 2,
                wgpu::DeviceType::Cpu => 3,
                _ => 4,
            }
        };
        let mut candidates: Vec<&wgpu::Adapter> = Vec::new();
        for a in &adapters {
            let dt = a.get_info().device_type;
            let ok = match adapter_want {
                "cpu" => dt == wgpu::DeviceType::Cpu,
                "gpu" => dt == wgpu::DeviceType::DiscreteGpu || dt == wgpu::DeviceType::IntegratedGpu,
                _ => true,
            };
            if ok {
                candidates.push(a);
            }
        }
        candidates.sort_by_key(|a| pref(a.get_info().device_type));
        let Some(adapter) = candidates.first().copied() else {
            return Err(RenderFailure::AdapterUnavailable(adapter_want.to_string()));
        };
        let info = adapter.get_info();
        // RQ-171: the merged edge buffer holds every item's edges (the pixel-parity
        // fix in render.rs), so a synthetic scale model at 5 000 004 edges needs
        // a 400 MB buffer. The wgpu default max_buffer_size (256 MiB) is smaller
        // than what the adapter supports; ask for the adapter's own limits.
        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("scarpa-viewer"), required_limits: limits, ..Default::default() }))
            .map_err(|e| RenderFailure::Failed(format!("device request failed: {e}")))?;
        Ok(GpuDevice { instance, adapter: adapter.clone(), device, queue, info })
    }

    /// Compile the shaders once (the same compile-error diagnostics the
    /// capture path always reported) and build the pipelines for `format`.
    pub fn context(self, format: wgpu::TextureFormat) -> Result<GpuContext, RenderFailure> {
        let device = &self.device;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("scarpa-viewer"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let comp_info = pollster::block_on(shader.get_compilation_info());
        let scope_err = pollster::block_on(scope.pop());
        if !comp_info.messages.is_empty() || scope_err.is_some() {
            let mut msg = String::new();
            for m in &comp_info.messages {
                msg.push_str(&format!("[{:?} {:?}] {}; ", m.message_type, m.location, m.message));
            }
            if let Some(e) = scope_err { msg.push_str(&format!("{e}")); }
            return Err(RenderFailure::Failed(format!("shader compile failed: {msg}")));
        }
        let cull_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let cull_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("scarpa-viewer-cull"), source: wgpu::ShaderSource::Wgsl(crate::gpucull::CULL_SHADER.into()) });
        let cull_info = pollster::block_on(cull_shader.get_compilation_info());
        let cull_scope_err = pollster::block_on(cull_scope.pop());
        if !cull_info.messages.is_empty() || cull_scope_err.is_some() {
            let mut msg = String::new();
            for m in &cull_info.messages {
                msg.push_str(&format!("[{:?} {:?}] {}; ", m.message_type, m.location, m.message));
            }
            if let Some(e) = cull_scope_err { msg.push_str(&format!("{e}")); }
            return Err(RenderFailure::Failed(format!("cull shader compile failed: {msg}")));
        }
        let pipelines = build_pipelines(device, &shader, &cull_shader, format);
        Ok(GpuContext { instance: self.instance, adapter: self.adapter, device: self.device, queue: self.queue, info: self.info, format, pipelines: Arc::new(pipelines) })
    }
}

/// One device with its pipelines for one colour format. A window session
/// builds it once (`GpuDevice::context`) and a `PreparedRender` per frame on
/// it; the capture path builds one context per capture.
pub struct GpuContext {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
    pub format: wgpu::TextureFormat,
    pub pipelines: Arc<Pipelines>,
}

impl PreparedRender {
/// Build one frame's GPU resources (textures, buffers, bind groups) on a
/// shared context; `encode_frame` paints it. This is the per-frame half of
/// what used to be `prepare_render_cull`: the adapter, device, shader and
/// pipeline creation moved to `GpuDevice` / `GpuDevice::context`.
pub fn build(
    ctx: &GpuContext,
    req: &Request,
    projector: &Projector,
    mesh: &MeshData,
    types: &[InstType],
    ui_verts: &[UiVertex],
    atlas_pixels: &[u8],
    atlas_w: u32,
    atlas_h: u32,
    cull_path: CullPath,
    start: Instant,
) -> (PreparedRender, f64) {
    let device = ctx.device.clone();
    let queue = ctx.queue.clone();
    let pipelines = ctx.pipelines.clone();
    let info = ctx.info.clone();
    let w_px = req.size[0] * req.dpr;
    let h_px = req.size[1] * req.dpr;
    let vp = req.layout.get("regions");
    let _ = vp;
    let colour_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("colour"),
        size: wgpu::Extent3d { width: w_px, height: h_px, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let colour_view = colour_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d { width: w_px, height: h_px, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());
    // viewport pixel rect from the measured layout
    let vp_rect = layout_viewport(req);
    let vp_x = (vp_rect[0] * req.dpr as f64).round().max(0.0) as u32;
    let vp_y = (vp_rect[1] * req.dpr as f64).round().max(0.0) as u32;
    let vp_w_px = ((vp_rect[2] * req.dpr as f64).round().max(1.0) as u32).min(w_px.saturating_sub(vp_x).max(1));
    let vp_h_px = ((vp_rect[3] * req.dpr as f64).round().max(1.0) as u32).min(h_px.saturating_sub(vp_y).max(1));
    let id_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("id"),
        size: wgpu::Extent3d { width: vp_w_px, height: vp_h_px, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Uint,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let id_view = id_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let id_depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("id-depth"),
        size: wgpu::Extent3d { width: vp_w_px, height: vp_h_px, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let id_depth_view = id_depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let colour_to_linear = |c: [u8; 4]| -> [f32; 4] { [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0] };
    let field = colour_to_linear(crate::text::parse_hex_colour("#F1EEE7"));
    let is_persp = projector.is_perspective();
    let globals = Globals {
        view_proj: projector.matrix.cols,
        right: [projector.basis.right[0] as f32, projector.basis.right[1] as f32, projector.basis.right[2] as f32, 0.0],
        up: [projector.basis.up[0] as f32, projector.basis.up[1] as f32, projector.basis.up[2] as f32, 0.0],
        forward: [projector.basis.forward[0] as f32, projector.basis.forward[1] as f32, projector.basis.forward[2] as f32, 0.0],
        eye: [projector.eye[0] as f32, projector.eye[1] as f32, projector.eye[2] as f32, 1.0],
        origin: [projector.origin[0] as f32, projector.origin[1] as f32, projector.origin[2] as f32, 0.0],
        target: [projector.camera.target[0] as f32, projector.camera.target[1] as f32, projector.camera.target[2] as f32, 0.0],
        params: [projector.camera.distance_m as f32, projector.near as f32, projector.far as f32, if is_persp { 1.0 } else { 0.0 }],
        screen: [vp_w_px as f32, vp_h_px as f32, 0.0005f32, 0.0],
        target_size: [w_px as f32, h_px as f32, if req.scene.cut_active { 1.0 } else { 0.0 }, field[0]],
        vp_origin: [vp_x as f32, vp_y as f32, 0.0, 0.0],
    };
    let globals_buf = make_buf(&device, &queue, "globals", wgpu::BufferUsages::UNIFORM, bytemuck::bytes_of(&globals));
    let globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("globals-bg"),
        layout: &pipelines.globals_layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() }],
    });
    let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("atlas"),
        size: wgpu::Extent3d { width: atlas_w, height: atlas_h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &atlas_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        atlas_pixels,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(atlas_w), rows_per_image: Some(atlas_h) },
        wgpu::Extent3d { width: atlas_w, height: atlas_h, depth_or_array_layers: 1 },
    );
    let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("atlas-sampler"), mag_filter: wgpu::FilterMode::Nearest, min_filter: wgpu::FilterMode::Nearest, ..Default::default() });
    let ui_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ui-bg"),
        layout: &pipelines.ui_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&atlas_view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
        ],
    });
    let vbuf = wgpu::BufferUsages::VERTEX;
    let tri_buf = if mesh.tri_verts.is_empty() { None } else { Some(make_buf(&device, &queue, "tri", vbuf, bytemuck::cast_slice(&mesh.tri_verts))) };
    let sel_tint_buf = if mesh.tint_sel.is_empty() { None } else { Some((make_buf(&device, &queue, "tint-sel", vbuf, bytemuck::cast_slice(&mesh.tint_sel)), mesh.tint_sel.len() as u32)) };
    let hov_tint_buf = if mesh.tint_hov.is_empty() { None } else { Some((make_buf(&device, &queue, "tint-hov", vbuf, bytemuck::cast_slice(&mesh.tint_hov)), mesh.tint_hov.len() as u32)) };
    let edge_base_buf = if mesh.edge_base.is_empty() { None } else { Some((make_buf(&device, &queue, "edge-base", vbuf, bytemuck::cast_slice(&mesh.edge_base)), mesh.edge_base.len() as u32)) };
    let edge_sel_buf = if mesh.edge_sel.is_empty() { None } else { Some((make_buf(&device, &queue, "edge-sel", vbuf, bytemuck::cast_slice(&mesh.edge_sel)), mesh.edge_sel.len() as u32)) };
    let edge_hov_buf = if mesh.edge_hov.is_empty() { None } else { Some((make_buf(&device, &queue, "edge-hov", vbuf, bytemuck::cast_slice(&mesh.edge_hov)), mesh.edge_hov.len() as u32)) };
    let ui_buf = if ui_verts.is_empty() { None } else { Some((make_buf(&device, &queue, "ui", vbuf, bytemuck::cast_slice(ui_verts)), ui_verts.len() as u32)) };
    // ---- RQ-171 instanced draws: CPU frustum cull per type, one draw per LOD
    // shell of visible instances; everything else stays in the merged mesh.
    // Types at or above the measured GPU_CULL_THRESHOLD (or forced by the
    // bench) take the compute cull + indirect draw path instead.
    let mut inst_shells: Vec<InstShellDraw> = Vec::new();
    let mut inst_gpu: Vec<InstGpuType> = Vec::new();
    let mut instanced_instances: u64 = 0;
    let mut instanced_draws: u64 = 0;
    let mut gpu_instances: u64 = 0;
    let mut gpu_draws: u64 = 0;
    if !types.is_empty() {
        let culler = Culler::new(projector, vp_w_px, vp_h_px);
        for ty in types {
            let use_gpu = match cull_path {
                CullPath::ForceGpu => true,
                CullPath::ForceCpu => false,
                CullPath::Auto => ty.instances.len() >= crate::instancing::GPU_CULL_THRESHOLD,
            };
            if use_gpu && !ty.instances.is_empty() {
                let (gt, draws) = build_gpu_type(&device, &queue, &pipelines, &culler, ty, !mesh.edges_all_items);
                gpu_instances += ty.instances.len() as u64;
                gpu_draws += draws;
                inst_gpu.push(gt);
                continue;
            }
            let mut vis: [Vec<Inst>; 3] = [Vec::new(), Vec::new(), Vec::new()];
            cull_type_cpu(&culler, ty, &mut vis, false);
            for (si, shell) in ty.shells.iter().enumerate() {
                let list = &vis[si];
                if list.is_empty() {
                    continue;
                }
                let tri = if shell.tri_verts.is_empty() {
                    None
                } else {
                    Some((make_buf(&device, &queue, "inst-tri", vbuf, bytemuck::cast_slice(&shell.tri_verts)), shell.tri_verts.len() as u32))
                };
                let edge = if mesh.edges_all_items || shell.edge_tpl.is_empty() {
                    None
                } else {
                    let eb = make_buf(&device, &queue, "inst-edge-tpl", wgpu::BufferUsages::STORAGE, bytemuck::cast_slice(&shell.edge_tpl));
                    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("inst-edge-bg"),
                        layout: &pipelines.inst_layout,
                        entries: &[wgpu::BindGroupEntry { binding: 3, resource: eb.as_entire_binding() }],
                    });
                    Some((eb, (shell.edge_tpl.len() * 6) as u32, bg))
                };
                let ib = make_buf(&device, &queue, "inst-origin", vbuf, bytemuck::cast_slice(list));
                if tri.is_some() {
                    instanced_draws += 2;
                }
                if edge.is_some() {
                    instanced_draws += 1;
                }
                instanced_instances += list.len() as u64;
                inst_shells.push(InstShellDraw { tri, edge, inst: Some((ib, list.len() as u32)), visible_count: list.len() as u32 });
            }
        }
    }
    let mut draw_calls: u64 = instanced_draws + gpu_draws;
    if tri_buf.is_some() { draw_calls += 1; }
    if sel_tint_buf.is_some() { draw_calls += 1; }
    if hov_tint_buf.is_some() { draw_calls += 1; }
    if edge_base_buf.is_some() { draw_calls += 1; }
    if edge_sel_buf.is_some() { draw_calls += 1; }
    if edge_hov_buf.is_some() { draw_calls += 1; }
    if tri_buf.is_some() { draw_calls += 1; }
    if ui_buf.is_some() { draw_calls += 1; }
    let prepared = PreparedRender {
        device,
        queue,
        info,
        pipelines,
        globals: globals_buf,
        globals_bg,
        ui_bg,
        colour_tex,
        colour_view,
        depth_view,
        id_tex,
        id_view,
        id_depth_view,
        width_px: w_px,
        height_px: h_px,
        vp_px: [vp_x, vp_y, vp_w_px, vp_h_px],
        tri_buf,
        tri_count: mesh.tri_verts.len() as u32,
        sel_tint_buf,
        hov_tint_buf,
        edge_base_buf,
        edge_sel_buf,
        edge_hov_buf,
        ui_buf,
        ui_vertex_count: ui_verts.len() as u32,
        inst_shells,
        gpu_types: inst_gpu.len(),
        inst_gpu,
        merged_edges_cover: mesh.edges_all_items,
        instanced_types: types.len(),
        instanced_instances,
        instanced_draws,
        gpu_instances,
        gpu_draws,
        draw_calls,
    };
    let load_ms = start.elapsed().as_secs_f64() * 1000.0;
    (prepared, load_ms)
}
}

fn layout_viewport(req: &Request) -> [f64; 4] {
    if let Some(regions) = req.layout.get("regions").and_then(|v| v.as_array()) {
        for r in regions {
            if r.get("id").and_then(|v| v.as_str()) == Some("viewport") {
                if let Some(a) = r.get("rect_px").and_then(|v| v.as_array()) {
                    if a.len() == 4 {
                        return [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(1.0), a[3].as_f64().unwrap_or(1.0)];
                    }
                }
            }
        }
    }
    [0.0, 0.0, 1.0, 1.0]
}

impl PreparedRender {
    /// Paint one frame into `target`: the id pass into the viewport id texture,
    /// the colour pass into `target` (the capture path passes the offscreen
    /// `colour_view`; the window passes the acquired surface view), then the
    /// 2D chrome overlay into `target`. One paint function for window and
    /// capture — the pipelines were built for `target`'s format.
    pub fn encode_frame(&self, target: &wgpu::TextureView, write: bool) -> wgpu::CommandBuffer {
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        // ---- RQ-171 GPU cull passes: zero counters, classify + compact every
        // instance of each GPU-path type, write the indirect draw arguments.
        // Four passes so the storage writes of one stage are ordered before
        // the next stage reads them: classify (per-instance shell + per-block
        // counts), scan (block offsets and totals), scatter (compacted,
        // ascending-index lists), finish (indirect arguments).
        if !self.inst_gpu.is_empty() {
            {
                let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("cull-classify"), timestamp_writes: None });
                cp.set_pipeline(&self.pipelines.cull_classify);
                for gt in &self.inst_gpu {
                    cp.set_bind_group(0, &gt.cull_bg, &[]);
                    cp.dispatch_workgroups(crate::gpucull::blocks(gt.n), 1, 1);
                }
            }
            {
                let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("cull-scan"), timestamp_writes: None });
                cp.set_pipeline(&self.pipelines.cull_scan);
                for gt in &self.inst_gpu {
                    cp.set_bind_group(0, &gt.cull_bg, &[]);
                    cp.dispatch_workgroups(1, 1, 1);
                }
            }
            {
                let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("cull-scatter"), timestamp_writes: None });
                cp.set_pipeline(&self.pipelines.cull_scatter);
                for gt in &self.inst_gpu {
                    cp.set_bind_group(0, &gt.cull_bg, &[]);
                    cp.dispatch_workgroups(crate::gpucull::blocks(gt.n), 1, 1);
                }
            }
            {
                let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("cull-finish"), timestamp_writes: None });
                cp.set_pipeline(&self.pipelines.cull_finish);
                for gt in &self.inst_gpu {
                    cp.set_bind_group(0, &gt.cull_bg, &[]);
                    cp.dispatch_workgroups(1, 1, 1);
                }
            }
        }
        // ---- id pass (viewport-sized, R32Uint, item index + 1, 0 = none) ----
        if self.tri_buf.is_some() || !self.inst_shells.is_empty() || !self.inst_gpu.is_empty() {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("id-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.id_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &self.id_depth_view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.globals_bg, &[]);
            if let Some(tb) = &self.tri_buf {
                pass.set_pipeline(&self.pipelines.tri_id);
                pass.set_vertex_buffer(0, tb.slice(..));
                pass.draw(0..self.tri_count, 0..1);
            }
            for sd in &self.inst_shells {
                if let (Some((tb, vc)), Some((ib, n))) = (&sd.tri, &sd.inst) {
                    pass.set_pipeline(&self.pipelines.tri_inst_id);
                    pass.set_vertex_buffer(0, tb.slice(..));
                    pass.set_vertex_buffer(1, ib.slice(..));
                    pass.draw(0..*vc, 0..*n);
                }
            }
            for gt in &self.inst_gpu {
                for (si, sh) in gt.shells.iter().enumerate() {
                    if let Some((tb, _)) = &sh.tri {
                        pass.set_pipeline(&self.pipelines.tri_inst_gpu_id);
                        pass.set_bind_group(1, &sh.bg, &[]);
                        pass.set_vertex_buffer(0, tb.slice(..));
                        pass.draw_indirect(&gt.args, (si * 32) as u64);
                    }
                }
            }
        }
        // ---- colour pass: clear to the field colour, 3D into the viewport ----
        let field = crate::text::parse_hex_colour("#F1EEE7");
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("colour-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: field[0] as f64 / 255.0, g: field[1] as f64 / 255.0, b: field[2] as f64 / 255.0, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &self.depth_view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.globals_bg, &[]);
            if self.tri_buf.is_some() || !self.inst_shells.is_empty() || !self.inst_gpu.is_empty() {
                pass.set_viewport(self.vp_px[0] as f32, self.vp_px[1] as f32, self.vp_px[2] as f32, self.vp_px[3] as f32, 0.0, 1.0);
                pass.set_scissor_rect(self.vp_px[0], self.vp_px[1], self.vp_px[2], self.vp_px[3]);
                // RQ-171: the instanced draws run in the same phases as the
                // merged mesh they replace — every triangle fill (merged,
                // then instanced exact / LOD shells, then the indirect GPU
                // path), then the selected/hover tints, then every edge
                // (merged, then instanced, then indirect). Drawing an
                // instanced fill after the merged edges, as the first cut of
                // RQ-171 did, lets a merged edge's depth reject the fill
                // underneath it and shows the clear colour where the
                // reference shows the fill.
                if let Some(tb) = &self.tri_buf {
                    pass.set_pipeline(&self.pipelines.tri_colour);
                    pass.set_vertex_buffer(0, tb.slice(..));
                    pass.draw(0..self.tri_count, 0..1);
                }
                for sd in &self.inst_shells {
                    if let (Some((tb, vc)), Some((ib, n))) = (&sd.tri, &sd.inst) {
                        pass.set_pipeline(&self.pipelines.tri_inst_colour);
                        pass.set_vertex_buffer(0, tb.slice(..));
                        pass.set_vertex_buffer(1, ib.slice(..));
                        pass.draw(0..*vc, 0..*n);
                    }
                }
                // RQ-171 GPU cull path: one indirect draw per (type, shell)
                // triangle set and edge set; the instance count and range are
                // the compacted arguments the compute shader wrote.
                for gt in &self.inst_gpu {
                    for (si, sh) in gt.shells.iter().enumerate() {
                        if let Some((tb, _)) = &sh.tri {
                            pass.set_pipeline(&self.pipelines.tri_inst_gpu_colour);
                            pass.set_bind_group(1, &sh.bg, &[]);
                            pass.set_vertex_buffer(0, tb.slice(..));
                            pass.draw_indirect(&gt.args, (si * 32) as u64);
                        }
                    }
                }
                if self.sel_tint_buf.is_some() || self.hov_tint_buf.is_some() {
                    pass.set_pipeline(&self.pipelines.tint);
                    if let Some((b, n)) = &self.sel_tint_buf {
                        pass.set_vertex_buffer(0, b.slice(..));
                        pass.draw(0..*n, 0..1);
                    }
                    if let Some((b, n)) = &self.hov_tint_buf {
                        pass.set_vertex_buffer(0, b.slice(..));
                        pass.draw(0..*n, 0..1);
                    }
                }
                if self.edge_base_buf.is_some() || self.edge_sel_buf.is_some() || self.edge_hov_buf.is_some() {
                    pass.set_pipeline(&self.pipelines.edge);
                    if let Some((b, n)) = &self.edge_base_buf {
                        pass.set_vertex_buffer(0, b.slice(..));
                        pass.draw(0..6, 0..*n);
                    }
                    if let Some((b, n)) = &self.edge_sel_buf {
                        pass.set_vertex_buffer(0, b.slice(..));
                        pass.draw(0..6, 0..*n);
                    }
                    if let Some((b, n)) = &self.edge_hov_buf {
                        pass.set_vertex_buffer(0, b.slice(..));
                        pass.draw(0..6, 0..*n);
                    }
                }
                // Instanced edges exist only when the merged edge buffer does
                // not cover the items (synthetic scale bench, see
                // `merged_edges_cover`); the product path draws every edge
                // once from the merged buffer.
                if !self.merged_edges_cover {
                    for sd in &self.inst_shells {
                        if let (Some((_, vc, bg)), Some((ib, n))) = (&sd.edge, &sd.inst) {
                            pass.set_pipeline(&self.pipelines.edge_inst);
                            pass.set_bind_group(1, bg, &[]);
                            pass.set_vertex_buffer(0, ib.slice(..));
                            pass.draw(0..*vc, 0..*n);
                        }
                    }
                    for gt in &self.inst_gpu {
                        for (si, sh) in gt.shells.iter().enumerate() {
                            if sh.edge.is_some() {
                                pass.set_pipeline(&self.pipelines.edge_inst_gpu);
                                pass.set_bind_group(1, &sh.bg, &[]);
                                pass.draw_indirect(&gt.args, (si * 32 + 16) as u64);
                            }
                        }
                    }
                }
                pass.set_scissor_rect(0, 0, self.width_px, self.height_px);
            }
        }
        // ---- 2D chrome overlay over the full target ----
        if let Some((b, n)) = &self.ui_buf {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipelines.ui);
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.set_bind_group(1, &self.ui_bg, &[]);
            pass.set_vertex_buffer(0, b.slice(..));
            pass.draw(0..*n, 0..1);
        }
        let _ = write;
        enc.finish()
    }

    /// RQ-171: read back the indirect arguments and the compacted visible
    /// instance indices of every GPU-culled type. Call after a frame has been
    /// submitted and awaited so the compute cull results are in the buffers.
    pub fn read_gpu_cull(&self) -> Result<Vec<InstGpuReadback>, RenderFailure> {
        let mut out: Vec<InstGpuReadback> = Vec::with_capacity(self.inst_gpu.len());
        for gt in &self.inst_gpu {
            let words = crate::gpucull::read_u32(&self.device, &self.queue, &gt.args, 0, 24).map_err(RenderFailure::Failed)?;
            let mut args = [0u32; 24];
            args[..words.len().min(24)].copy_from_slice(&words[..words.len().min(24)]);
            let mut visible: [Vec<u32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
            for si in 0..gt.shells.len().min(3) {
                let c = args[si * 8 + 1] as usize;
                if c > 0 {
                    visible[si] = crate::gpucull::read_u32(&self.device, &self.queue, &gt.shells[si].vis, 0, c).map_err(RenderFailure::Failed)?;
                }
            }
            out.push(InstGpuReadback { args, visible });
        }
        Ok(out)
    }

    /// Render `frames` recorded frames after 10 warm-up frames; the last frame
    /// is read back (colour RGBA + viewport id buffer).
    pub fn render(&self, frames: u32, warmup: u32) -> Result<RenderOutput, RenderFailure> {
        let mut frame_times: Vec<f64> = Vec::with_capacity(frames as usize);
        for _ in 0..warmup {
            let cmd = self.encode_frame(&self.colour_view, false);
            self.queue.submit(std::iter::once(cmd));
            let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        }
        for _ in 0..frames {
            let t0 = Instant::now();
            let cmd = self.encode_frame(&self.colour_view, false);
            self.queue.submit(std::iter::once(cmd));
            let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
            frame_times.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        // readback colour
        let rgba = self.read_colour()?;
        let ids = self.read_ids()?;
        let info = &self.info;
        Ok(RenderOutput {
            adapter_kind: adapter_kind_name(info.device_type).to_string(),
            adapter_name: info.name.clone(),
            adapter_backend: backend_name(info.backend).to_string(),
            adapter_driver: info.driver.clone(),
            width_px: self.width_px,
            height_px: self.height_px,
            rgba,
            id_w: self.vp_px[2],
            id_h: self.vp_px[3],
            ids,
            frame_times_ms: frame_times,
            load_to_first_frame_ms: 0.0,
            draw_calls: self.draw_calls,
        })
    }

    pub fn read_colour(&self) -> Result<Vec<u8>, RenderFailure> {
        let w = self.width_px;
        let h = self.height_px;
        let bpr = ((w * 4 + 255) / 256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("colour-readback"),
            size: (bpr as u64) * (h as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("read-colour") });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &self.colour_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit(std::iter::once(enc.finish()));
        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        rx.recv().map_err(|_| RenderFailure::Failed("colour readback channel closed".to_string()))?.map_err(|e| RenderFailure::Failed(format!("colour map failed: {e}")))?;
        let mut out = vec![0u8; (w * h * 4) as usize];
        {
            let data = slice.get_mapped_range().map_err(|e| RenderFailure::Failed(format!("colour range: {e}")))?;
            for row in 0..h as usize {
                let src = row * bpr as usize;
                let dst = row * (w * 4) as usize;
                out[dst..dst + (w * 4) as usize].copy_from_slice(&data[src..src + (w * 4) as usize]);
            }
        }
        buf.unmap();
        Ok(out)
    }

    fn read_ids(&self) -> Result<Vec<u32>, RenderFailure> {
        let w = self.vp_px[2];
        let h = self.vp_px[3];
        let bpr = ((w * 4 + 255) / 256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("id-readback"),
            size: (bpr as u64) * (h as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("read-id") });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &self.id_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit(std::iter::once(enc.finish()));
        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        rx.recv().map_err(|_| RenderFailure::Failed("id readback channel closed".to_string()))?.map_err(|e| RenderFailure::Failed(format!("id map failed: {e}")))?;
        let mut out = vec![0u32; (w * h) as usize];
        {
            let data = slice.get_mapped_range().map_err(|e| RenderFailure::Failed(format!("id range: {e}")))?;
            for row in 0..h as usize {
                let src = row * bpr as usize;
                let dst = row * w as usize;
                for col in 0..w as usize {
                    let p = src + col * 4;
                    out[dst + col] = u32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]);
                }
            }
        }
        buf.unmap();
        Ok(out)
    }
}

/// Sample the GPU id buffer at a logical viewport pixel (0-based, viewport
/// relative): read the physical pixel `floor(x_px * dpr), floor(y_px * dpr)`.
pub fn gpu_pick_at(id_w: u32, id_h: u32, ids: &[u32], scn1: &Scn1, dpr: u32, x_px: f64, y_px: f64) -> Option<crate::request::Hit> {
    let px = (x_px * dpr as f64).floor() as i64;
    let py = (y_px * dpr as f64).floor() as i64;
    if px < 0 || py < 0 || px >= id_w as i64 || py >= id_h as i64 {
        return None;
    }
    let v = ids[(py as u32 * id_w + px as u32) as usize];
    if v == 0 {
        return None;
    }
    let item_index = (v - 1) as usize;
    if item_index >= scn1.items.len() {
        return None;
    }
    let it = &scn1.items[item_index];
    Some(crate::request::Hit {
        item_id: it.item_id.clone(),
        entity_id: it.entity_id.clone(),
        face_group: face_group_name(it.face_group).to_string(),
        material_id: it.material_id.clone().unwrap_or_else(|| "not claimed".to_string()),
        world_m: [0.0, 0.0, 0.0],
    })
}









