//! Camera math — the same projection the Blood camera module and the CPU
//! pick truth use (`src/viewer_camera.blood`), evaluated in f64 and handed to
//! the GPU as f32 matrices. Yaw 0 looks from -Y toward +Y; the axonometric
//! octant is yaw 45, pitch 30. Pitch clamps at +/-89 deg.

pub const PITCH_LIMIT_DEG: f64 = 89.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Projection {
    Ortho,
    Perspective,
}

#[derive(Clone, Debug)]
pub struct Camera {
    pub projection: Projection,
    pub target: [f64; 3],
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub distance_m: f64,
    pub ortho_height_m: f64,
    pub fov_deg: f64,
}

#[derive(Clone, Debug)]
pub struct Basis {
    pub forward: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
}

pub fn deg2rad(d: f64) -> f64 {
    d * std::f64::consts::PI / 180.0
}

pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn normalize(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt();
    if l <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    [a[0] / l, a[1] / l, a[2] / l]
}

pub fn eye_offset_direction(yaw_deg: f64, pitch_deg: f64) -> [f64; 3] {
    let yaw = deg2rad(yaw_deg);
    let pitch = deg2rad(pitch_deg.clamp(-PITCH_LIMIT_DEG, PITCH_LIMIT_DEG));
    let cp = pitch.cos();
    [cp * yaw.sin(), -cp * yaw.cos(), pitch.sin()]
}

pub fn basis(cam: &Camera) -> Basis {
    let off = eye_offset_direction(cam.yaw_deg, cam.pitch_deg);
    let forward = [-off[0], -off[1], -off[2]];
    let right = normalize(cross(forward, [0.0, 0.0, 1.0]));
    let up = normalize(cross(right, forward));
    Basis { forward, right, up }
}

pub fn eye_world(cam: &Camera) -> [f64; 3] {
    let off = eye_offset_direction(cam.yaw_deg, cam.pitch_deg);
    [cam.target[0] + off[0] * cam.distance_m, cam.target[1] + off[1] * cam.distance_m, cam.target[2] + off[2] * cam.distance_m]
}

/// World point (absolute metres) projected to logical viewport pixels;
/// `None` when a perspective point lies at or behind the eye plane.
pub fn project_px(cam: &Camera, vp_w: f64, vp_h: f64, world: [f64; 3]) -> Option<(f64, f64, f64)> {
    let b = basis(cam);
    let rel = [world[0] - cam.target[0], world[1] - cam.target[1], world[2] - cam.target[2]];
    let xr = dot(rel, b.right);
    let yu = dot(rel, b.up);
    let zf = dot(rel, b.forward);
    let depth = cam.distance_m + zf;
    match cam.projection {
        Projection::Ortho => {
            let scale = vp_h / cam.ortho_height_m;
            Some((vp_w * 0.5 + xr * scale, vp_h * 0.5 - yu * scale, depth))
        }
        Projection::Perspective => {
            if depth <= 1e-9 {
                return None;
            }
            let focal = (vp_h * 0.5) / deg2rad(cam.fov_deg).mul_tan_half();
            Some((vp_w * 0.5 + xr * focal / depth, vp_h * 0.5 - yu * focal / depth, depth))
        }
    }
}

trait TanHalf {
    fn mul_tan_half(self) -> f64;
}
impl TanHalf for f64 {
    fn mul_tan_half(self) -> f64 {
        (self * 0.5).tan()
    }
}

/// Column-major 4x4 matrix (the layout WGSL `mat4x4<f32>` expects).
#[derive(Clone, Copy, Debug)]
pub struct Mat4 {
    pub cols: [[f32; 4]; 4],
}

impl Mat4 {
    /// Multiply a row-major matrix with a column vector.
    pub fn mul_vec(&self, v: [f64; 4]) -> [f64; 4] {
        let mut out = [0.0f64; 4];
        for row in 0..4 {
            out[row] = self.cols[0][row] as f64 * v[0] + self.cols[1][row] as f64 * v[1] + self.cols[2][row] as f64 * v[2] + self.cols[3][row] as f64 * v[3];
        }
        out
    }
}

