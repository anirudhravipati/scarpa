//! Scarpa kernel spike — tiny C ABI over OCCT 8.0.2 (B-rep, LGPL-2.1 + OCCT
//! exception) and Manifold 4.0.0 (mesh CSG, Apache-2.0), called from Blood
//! through an `extern service` boundary (the same pattern the viewer uses).
//!
//! Exported C entry points (see `spikes/kernel/blood/kernel_probe.blood.txt`):
//!
//!   KernelMeasure scarpa_kernel_spike_occt_boolean(const KernelBox*, const KernelCylinder*)
//!   KernelMeasure scarpa_kernel_spike_occt_loft(const KernelLoft*)
//!   i32 scarpa_kernel_spike_manifold_run(req_ptr, req_len, out_ptr, out_len)
//!   i32 scarpa_kernel_spike_versions(out_ptr, out_len)
//!
//! `KernelMeasure` is `#[repr(C)]`: { status: i32, faces: i32, volume: f64, area: f64 }.
//! A `@repr(C)` struct argument in Blood is passed as `const S *`; a struct
//! return is by value (verified against Blood 0.0.23 before building this).
//! `[u8]` buffer arguments are `(ptr, size_t)` pairs.
//!
//! Status codes (KernelMeasure.status):
//!    0  ok, valid solid, measured
//!    1  kernel produced a shape BRepCheck_Analyzer does not accept as valid
//!   -1  OCCT boolean not done
//!   -2  OCCT loft not done
//!   -3  OCCT null shape
//!   -4  OCCT threw Standard_Failure, or the wrapper panicked
//!   -5  bad argument (non-positive radius/height, inverted min/max)
//!   -6  Manifold: bad request (bad op, bad length, non-positive size/radius)
//!   -7  Manifold: output buffer too small / null buffer
//!   -8  Manifold: result empty or invalid, or the wrapper panicked

use std::panic::catch_unwind;
use std::slice;

/// Axis-aligned box, metres. `min_*` must be below `max_*`.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct KernelBox {
    pub min_x: f64,
    pub min_y: f64,
    pub min_z: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub max_z: f64,
}

/// Vertical cylinder along +Z from `z0` to `z1`, centred on (cx, cy).
#[repr(C)]
#[derive(Copy, Clone)]
pub struct KernelCylinder {
    pub cx: f64,
    pub cy: f64,
    pub z0: f64,
    pub z1: f64,
    pub radius: f64,
}

/// Ruled loft between two horizontal circles centred on the Z axis.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct KernelLoft {
    pub radius_bottom: f64,
    pub radius_top: f64,
    pub z_bottom: f64,
    pub z_top: f64,
}

/// What the kernel measured. `status == 0` means the kernel produced a valid
/// solid; any other value is a refusal (negative) or an invalid shape (1).
#[repr(C)]
#[derive(Copy, Clone)]
pub struct KernelMeasure {
    pub status: i32,
    pub faces: i32,
    pub volume: f64,
    pub area: f64,
}

impl KernelMeasure {
    fn refused(status: i32) -> Self {
        KernelMeasure { status, faces: 0, volume: 0.0, area: 0.0 }
    }
}

extern "C" {
    fn occt_shim_version() -> i32;
    fn occt_shim_box_minus_cylinder(
        min_x: f64,
        min_y: f64,
        min_z: f64,
        max_x: f64,
        max_y: f64,
        max_z: f64,
        cx: f64,
        cy: f64,
        z0: f64,
        z1: f64,
        radius: f64,
        out_status: *mut i32,
        out_faces: *mut i32,
        out_volume: *mut f64,
        out_area: *mut f64,
    );
    fn occt_shim_loft_frustum(
        radius_bottom: f64,
        radius_top: f64,
        z_bottom: f64,
        z_top: f64,
        out_status: *mut i32,
        out_faces: *mut i32,
        out_volume: *mut f64,
        out_area: *mut f64,
    );
}

// ---------------------------------------------------------------- OCCT 8 ---

/// OCCT 8.0.2 B-rep: `box` minus a through-cylinder (`cyl`).
#[no_mangle]
pub extern "C" fn scarpa_kernel_spike_occt_boolean(
    box_: *const KernelBox,
    cylinder: *const KernelCylinder,
) -> KernelMeasure {
    if box_.is_null() || cylinder.is_null() {
        return KernelMeasure::refused(-5);
    }
    let b = unsafe { *box_ };
    let c = unsafe { *cylinder };
    match catch_unwind(|| {
        let mut status = -4;
        let mut faces = 0;
        let mut volume = 0.0;
        let mut area = 0.0;
        unsafe {
            occt_shim_box_minus_cylinder(
                b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z, c.cx, c.cy, c.z0, c.z1,
                c.radius, &mut status, &mut faces, &mut volume, &mut area,
            );
        }
        KernelMeasure { status, faces, volume, area }
    }) {
        Ok(measure) => measure,
        Err(_) => KernelMeasure::refused(-4),
    }
}

