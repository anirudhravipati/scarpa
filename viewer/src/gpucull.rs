//! RQ-171 GPU compute cull path: the compute shaders that classify each
//! instance of a large instanced type with the same clip test, sub-pixel
//! floor and LOD-shell choice as `instancing::Culler::classify` on the CPU,
//! compact the visible instance indices per LOD shell IN ASCENDING INSTANCE
//! INDEX ORDER (the CPU cull's order, so the draw list is identical and the
//! rendered frame is byte-identical to the CPU path), and write the indirect
//! draw arguments the render pass consumes with `draw_indirect`.
//!
//! Only types whose instance count is at or above the MEASURED threshold
//! (`instancing::GPU_CULL_THRESHOLD`, recorded by bench mode "gpucull") take
//! this path; below it the CPU cull + direct draw stays in use.

use crate::instancing::{Culler, InstType, CULL_MAX_AREA_PX2, LOD_MIN_PX};
use bytemuck::{Pod, Zeroable};

/// Instances per workgroup of the cull shader. The compacted lists are built
/// block by block: each block counts its visible instances per shell, a
/// single-invocation scan turns the block counts into exclusive offsets, and
/// each block writes its instances at offset + in-block rank. Because blocks
/// and the in-block order are by ascending instance index, the compacted
/// list equals the CPU cull's list element for element.
pub const BLOCK: u32 = 256;

/// The compute shader. Four entry points run in order in the frame's command
/// encoder before the render passes:
///   `cs_classify` — `BLOCK` invocations per workgroup classify every
///                   instance and record its shell (0..2, 3 = culled) in
///                   `tmp`, and write the workgroup's per-shell counts;
///   `cs_scan`     — one invocation prefix-sums the workgroup counts into
///                   `offsets` (exclusive per block, totals in the last row);
///   `cs_scatter`  — `BLOCK` invocations per workgroup compute the in-block
///                   per-shell rank and write each visible instance index at
///                   `offsets[block][shell] + rank` in its shell's list;
///   `cs_finish`   — one invocation copies each shell's total into the
///                   triangle and edge `DrawIndirect` records (vertex counts
///                   come from the type uniform).
/// The arithmetic in `classify` is the same operation order as
/// `Culler::classify` so the visible set is identical to the CPU cull.
pub const CULL_SHADER: &str = r#"
// Same layout as `instancing::Inst` (32 bytes): the origin double-float
// (`origin` + `origin_lo`) and the item index; the cull reads `origin` only.
struct InstG {
    origin: vec3<f32>,
    item: u32,
    origin_lo: vec3<f32>,
    pad: u32,
};

struct CullU {
    rows: array<vec4<f32>, 4>,
    row_len: vec4<f32>,
    w_px: f32,
    h_px: f32,
    n: u32,
    shells: u32,
    centre: vec4<f32>,
    lod: vec4<f32>,
    vc_tri: vec4<u32>,
    vc_edge: vec4<u32>,
};

@group(0) @binding(0) var<uniform> U: CullU;
@group(0) @binding(1) var<storage, read> insts: array<InstG>;
@group(0) @binding(2) var<storage, read_write> vis0: array<u32>;
@group(0) @binding(3) var<storage, read_write> vis1: array<u32>;
@group(0) @binding(4) var<storage, read_write> vis2: array<u32>;
@group(0) @binding(5) var<storage, read_write> args: array<u32>;
@group(0) @binding(6) var<storage, read_write> tmp: array<u32>;
@group(0) @binding(7) var<storage, read_write> counts: array<u32>;
@group(0) @binding(8) var<storage, read_write> offsets: array<u32>;

fn blocks() -> u32 {
    return (U.n + 255u) / 256u;
}

