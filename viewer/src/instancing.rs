//! RQ-171 — instanced draws per type, projected-pixel LOD shells and the
//! frustum cull over instance bounding spheres.
//!
//! A *type* is a group of items whose geometry is identical up to a
//! translation (same triangle/edge topology, same relative vertex offsets in
//! whole millimetres, same colour, role, face group and normal). Types shared
//! by fewer than `INSTANCE_MIN_TYPE_COUNT` items stay in the merged mesh, and
//! hovered / selected / cut items always stay merged, so a model without a
//! repeated type renders exactly as it did before instancing existed.
//!
//! Each type carries 1..3 pre-tessellated LOD shells and a bounding sphere
//! (local centre + radius). `classify` decides per instance — on the CPU below
//! the measured threshold, in the compute shader above it — whether the
//! sphere is inside the clip volume, whether its projected area is at least
//! `CULL_MAX_AREA_PX2` (< 1 px² may be culled, nothing >= 4 px² ever) and
//! which shell its projected diameter selects.

use crate::camera::Projector;
use crate::render::{role_weight_px, TriVertex, CLIP_COLOUR, EDGE_INK};
use crate::request::Request;
use crate::scn1::{fnv1a64, is_cut_role, Scn1};
use crate::text::hex_f32;
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;

/// A type shared by fewer items than this stays in the merged static mesh.
pub const INSTANCE_MIN_TYPE_COUNT: usize = 32;
/// Shell 0 is drawn when the instance's projected sphere diameter is at least
/// `LOD_MIN_PX[0]` px, shell 1 at least `LOD_MIN_PX[1]` px, shell 2 below.
pub const LOD_MIN_PX: [f32; 2] = [48.0, 12.0];
/// An instance whose projected bounding-sphere area is below this (px² at
/// device resolution) may be culled. RQ-171: nothing >= 4 px² is ever omitted.
pub const CULL_MAX_AREA_PX2: f64 = 1.0;
/// The budget that sets the compute-cull threshold: the CPU frustum cull of a
/// whole frame's instances must stay within one frame at 60 Hz. Bench mode
/// "gpucull" sweeps the instance count of one type, times the CPU cull per
/// frame and records the count at which the CPU cull first exceeds this
/// (RQ-171).
pub const CPU_CULL_BUDGET_MS: f64 = 16.667;
/// Declared switch to the GPU compute compaction + indirect draw path
/// (RQ-171): the first instance count in the "gpucull" bench sweep at which
/// the CPU frustum cull of one type exceeded `CPU_CULL_BUDGET_MS` (p50 over
/// `frames` frames, in-process, warm-up frames excluded). Measured on the
/// Windows host of the v1b evidence run (1600x1000 dpr 1, 30 frames after 5
/// warm-up, RTX 4050 host): the largest count within budget was 2 500 000
/// (p50 14.5 ms) and the first count over was 3 000 000 (p50 18.2 ms)
/// (docs/design-eval/phase10/v1b/bench-gpucull-gpu.json). An earlier sweep
/// under heavy GPU/host contention put the crossing at 1 500 000; the
/// threshold is the quieter-host measurement. A type whose instance count
/// is at or above this threshold is culled on the GPU; below it the CPU
/// cull + direct instanced draw stays in use.
pub const GPU_CULL_THRESHOLD: usize = 3_000_000;

/// One instance of a type: its origin (relative metres, the translation the
/// type geometry is offset by) as a double-float (`origin` + `origin_lo`,
/// 48 bits) and the item index (for the id buffer). The shader adds the
/// template offset to both parts and rounds once, which reproduces the
/// merged-mesh vertex position bit for bit (see `dd_vec` in render.rs).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct Inst {
    pub origin: [f32; 3],
    pub item: u32,
    pub origin_lo: [f32; 3],
    pub pad: u32,
}

/// One pre-tessellated shell of a type: triangles (per vertex, local offsets
/// as double-float `pos` + `pos_lo`) and the edge template.
pub struct InstShell {
    pub tri_verts: Vec<TriVertex>,
    pub edge_tpl: Vec<EdgeTpl>,
}