/// The projection plus the depth range chosen from the scene geometry.
#[derive(Clone, Debug)]
pub struct Projector {
    pub camera: Camera,
    pub basis: Basis,
    pub eye: [f64; 3],
    pub origin: [f64; 3],
    pub matrix: Mat4,
    pub near: f64,
    pub far: f64,
    pub vp_w: f64,
    pub vp_h: f64,
}

/// Projection matrix for positions relative to `origin` (metres). Depth is
/// linear in view distance for ortho; standard 1/w perspective for
/// perspective. Near/far are chosen from the vertex depth range so depth
/// precision stays tight.
pub fn projector(cam: &Camera, origin: [f64; 3], vp_w: f64, vp_h: f64, rel_points: &[[f64; 3]]) -> Projector {
    let b = basis(cam);
    let eye = eye_world(cam);
    let mut t_min = f64::INFINITY;
    let mut t_max = f64::NEG_INFINITY;
    for p in rel_points {
        let world = [origin[0] + p[0], origin[1] + p[1], origin[2] + p[2]];
        let d = [world[0] - cam.target[0], world[1] - cam.target[1], world[2] - cam.target[2]];
        let t = cam.distance_m + dot(d, b.forward);
        if t < t_min {
            t_min = t;
        }
        if t > t_max {
            t_max = t;
        }
    }
    if !(t_min.is_finite() && t_max.is_finite()) {
        t_min = cam.distance_m - 1.0;
        t_max = cam.distance_m + 1.0;
    }
    let span = (t_max - t_min).max(1.0);
    let (near, far) = match cam.projection {
        Projection::Ortho => (t_min - span * 0.25 - 0.5, t_max + span * 0.25 + 0.5),
        Projection::Perspective => {
            let mut n = if t_min > 0.0 { t_min - span * 0.05 - 0.05 } else { 0.05 };
            if n < 0.005 {
                n = 0.005;
            }
            let f = t_max + span * 0.05 + 0.5;
            (n, f.max(n + 0.5))
        }
    };
    // Rows of the clip matrix applied to rel = world - origin.
    // d = world - target = rel + (origin - target) = rel + v
    let v = [origin[0] - cam.target[0], origin[1] - cam.target[1], origin[2] - cam.target[2]];
    let rv = dot(b.right, v);
    let uv = dot(b.up, v);
    let fv = dot(b.forward, v);
    let mut rows = [[0.0f64; 4]; 4];
    match cam.projection {
        Projection::Ortho => {
            let scale = vp_h / cam.ortho_height_m;
            let kx = 2.0 * scale / vp_w;
            let ky = 2.0 * scale / vp_h;
            let kz = 1.0 / (far - near);
            rows[0] = [b.right[0] * kx, b.right[1] * kx, b.right[2] * kx, rv * kx];
            rows[1] = [b.up[0] * ky, b.up[1] * ky, b.up[2] * ky, uv * ky];
            rows[2] = [
                b.forward[0] * kz,
                b.forward[1] * kz,
                b.forward[2] * kz,
                (cam.distance_m + fv - near) * kz,
            ];
            rows[3] = [0.0, 0.0, 0.0, 1.0];
        }
        Projection::Perspective => {
            let focal = (vp_h * 0.5) / (deg2rad(cam.fov_deg) * 0.5).tan();
            let kx = 2.0 * focal / vp_w;
            let ky = 2.0 * focal / vp_h;
            let kz = far / (far - near);
            rows[0] = [b.right[0] * kx, b.right[1] * kx, b.right[2] * kx, rv * kx];
            rows[1] = [b.up[0] * ky, b.up[1] * ky, b.up[2] * ky, uv * ky];
            rows[2] = [
                b.forward[0] * kz,
                b.forward[1] * kz,
                b.forward[2] * kz,
                (cam.distance_m + fv - near) * kz,
            ];
            rows[3] = [b.forward[0], b.forward[1], b.forward[2], cam.distance_m + fv];
        }
    }
    let mut cols = [[0.0f32; 4]; 4];
    for col in 0..4 {
        for row in 0..4 {
            cols[col][row] = rows[row][col] as f32;
        }
    }
    Projector { camera: cam.clone(), basis: b, eye, origin, matrix: Mat4 { cols }, near, far, vp_w, vp_h }
}

impl Projector {
    /// NDC of a relative point (x, y in [-1, 1], z in [0, 1], w).
    pub fn ndc(&self, rel: [f64; 3]) -> [f64; 4] {
        self.matrix.mul_vec([rel[0], rel[1], rel[2], 1.0])
    }