// Same clip test, sub-pixel floor and shell choice as Culler::classify.
fn classify(i: u32) -> u32 {
    let o = insts[i].origin;
    let p = vec4<f32>(o.x + U.centre.x, o.y + U.centre.y, o.z + U.centre.z, 1.0);
    var c = vec4<f32>(0.0);
    for (var r = 0u; r < 4u; r = r + 1u) {
        let row = U.rows[r];
        c[r] = ((row.x * p.x + row.y * p.y) + row.z * p.z) + row.w * p.w;
    }
    let radius = U.centre.w;
    let rx = radius * U.row_len.x;
    let ry = radius * U.row_len.y;
    let rz = radius * U.row_len.z;
    let rw = radius * U.row_len.w;
    if (c.w + rw <= 0.0) { return 3u; }
    let wh = c.w + rw;
    if (c.x - rx > wh || c.x + rx < -wh) { return 3u; }
    if (c.y - ry > wh || c.y + ry < -wh) { return 3u; }
    if (c.z - rz > wh || c.z + rz < -rw) { return 3u; }
    let denom = max(c.w, 0.0001);
    let rx_px = rx / denom * (U.w_px * 0.5);
    let ry_px = ry / denom * (U.h_px * 0.5);
    let area = 4.0 * rx_px * ry_px;
    if (area < U.lod.z) { return 3u; }
    let d_px = 2.0 * rx / denom * (U.w_px * 0.5);
    var shell: u32 = 2u;
    if (d_px >= U.lod.y) { shell = 1u; }
    if (d_px >= U.lod.x) { shell = 0u; }
    let max_shell = max(U.shells, 1u) - 1u;
    if (shell > max_shell) { shell = max_shell; }
    return shell;
}

var<workgroup> cnt: array<atomic<u32>, 3>;

@compute @workgroup_size(256)
fn cs_classify(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>, @builtin(workgroup_id) wid: vec3<u32>) {
    if (lid.x < 3u) {
        atomicStore(&cnt[lid.x], 0u);
    }
    workgroupBarrier();
    let i = gid.x;
    var sh = 3u;
    if (i < U.n) {
        sh = classify(i);
        tmp[i] = sh;
        if (sh < 3u) {
            atomicAdd(&cnt[sh], 1u);
        }
    }
    workgroupBarrier();
    if (lid.x == 0u) {
        for (var s = 0u; s < 3u; s = s + 1u) {
            counts[wid.x * 4u + s] = atomicLoad(&cnt[s]);
        }
    }
}

@compute @workgroup_size(1)
fn cs_scan() {
    let nb = blocks();
    var a0 = 0u;
    var a1 = 0u;
    var a2 = 0u;
    for (var b = 0u; b < nb; b = b + 1u) {
        offsets[b * 4u] = a0;
        offsets[b * 4u + 1u] = a1;
        offsets[b * 4u + 2u] = a2;
        a0 = a0 + counts[b * 4u];
        a1 = a1 + counts[b * 4u + 1u];
        a2 = a2 + counts[b * 4u + 2u];
    }
    offsets[nb * 4u] = a0;
    offsets[nb * 4u + 1u] = a1;
    offsets[nb * 4u + 2u] = a2;
}

var<workgroup> tsh: array<u32, 256>;
var<workgroup> rk: array<u32, 768>;

@compute @workgroup_size(256)
fn cs_scatter(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>, @builtin(workgroup_id) wid: vec3<u32>) {
    let i = gid.x;
    if (i < U.n) {
        tsh[lid.x] = tmp[i];
    } else {
        tsh[lid.x] = 3u;
    }
    workgroupBarrier();
    if (lid.x == 0u) {
        var a0 = 0u;
        var a1 = 0u;
        var a2 = 0u;
        for (var j = 0u; j < 256u; j = j + 1u) {
            let s = tsh[j];
            rk[j] = a0;
            rk[256u + j] = a1;
            rk[512u + j] = a2;
            if (s == 0u) { a0 = a0 + 1u; }
            if (s == 1u) { a1 = a1 + 1u; }
            if (s == 2u) { a2 = a2 + 1u; }
        }
    }
    workgroupBarrier();
    if (i < U.n) {
        let s = tsh[lid.x];
        if (s == 0u) {
            vis0[offsets[wid.x * 4u] + rk[lid.x]] = i;
        } else if (s == 1u) {
            vis1[offsets[wid.x * 4u + 1u] + rk[256u + lid.x]] = i;
        } else if (s == 2u) {
            vis2[offsets[wid.x * 4u + 2u] + rk[512u + lid.x]] = i;
        }
    }
}