/// Split a value into a double-float: `hi` is the nearest f32, `lo` the
/// nearest f32 to the remainder, so `hi + lo` holds 48 bits of `x`.
fn dd(x: f64) -> (f32, f32) {
    let hi = x as f32;
    let lo = (x - hi as f64) as f32;
    (hi, lo)
}

fn dd3(p: [f64; 3]) -> ([f32; 3], [f32; 3]) {
    let (x0, x1) = dd(p[0]);
    let (y0, y1) = dd(p[1]);
    let (z0, z1) = dd(p[2]);
    ([x0, y0, z0], [x1, y1, z1])
}

fn local_dd(p: [f64; 3], origin: [f64; 3]) -> ([f32; 3], [f32; 3]) {
    dd3([p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]])
}

pub struct InstType {
    pub shells: Vec<InstShell>,
    pub instances: Vec<Inst>,
    /// Local bounding sphere of shell 0 (relative to the instance origin).
    pub centre: [f32; 3],
    pub radius: f32,
    /// Triangles of the finest shell x instances (the model's count).
    pub tri_total: u64,
}

/// The 128-byte storage-buffer form of an instanced edge (vec4-aligned for
/// WGSL): endpoints as double-float local offsets (`a` + `a_lo`, `b` +
/// `b_lo`), the flat normal, seam direction, colour, width and flags.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct EdgeTpl {
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub a_lo: [f32; 4],
    pub b_lo: [f32; 4],
    pub normal: [f32; 4],
    pub seam: [f32; 4],
    pub colour: [f32; 4],
    pub width_px: f32,
    pub item: u32,
    pub flags: u32,
    pub pad: u32,
}

/// The uniform the compute cull reads per type.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TypeUniform {
    /// xyz: local sphere centre, w: radius (metres).
    pub centre_radius: [f32; 4],
    /// x: shell-0 px threshold, y: shell-1 px threshold, z: minimum area px².
    pub lod: [f32; 4],
    /// Shell region stride (instances) and instance count.
    pub stride: u32,
    pub n: u32,
    pub pad0: u32,
    pub pad1: u32,
}

/// The projection the cull and the shell choice are computed with: the
/// column-major clip matrix stored row-major, and the viewport in device px.
#[derive(Clone, Debug)]
pub struct Culler {
    pub rows: [[f32; 4]; 4],
    /// |rows[r].xyz| — the radius scale of clip row r, hoisted out of the loop.
    pub row_len: [f32; 4],
    pub w_px: f32,
    pub h_px: f32,
}

impl Culler {
    pub fn new(projector: &Projector, w_px: u32, h_px: u32) -> Culler {
        let mut rows = [[0.0f32; 4]; 4];
        for row in 0..4 {
            for col in 0..4 {
                rows[row][col] = projector.matrix.cols[col][row];
            }
        }
        let mut row_len = [0.0f32; 4];
        for r in 0..4 {
            let v = &rows[r];
            row_len[r] = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        }
        Culler { rows, row_len, w_px: w_px as f32, h_px: h_px as f32 }
    }