    pub fn is_perspective(&self) -> bool {
        matches!(self.camera.projection, Projection::Perspective)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ortho_projection_matches_the_blood_formula() {
        let cam = Camera {
            projection: Projection::Ortho,
            target: [10.0, 20.0, 5.0],
            yaw_deg: 45.0,
            pitch_deg: 30.0,
            distance_m: 60.0,
            ortho_height_m: 10.0,
            fov_deg: 45.0,
        };
        let world = [12.0, 18.5, 6.25];
        let toward_camera = [-0.45, 0.45, -0.30];
        let away = [0.45, -0.45, 0.30];
        // The projector's near/far range is chosen from the scene vertices it
        // is given; pass the points the test measures (production passes every
        // packed vertex).
        let vertices = [[0.0, 0.0, 0.0], world, [world[0] + toward_camera[0], world[1] + toward_camera[1], world[2] + toward_camera[2]], [world[0] + away[0], world[1] + away[1], world[2] + away[2]]];
        let p = projector(&cam, [0.0, 0.0, 0.0], 1600.0, 1000.0, &vertices);
        let (px, py, depth) = project_px(&cam, 1600.0, 1000.0, world).unwrap();
        let clip = p.ndc(world);
        let ndc_x = clip[0] / clip[3];
        let ndc_y = clip[1] / clip[3];
        let ndc_z = clip[2] / clip[3];
        assert!((ndc_x * 0.5 + 0.5) * 1600.0 - px < 1e-3);
        assert!((0.5 - ndc_y * 0.5) * 1000.0 - py < 1e-3);
        assert!(ndc_z >= 0.0 && ndc_z <= 1.0);
        // A point nearer the eye has a smaller view depth and smaller ndc z.
        let p_near = [world[0] - p.basis.forward[0], world[1] - p.basis.forward[1], world[2] - p.basis.forward[2]];
        let (_, _, d_near) = project_px(&cam, 1600.0, 1000.0, p_near).unwrap();
        assert!(d_near < depth);
        let p_far = [world[0] + p.basis.forward[0], world[1] + p.basis.forward[1], world[2] + p.basis.forward[2]];
        let (_, _, d_far) = project_px(&cam, 1600.0, 1000.0, p_far).unwrap();
        assert!(d_far > depth);
        let z_near = p.ndc(p_far);
        // farther from the eye = larger depth = larger ndc z (ortho is linear)
        assert!(z_near[2] / z_near[3] > ndc_z);
    }

    #[test]
    fn perspective_projection_matches_the_pinhole_formula_and_clips_behind_the_eye() {
        let cam = Camera {
            projection: Projection::Perspective,
            target: [0.0, 0.0, 0.0],
            yaw_deg: 20.0,
            pitch_deg: 15.0,
            distance_m: 30.0,
            ortho_height_m: 0.0,
            fov_deg: 45.0,
        };
        let world = [1.5, -2.0, 0.75];
        let p = projector(&cam, [0.0, 0.0, 0.0], 1600.0, 1000.0, &[[0.0, 0.0, 0.0], world]);
        let (px, py, depth) = project_px(&cam, 1600.0, 1000.0, world).unwrap();
        let clip = p.ndc(world);
        assert!((clip[0] / clip[3] * 0.5 + 0.5) * 1600.0 - px < 1e-3);
        assert!((0.5 - clip[1] / clip[3] * 0.5) * 1000.0 - py < 1e-3);
        assert!((clip[3] - depth).abs() < 1e-3);
        let z = clip[2] / clip[3];
        assert!(z > 0.0 && z < 1.0);
        // A point behind the eye does not project and has w <= 0.
        let eye = eye_world(&cam);
        let off = eye_offset_direction(cam.yaw_deg, cam.pitch_deg);
        // A point beyond the eye, on the far side of it from the target: depth = distance - 2*distance < 0.
        let behind = [cam.target[0] + off[0] * cam.distance_m * 2.0, cam.target[1] + off[1] * cam.distance_m * 2.0, cam.target[2] + off[2] * cam.distance_m * 2.0];
        assert!(project_px(&cam, 1600.0, 1000.0, behind).is_none());
        assert!(p.ndc(behind)[3] <= 0.0);
    }
}