@compute @workgroup_size(1)
fn cs_finish() {
    let tot = blocks() * 4u;
    for (var s = 0u; s < 3u; s = s + 1u) {
        let c = offsets[tot + s];
        let base = 8u * s;
        args[base + 0u] = U.vc_tri[s];
        args[base + 1u] = c;
        args[base + 2u] = 0u;
        args[base + 3u] = 0u;
        args[base + 4u] = U.vc_edge[s];
        args[base + 5u] = c;
        args[base + 6u] = 0u;
        args[base + 7u] = 0u;
    }
}
"#;

/// The per-type compute uniform (160 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct CullU {
    pub rows: [[f32; 4]; 4],
    pub row_len: [f32; 4],
    pub w_px: f32,
    pub h_px: f32,
    pub n: u32,
    pub shells: u32,
    /// xyz local bounding-sphere centre, w radius (metres).
    pub centre: [f32; 4],
    /// x shell-0 px threshold, y shell-1 px threshold, z minimum area px².
    pub lod: [f32; 4],
    /// Vertex count of each shell's triangle draw (shells 0..3).
    pub vc_tri: [u32; 4],
    /// Vertex count of each shell's edge draw (template edges x 6).
    pub vc_edge: [u32; 4],
}

impl CullU {
    pub fn new(culler: &Culler, ty: &InstType, shells: u32, vc_tri: [u32; 4], vc_edge: [u32; 4]) -> CullU {
        CullU {
            rows: culler.rows,
            row_len: culler.row_len,
            w_px: culler.w_px,
            h_px: culler.h_px,
            n: ty.instances.len() as u32,
            shells,
            centre: [ty.centre[0], ty.centre[1], ty.centre[2], ty.radius],
            lod: [LOD_MIN_PX[0], LOD_MIN_PX[1], CULL_MAX_AREA_PX2 as f32, 0.0],
            vc_tri,
            vc_edge,
        }
    }
}

/// The bytes of one `wgpu::util::DrawIndirectArgs` record: vertex count,
/// instance count, first vertex, first instance. The args buffer holds 3
/// shells x 2 records (triangle draw then edge draw) = 96 bytes.
pub const ARGS_BYTES: u64 = 3 * 2 * 16;

/// Workgroups needed to classify `n` instances.
pub fn blocks(n: u32) -> u32 {
    (n + BLOCK - 1) / BLOCK
}

/// Bytes of the per-instance shell scratch buffer (`tmp`).
pub fn tmp_bytes(n: u32) -> u64 {
    (n as u64) * 4
}

/// Bytes of the workgroup count buffer (`counts`), 4 u32 per workgroup.
pub fn counts_bytes(n: u32) -> u64 {
    (blocks(n).max(1) as u64) * 16
}

/// Bytes of the block-offset buffer (`offsets`): `blocks + 1` rows of 4 u32
/// (the last row holds the per-shell totals).
pub fn offsets_bytes(n: u32) -> u64 {
    ((blocks(n) + 1) as u64) * 16
}

/// The result of reading back one GPU-culled type after a frame: the
/// indirect args records (3 shells x [tri, edge] x 4 u32 words) and the
/// compacted visible instance indices per shell (ascending instance index).
pub struct GpuCullReadback {
    pub args: Vec<u32>,
    pub visible: [Vec<u32>; 3],
}

/// Read `len_u32` u32 words from the start of `src` (offset `src_offset`)
/// through a MAP_READ staging buffer. Blocks until the copy is done.
pub fn read_u32(device: &wgpu::Device, queue: &wgpu::Queue, src: &wgpu::Buffer, src_offset: u64, len_u32: usize) -> Result<Vec<u32>, String> {
    if len_u32 == 0 {
        return Ok(Vec::new());
    }
    let size = (len_u32 * 4) as u64;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpucull-readback"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("gpucull-readback") });
    enc.copy_buffer_to_buffer(src, src_offset, &staging, 0, size);
    let idx = queue.submit(std::iter::once(enc.finish()));
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = device.poll(wgpu::PollType::Wait { submission_index: idx, timeout: None });
    rx.recv().map_err(|_| "gpucull readback channel closed".to_string())?.map_err(|e| format!("gpucull map failed: {e}"))?;
    let out: Vec<u32> = {
        let data = slice.get_mapped_range().map_err(|e| format!("gpucull range: {e}"))?;
        data.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
    };
    staging.unmap();
    Ok(out)
}