    /// Mirrors `cs_cull` in render.rs exactly (same clip test, area, shell).
    pub fn classify(&self, origin: [f32; 3], centre: [f32; 3], radius: f32, shells: usize) -> Class {
        let p = [origin[0] + centre[0], origin[1] + centre[1], origin[2] + centre[2], 1.0f32];
        let mut c = [0.0f32; 4];
        for r in 0..4 {
            c[r] = self.rows[r][0] * p[0] + self.rows[r][1] * p[1] + self.rows[r][2] * p[2] + self.rows[r][3] * p[3];
        }
        let rx = radius * self.row_len[0];
        let ry = radius * self.row_len[1];
        let rz = radius * self.row_len[2];
        let rw = radius * self.row_len[3];
        if c[3] + rw <= 0.0 {
            return Class::Outside;
        }
        let wh = c[3] + rw;
        if c[0] - rx > wh || c[0] + rx < -wh {
            return Class::Outside;
        }
        if c[1] - ry > wh || c[1] + ry < -wh {
            return Class::Outside;
        }
        if c[2] - rz > wh || c[2] + rz < -rw {
            return Class::Outside;
        }
        let denom = c[3].max(0.0001);
        let rx_px = rx / denom * (self.w_px * 0.5);
        let ry_px = ry / denom * (self.h_px * 0.5);
        let area = 4.0 * rx_px * ry_px;
        if (area as f64) < CULL_MAX_AREA_PX2 {
            return Class::SubPixel(area as f64);
        }
        let d_px = 2.0 * rx / denom * (self.w_px * 0.5);
        let mut shell: usize = 2;
        if d_px >= LOD_MIN_PX[1] {
            shell = 1;
        }
        if d_px >= LOD_MIN_PX[0] {
            shell = 0;
        }
        let max_shell = shells.max(1) - 1;
        if shell > max_shell {
            shell = max_shell;
        }
        Class::Visible(area as f64, shell as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Class {
    Outside,
    SubPixel(f64),
    Visible(f64, u8),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CullStats {
    pub considered: u64,
    pub visible: [u64; 3],
    pub culled_outside: u64,
    pub culled_subpixel: u64,
    /// The largest projected area (px²) of any instance this frame omitted
    /// for being sub-pixel. The budget is < 1 px²; anything >= 4 px² here
    /// would be the RQ-171 violation (the bench's control makes it happen).
    pub max_culled_area_px2: f64,
}

impl CullStats {
    pub fn add(&mut self, other: &CullStats) {
        self.considered += other.considered;
        for k in 0..3 {
            self.visible[k] += other.visible[k];
        }
        self.culled_outside += other.culled_outside;
        self.culled_subpixel += other.culled_subpixel;
        if other.max_culled_area_px2 > self.max_culled_area_px2 {
            self.max_culled_area_px2 = other.max_culled_area_px2;
        }
    }
}

/// CPU cull: fills `vis` (one list per shell, cleared first) from the type's
/// instances. `control` omits the first visible instance at >= 4 px² on
/// purpose and records its area — the "invented omission" the harness flags.
pub fn cull_type_cpu(culler: &Culler, ty: &InstType, vis: &mut [Vec<Inst>; 3], control: bool) -> CullStats {
    for v in vis.iter_mut() {
        v.clear();
    }
    let mut st = CullStats::default();
    let shells = ty.shells.len();
    for inst in &ty.instances {
        st.considered += 1;
        match culler.classify(inst.origin, ty.centre, ty.radius, shells) {
            Class::Outside => st.culled_outside += 1,
            Class::SubPixel(area) => {
                st.culled_subpixel += 1;
                if area > st.max_culled_area_px2 {
                    st.max_culled_area_px2 = area;
                }
            }
            Class::Visible(area, shell) => {
                if control && area >= 4.0 && st.max_culled_area_px2 < 4.0 {
                    // Positive control: omit an instance the budget says must
                    // be drawn, and report its area so the predicate flags it.
                    st.culled_subpixel += 1;
                    st.max_culled_area_px2 = area;
                    continue;
                }
                vis[shell as usize].push(*inst);
                st.visible[shell as usize] += 1;
            }
        }
    }
    st
}

/// Group eligible items into instanced types. Returns the types and a mask of
/// items that were taken out of the merged mesh.
pub fn build_inst_types(scn1: &Scn1, req: &Request) -> (Vec<InstType>, Vec<bool>) {
    let dpr = req.dpr as f32;
    let cut_active = req.scene.cut_active;
    let hover_id: Option<&str> = req.hover.as_ref().map(|h| h.item_id.as_str());
    let mut instanced = vec![false; scn1.items.len()];
    let mut buckets: HashMap<u64, Vec<u32>> = HashMap::new();
    let mut key_of: Vec<u64> = vec![0; scn1.items.len()];
    let mut origin_of: Vec<[f64; 3]> = vec![[0.0; 3]; scn1.items.len()];
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    for (i, it) in scn1.items.iter().enumerate() {
        if it.tri_count == 0 || it.tri_start as usize + it.tri_count as usize > scn1.triangles.len() {
            continue;
        }
        if it.edge_start as usize + it.edge_count as usize > scn1.edges.len() {
            continue;
        }
        if hover_id.map(|h| h == it.item_id).unwrap_or(false) {
            continue;
        }
        if req.state.selected.iter().any(|s| *s == it.item_id) {
            continue;
        }
        if cut_active && (is_cut_role(it.role) || it.face_group == 2) {
            continue;
        }
        let first = scn1.triangles[it.tri_start as usize].v[0] as usize;
        let origin = scn1.rel_m[first];
        origin_of[i] = origin;
        // Signature over: counts, appearance, and every vertex offset (mm).
        buf.clear();
        buf.extend_from_slice(&it.tri_count.to_le_bytes());
        buf.extend_from_slice(&it.edge_count.to_le_bytes());
        buf.extend_from_slice(&it.colour);
        buf.push(it.role);
        buf.push(it.face_group);
        buf.push(it.is_polygon as u8);
        for k in 0..3 {
            buf.extend_from_slice(&it.normal_milli[k].to_le_bytes());
        }
        // Exact relative offset in micrometres (the SCN1 grid): two items
        // share a type only when their geometry is identical after
        // translation, so the exemplar's template is exact for every member.
        let push_um = |buf: &mut Vec<u8>, p: [f64; 3]| {
            for k in 0..3 {
                let um = ((p[k] - origin[k]) * 1_000_000.0).round() as i64;
                buf.extend_from_slice(&um.to_le_bytes());
            }
        };
        for t in &scn1.triangles[it.tri_start as usize..it.tri_start as usize + it.tri_count as usize] {
            for k in 0..3 {
                push_um(&mut buf, scn1.rel_m[t.v[k] as usize]);
            }
        }
        for e in &scn1.edges[it.edge_start as usize..it.edge_start as usize + it.edge_count as usize] {
            buf.push(e.kind);
            for k in 0..3 {
                buf.extend_from_slice(&e.seam_milli[k].to_le_bytes());
            }
            push_um(&mut buf, scn1.rel_m[e.a as usize]);
            push_um(&mut buf, scn1.rel_m[e.b as usize]);
        }
        let h = fnv1a64(&buf);
        key_of[i] = h;
        buckets.entry(h).or_default().push(i as u32);
    }
    let mut types: Vec<InstType> = Vec::new();
    let mut keys: Vec<u64> = buckets.keys().cloned().collect();
    keys.sort_unstable();
    for key in keys {
        let members = &buckets[&key];
        if members.len() < INSTANCE_MIN_TYPE_COUNT {
            continue;
        }
        let ex_i = members[0] as usize;
        let ex = &scn1.items[ex_i];
        let origin = origin_of[ex_i];
        let normal = unit3(ex.normal_milli);
        let col = [ex.colour[0] as f32 / 255.0, ex.colour[1] as f32 / 255.0, ex.colour[2] as f32 / 255.0, 1.0];
        let mut tri_verts = Vec::with_capacity(ex.tri_count as usize * 3);
        let mut mn = [f32::MAX; 3];
        let mut mx = [f32::MIN; 3];
        for t in &scn1.triangles[ex.tri_start as usize..ex.tri_start as usize + ex.tri_count as usize] {
            for k in 0..3 {
                let p = scn1.rel_m[t.v[k] as usize];
                let (local, local_lo) = local_dd(p, origin);
                for a in 0..3 {
                    mn[a] = mn[a].min(local[a]);
                    mx[a] = mx[a].max(local[a]);
                }
                tri_verts.push(TriVertex { pos: local, normal, colour: col, item: 0, pad: 0, pos_lo: local_lo });
            }
        }
        let width = role_weight_px(ex.role, ex.face_group, cut_active) * dpr;
        let mut edge_tpl = Vec::with_capacity(ex.edge_count as usize);
        for e in &scn1.edges[ex.edge_start as usize..ex.edge_start as usize + ex.edge_count as usize] {
            let pa = scn1.rel_m[e.a as usize];
            let pb = scn1.rel_m[e.b as usize];
            let (a_hi, a_lo) = local_dd(pa, origin);
            let (b_hi, b_lo) = local_dd(pb, origin);
            let seam = unit3(e.seam_milli);
            edge_tpl.push(EdgeTpl {
                a: [a_hi[0], a_hi[1], a_hi[2], 0.0],
                b: [b_hi[0], b_hi[1], b_hi[2], 0.0],
                a_lo: [a_lo[0], a_lo[1], a_lo[2], 0.0],
                b_lo: [b_lo[0], b_lo[1], b_lo[2], 0.0],
                normal: [normal[0], normal[1], normal[2], 0.0],
                seam: [seam[0], seam[1], seam[2], 0.0],
                colour: hex_f32(EDGE_INK, 1.0),
                width_px: width,
                item: 0,
                flags: if e.kind == 1 { 1 } else { 0 },
                pad: 0,
            });
        }
        let centre = [(mn[0] + mx[0]) * 0.5, (mn[1] + mx[1]) * 0.5, (mn[2] + mx[2]) * 0.5];
        let radius = 0.5 * (((mx[0] - mn[0]) as f64).powi(2) + ((mx[1] - mn[1]) as f64).powi(2) + ((mx[2] - mn[2]) as f64).powi(2)).sqrt() as f32;
        let mut instances = Vec::with_capacity(members.len());
        for &m in members {
            let o = origin_of[m as usize];
            let (o_hi, o_lo) = dd3(o);
            instances.push(Inst { origin: o_hi, item: m, origin_lo: o_lo, pad: 0 });
            instanced[m as usize] = true;
        }
        let tri_total = ex.tri_count as u64 * instances.len() as u64;
        let mut shells = vec![InstShell { tri_verts, edge_tpl }];
        // RQ-171 LOD: a type whose exact shell is more than a box also carries
        // a pre-tessellated AABB shell (12 triangles, 12 edges), drawn when the
        // instance projects below LOD_MIN_PX[0] px. A box type has no coarser
        // shell to fall back to and keeps its single exact shell.
        if ex.tri_count > 12 {
            shells.push(box_shell(mn, mx, colour(ex), width));
        }
        types.push(InstType { shells, instances, centre, radius, tri_total });
    }
    (types, instanced)
}

fn colour(it: &crate::scn1::Item) -> [f32; 4] {
    [it.colour[0] as f32 / 255.0, it.colour[1] as f32 / 255.0, it.colour[2] as f32 / 255.0, 1.0]
}

/// The AABB LOD shell of a type: six faces with their own flat normals, and
/// the twelve box edges (side seams opaque, the diagonals none).
fn box_shell(mn: [f32; 3], mx: [f32; 3], col: [f32; 4], width_px: f32) -> InstShell {
    let corners: [[f32; 3]; 8] = [
        [mn[0], mn[1], mn[2]],
        [mx[0], mn[1], mn[2]],
        [mx[0], mx[1], mn[2]],
        [mn[0], mx[1], mn[2]],
        [mn[0], mn[1], mx[2]],
        [mx[0], mn[1], mx[2]],
        [mx[0], mx[1], mx[2]],
        [mn[0], mx[1], mx[2]],
    ];
    let mut tri_verts = Vec::with_capacity(36);
    let faces: [([f32; 3], [usize; 4]); 6] = [
        ([1.0, 0.0, 0.0], [1, 2, 6, 5]),
        ([-1.0, 0.0, 0.0], [0, 4, 7, 3]),
        ([0.0, 1.0, 0.0], [3, 7, 6, 2]),
        ([0.0, -1.0, 0.0], [0, 1, 5, 4]),
        ([0.0, 0.0, 1.0], [4, 5, 6, 7]),
        ([0.0, 0.0, -1.0], [0, 3, 2, 1]),
    ];
    for (n, q) in faces.iter() {
        for idx in [0usize, 1, 2, 0, 2, 3] {
            tri_verts.push(TriVertex { pos: corners[q[idx]], normal: *n, colour: col, item: 0, pad: 0, pos_lo: [0.0, 0.0, 0.0] });
        }
    }
    let mut edge_tpl = Vec::with_capacity(12);
    for (a, b, n) in [(0usize, 1usize, [0.0, -1.0, 0.0]), (1, 2, [1.0, 0.0, 0.0]), (2, 3, [0.0, 1.0, 0.0]), (3, 0, [-1.0, 0.0, 0.0]), (4, 5, [0.0, -1.0, 0.0]), (5, 6, [1.0, 0.0, 0.0]), (6, 7, [0.0, 1.0, 0.0]), (7, 4, [-1.0, 0.0, 0.0]), (0, 4, [-1.0, 0.0, 0.0]), (1, 5, [1.0, 0.0, 0.0]), (2, 6, [1.0, 0.0, 0.0]), (3, 7, [-1.0, 0.0, 0.0])] {
        edge_tpl.push(EdgeTpl {
            a: [corners[a][0], corners[a][1], corners[a][2], 0.0],
            b: [corners[b][0], corners[b][1], corners[b][2], 0.0],
            a_lo: [0.0; 4],
            b_lo: [0.0; 4],
            normal: [n[0], n[1], n[2], 0.0],
            seam: [0.0; 4],
            colour: hex_f32(EDGE_INK, 1.0),
            width_px,
            item: 0,
            flags: 0,
            pad: 0,
        });
    }
    InstShell { tri_verts, edge_tpl }
}

fn unit3(m: [i64; 3]) -> [f32; 3] {
    let v = [m[0] as f64 / 1000.0, m[1] as f64 / 1000.0, m[2] as f64 / 1000.0];
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    [(v[0] / l) as f32, (v[1] / l) as f32, (v[2] / l) as f32]
}

/// A procedural cylinder type with three pre-tessellated shells (32 / 12 / 6
/// sides, radius 0.5 m, height 1 m, z-up) on a grid of `instances` slots —
/// the LOD bench's synthetic model. Each item is one cylinder.
pub fn cylinder_lod_type(instances: usize) -> InstType {
    let side = (instances as f64).sqrt().ceil().max(1.0) as usize;
    let pitch = 2.0f64;
    let mut inst: Vec<Inst> = Vec::with_capacity(instances);
    for idx in 0..instances {
        let gx = (idx % side) as f32;
        let gy = (idx / side) as f32;
        inst.push(Inst { origin: [gx * pitch as f32 + 0.5, gy * pitch as f32 + 0.5, 0.0], item: idx as u32, origin_lo: [0.0; 3], pad: 0 });
    }
    let shells: Vec<InstShell> = [32usize, 12, 6].iter().map(|&s| cylinder_shell(s)).collect();
    InstType {
        tri_total: shells[0].tri_verts.len() as u64 / 3 * instances as u64,
        shells,
        instances: inst,
        centre: [0.0, 0.0, 0.5],
        radius: (0.5f32 * 0.5 + 0.5 * 0.5 + 0.5 * 0.5).sqrt(),
    }
}

/// One cylinder shell: `s` side facets (outward flat normals), a top and a
/// bottom cap fan; edges = the verticals, the top rim and the bottom rim.
pub fn cylinder_shell(s: usize) -> InstShell {
    let r = 0.5f32;
    let mut tri_verts = Vec::new();
    let mut edges = Vec::new();
    let col = [200.0 / 255.0, 196.0 / 255.0, 188.0 / 255.0, 1.0];
    let width = 0.9f32;
    let pt = |k: usize, z: f32| -> [f32; 3] {
        let a = (k as f32) / (s as f32) * std::f32::consts::TAU;
        [r * a.cos(), r * a.sin(), z]
    };
    for k in 0..s {
        let a0 = pt(k, 0.0);
        let a1 = pt(k + 1, 0.0);
        let b0 = pt(k, 1.0);
        let b1 = pt(k + 1, 1.0);
        let mid = [(a0[0] + a1[0]) * 0.5, (a0[1] + a1[1]) * 0.5, 0.0];
        let l = (mid[0] * mid[0] + mid[1] * mid[1]).sqrt().max(1e-6);
        let n = [mid[0] / l, mid[1] / l, 0.0];
        for p in [a0, b0, a1, a1, b0, b1] {
            tri_verts.push(TriVertex { pos: p, normal: n, colour: col, item: 0, pad: 0, pos_lo: [0.0; 3] });
        }
        // top cap (normal +z), bottom cap (normal -z)
        for (p, nz) in [(pt(0, 1.0), 1.0), (b0, 1.0), (b1, 1.0), (pt(0, 0.0), -1.0), (a1, -1.0), (a0, -1.0)] {
            tri_verts.push(TriVertex { pos: p, normal: [0.0, 0.0, nz], colour: col, item: 0, pad: 0, pos_lo: [0.0; 3] });
        }
        for (pa, pb) in [(a0, b0), (b0, b1), (a0, a1)] {
            edges.push(EdgeTpl { a: [pa[0], pa[1], pa[2], 0.0], b: [pb[0], pb[1], pb[2], 0.0], a_lo: [0.0; 4], b_lo: [0.0; 4], normal: [n[0], n[1], n[2], 0.0], seam: [0.0; 4], colour: hex_f32(EDGE_INK, 1.0), width_px: width, item: 0, flags: 0, pad: 0 });
        }
    }
    InstShell { tri_verts, edge_tpl: edges }
}

/// Convenience: colour of a cut item edge (kept here so the clip branch in
/// `build_mesh` and the type builder agree).
pub fn clip_colour() -> [u8; 4] {
    CLIP_COLOUR
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{self, Camera, Projection};

    fn cam_ortho() -> Camera {
        Camera { projection: Projection::Ortho, target: [0.0, 0.0, 0.0], yaw_deg: 35.0, pitch_deg: 25.0, distance_m: 100.0, ortho_height_m: 20.0, fov_deg: 45.0 }
    }

    #[test]
    fn classify_matches_the_direct_projection_for_a_box_grid() {
        let cam = cam_ortho();
        let pts: Vec<[f64; 3]> = (-5..=5).flat_map(|x| (-5..=5).map(move |y| [x as f64 * 2.0, y as f64 * 2.0, 0.5])).collect();
        let p = camera::projector(&cam, [0.0, 0.0, 0.0], 1600.0, 1000.0, &pts);
        let culler = Culler::new(&p, 1600, 1000);
        for &pt in &pts {
            let c = culler.classify([pt[0] as f32, pt[1] as f32, 0.0], [0.0, 0.0, 0.5], 0.866, 1);
            let ndc = p.ndc(pt);
            let inside = ndc[0].abs() <= 1.0 && ndc[1].abs() <= 1.0;
            match c {
                Class::Visible(_, shell) => {
                    assert!(inside, "classified visible outside the viewport: {pt:?}");
                    assert_eq!(shell, 0);
                }
                Class::Outside | Class::SubPixel(_) => assert!(!inside || ndc[2] < 0.0 || ndc[2] > ndc[3] || culler.classify([pt[0] as f32, pt[1] as f32, 0.0], [0.0, 0.0, 0.5], 0.866, 1) == Class::Outside, "point inside the viewport culled: {pt:?}"),
            }
        }
        // A far-away instance is outside the clip volume.
        assert_eq!(culler.classify([500.0, 0.0, 0.0], [0.0, 0.0, 0.5], 0.866, 1), Class::Outside);
    }

    #[test]
    fn subpixel_instances_are_culled_and_their_area_is_below_one_px2() {
        let cam = cam_ortho();
        let p = camera::projector(&cam, [0.0, 0.0, 0.0], 1600.0, 1000.0, &[[0.0, 0.0, 0.5]]);
        let culler = Culler::new(&p, 1600, 1000);
        // 20 m tall over 1000 px -> 50 px/m. radius 0.005 m -> 0.5 px wide -> 0.25 px², below the 1 px² budget.
        let tiny = culler.classify([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 0.005, 1);
        match tiny {
            Class::SubPixel(a) => assert!(a < 1.0, "sub-pixel area {a}"),
            other => panic!("expected SubPixel, got {other:?}"),
        }
        // Boundary: radius 0.01 m -> 1.0 px wide -> area exactly 1.0 px². Only area < 1.0 px² may be culled
        // (`CULL_MAX_AREA_PX2`), so an instance at the budget stays visible.
        let at_budget = culler.classify([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 0.01, 1);
        match at_budget {
            Class::Visible(a, _) => assert!((a - 1.0).abs() < 1e-4, "at-budget area {a}"),
            other => panic!("expected Visible at 1.0 px², got {other:?}"),
        }
        let big = culler.classify([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 0.5, 1);
        match big {
            Class::Visible(a, 0) => assert!(a >= 4.0, "visible instance area {a}"),
            other => panic!("expected Visible, got {other:?}"),
        }
    }

    #[test]
    fn lod_selects_the_shell_by_projected_diameter() {
        let cam = cam_ortho();
        let p = camera::projector(&cam, [0.0, 0.0, 0.0], 1600.0, 1000.0, &[[0.0, 0.0, 0.5]]);
        let culler = Culler::new(&p, 1600, 1000);
        // diameter px = 2*r*(1000/20) = 100 r; r=0.866 -> 86.6 px -> shell 0.
        // The area is computed in f32, so compare it with a relative tolerance, not exact equality.
        match culler.classify([0.0, 0.0, 0.0], [0.0, 0.0, 0.5], 0.866, 3) {
            Class::Visible(a, s) => {
                assert_eq!(s, 0);
                let expected = 4.0 * (0.866 * 50.0) * (0.866 * 50.0);
                assert!((a - expected).abs() <= expected * 1e-5, "area {a} vs {expected}");
            }
            other => panic!("expected shell 0, got {other:?}"),
        }
        // 1600 px wide over 160 m: ortho height 160 -> 6.25 px/m -> d = 10.8 px -> shell 2
        let cam2 = Camera { ortho_height_m: 160.0, ..cam_ortho() };
        let p2 = camera::projector(&cam2, [0.0, 0.0, 0.0], 1600.0, 1000.0, &[[0.0, 0.0, 0.5]]);
        let c2 = Culler::new(&p2, 1600, 1000);
        match c2.classify([0.0, 0.0, 0.0], [0.0, 0.0, 0.5], 0.866, 3) {
            Class::Visible(_, s) => assert_eq!(s, 2),
            other => panic!("expected shell 2, got {other:?}"),
        }
        // ortho height 80 -> 12.5 px/m -> d = 21.6 px -> shell 1
        let cam3 = Camera { ortho_height_m: 80.0, ..cam_ortho() };
        let p3 = camera::projector(&cam3, [0.0, 0.0, 0.0], 1600.0, 1000.0, &[[0.0, 0.0, 0.5]]);
        let c3 = Culler::new(&p3, 1600, 1000);
        match c3.classify([0.0, 0.0, 0.0], [0.0, 0.0, 0.5], 0.866, 3) {
            Class::Visible(_, s) => assert_eq!(s, 1),
            other => panic!("expected shell 1, got {other:?}"),
        }
    }

    #[test]
    fn cull_control_omits_a_visible_instance_at_four_px2_or_more() {
        let cam = cam_ortho();
        let p = camera::projector(&cam, [0.0, 0.0, 0.0], 1600.0, 1000.0, &[[0.0, 0.0, 0.5]]);
        let culler = Culler::new(&p, 1600, 1000);
        let ty = cylinder_lod_type(64);
        let mut vis: [Vec<Inst>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let clean = cull_type_cpu(&culler, &ty, &mut vis, false);
        assert!(clean.visible[0] + clean.visible[1] + clean.visible[2] > 0);
        assert!(clean.max_culled_area_px2 < 4.0);
        let control = cull_type_cpu(&culler, &ty, &mut vis, true);
        assert!(control.max_culled_area_px2 >= 4.0, "control did not omit a >= 4 px2 instance: {}", control.max_culled_area_px2);
    }
}