/// OCCT 8.0.2 B-rep: ruled loft between two horizontal circles (cone frustum).
#[no_mangle]
pub extern "C" fn scarpa_kernel_spike_occt_loft(loft: *const KernelLoft) -> KernelMeasure {
    if loft.is_null() {
        return KernelMeasure::refused(-5);
    }
    let l = unsafe { *loft };
    match catch_unwind(|| {
        let mut status = -4;
        let mut faces = 0;
        let mut volume = 0.0;
        let mut area = 0.0;
        unsafe {
            occt_shim_loft_frustum(
                l.radius_bottom,
                l.radius_top,
                l.z_bottom,
                l.z_top,
                &mut status,
                &mut faces,
                &mut volume,
                &mut area,
            );
        }
        KernelMeasure { status, faces, volume, area }
    }) {
        Ok(measure) => measure,
        Err(_) => KernelMeasure::refused(-4),
    }
}

// ------------------------------------------------------------- Manifold 4 ---

/// Manifold 4.0.0 (mesh CSG), the `[u8]` buffer channel.
///
/// Request: exactly 48 bytes, little-endian:
///   u32 op         1 = `boolean_box_minus_prism`
///   u32 sides      prism side count (3..=4096), vertices at circumradius `radius`
///   f64 size_x     box X size, centred on the origin
///   f64 size_y     box Y size, centred on the origin
///   f64 size_z     box Z size, centred on the origin
///   f64 radius     prism circumradius
///   f64 height     prism height, centred on the origin (pass height > size_z to pierce)
///
/// Reply: 32 bytes written into `out`, little-endian:
///   i32 status     0 = ok
///   i32 genus      topology genus of the manifold result
///   f64 volume
///   f64 area
///   u64 triangles
///
/// Returns the number of bytes written (32), or a negative status
/// (-6 bad request, -7 bad output buffer, -8 empty/invalid result).
#[no_mangle]
pub extern "C" fn scarpa_kernel_spike_manifold_run(
    request: *const u8,
    request_len: usize,
    out: *mut u8,
    out_len: usize,
) -> i32 {
    if request.is_null() || out.is_null() {
        return -6;
    }
    let request_bytes = unsafe { slice::from_raw_parts(request, request_len) };
    match catch_unwind(|| manifold_run_bytes(request_bytes)) {
        Ok(Ok(reply)) => {
            if out_len < reply.len() {
                return -7;
            }
            unsafe {
                std::ptr::copy_nonoverlapping(reply.as_ptr(), out, reply.len());
            }
            reply.len() as i32
        }
        Ok(Err(status)) => status,
        Err(_) => -8,
    }
}

fn read_u32_le(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn read_f64_le(bytes: &[u8], at: usize) -> f64 {
    f64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

fn manifold_run_bytes(request: &[u8]) -> Result<[u8; 32], i32> {
    if request.len() != 48 {
        return Err(-6);
    }
    let op = read_u32_le(request, 0);
    if op != 1 {
        return Err(-6);
    }
    let sides = read_u32_le(request, 4);
    let size_x = read_f64_le(request, 8);
    let size_y = read_f64_le(request, 16);
    let size_z = read_f64_le(request, 24);
    let radius = read_f64_le(request, 32);
    let height = read_f64_le(request, 40);
    if !(size_x > 0.0 && size_y > 0.0 && size_z > 0.0 && radius > 0.0 && height > 0.0) {
        return Err(-6);
    }
    if !(3..=4096).contains(&sides) {
        return Err(-6);
    }

    let box_part = manifold3d::Manifold::cube(size_x, size_y, size_z, true);
    let prism = manifold3d::Manifold::cylinder(height, radius, radius, sides as i32, true);
    let result = box_part.difference(&prism);
    if result.is_empty() {
        return Err(-8);
    }
    let volume = result.volume();
    let area = result.surface_area();
    let triangles = result.num_tri();
    let genus = result.genus();
    if !volume.is_finite() || !area.is_finite() || !(volume > 0.0) {
        return Err(-8);
    }
    let mut reply = [0u8; 32];
    reply[0..4].copy_from_slice(&0i32.to_le_bytes());
    reply[4..8].copy_from_slice(&genus.to_le_bytes());
    reply[8..16].copy_from_slice(&volume.to_le_bytes());
    reply[16..24].copy_from_slice(&area.to_le_bytes());
    reply[24..32].copy_from_slice(&(triangles as u64).to_le_bytes());
    Ok(reply)
}

// ---------------------------------------------------------------- versions ---

/// Writes `"occt=8.0.2 manifold=4.0.0 manifold3d=0.5.1 manifold3d-sys=4.0.1"`.
/// Returns the number of bytes written, or a negative status.
#[no_mangle]
pub extern "C" fn scarpa_kernel_spike_versions(out: *mut u8, out_len: usize) -> i32 {
    if out.is_null() {
        return -7;
    }
    let encoded = unsafe { occt_shim_version() };
    let occt = format!(
        "{}.{}.{}",
        encoded / 10000,
        (encoded / 100) % 100,
        encoded % 100
    );
    let text = format!(
        "occt={occt} manifold=4.0.0 manifold3d=0.5.1 manifold3d-sys=4.0.1"
    );
    let bytes = text.as_bytes();
    if out_len <= bytes.len() {
        return -7;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
        *out.add(bytes.len()) = 0;
    }
    bytes.len() as i32
}
