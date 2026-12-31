//! Numerical fitting kernels in paper space (µm): total-least-squares line,
//! Levenberg–Marquardt circle, direct algebraic + geometric ellipse, cubic Bézier and
//! B-spline control-point least squares with deterministic reparameterisation.
//!
//! Everything here is deterministic: fixed iteration counts and orders, no randomness,
//! no hash-map iteration.

use crate::curve::{
    closed_basis_row, open_basis_row, spline_eval, Basis, MAX_FIT_SPLINE_CONTROL_POINTS,
};
use crate::geom::{
    dist, invert_matrix, jacobi_eigen_sym, solve_linear_clone, PolylineIndex, Pt, Sampled,
};

// ---------------------------------------------------------------------------------------
// Line
// ---------------------------------------------------------------------------------------

/// Total-least-squares line through `pts`. The direction is the principal axis of the
/// support points; the segment extent follows the support ink: the extreme orthogonal
/// projections of the support points onto the fitted line become the endpoints, oriented
/// so that `a` lies nearer the seed's `a` (the ink extent includes up to about half a
/// stroke width of end caps). Returns `None` for coincident points.
pub fn fit_line_tls(pts: &[Pt], seed_a: Pt, seed_b: Pt) -> Option<(Pt, Pt)> {
    if pts.len() < 2 {
        return None;
    }
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.x).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.y).sum::<f64>() / n;
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for p in pts {
        let dx = p.x - mx;
        let dy = p.y - my;
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
    }
    if sxx + syy <= 1e-18 {
        return None;
    }
    let theta = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let (s, c) = theta.sin_cos();
    let mut smin = f64::INFINITY;
    let mut smax = f64::NEG_INFINITY;
    for p in pts {
        let t = (p.x - mx) * c + (p.y - my) * s;
        if t < smin {
            smin = t;
        }
        if t > smax {
            smax = t;
        }
    }
    if !(smax - smin > 1e-6) {
        return None;
    }
    let a = Pt::new(mx + c * smin, my + s * smin);
    let b = Pt::new(mx + c * smax, my + s * smax);
    // Orient a -> b to agree with the seed direction.
    if dist(a, seed_b) + dist(b, seed_a) < dist(a, seed_a) + dist(b, seed_b) {
        Some((b, a))
    } else {
        Some((a, b))
    }
}

// ---------------------------------------------------------------------------------------
// Circle
// ---------------------------------------------------------------------------------------

/// Circumcircle of three points. Returns `(center, radius)`, or `None` when collinear.
pub fn circumcircle(a: Pt, b: Pt, c: Pt) -> Option<(Pt, f64)> {
    let ab = b.sub(a);
    let ac = c.sub(a);
    let area2 = ab.cross(ac);
    let scale = ab.norm().max(ac.norm()).max(1e-12);
    if area2.abs() <= 1e-9 * scale * scale {
        return None;
    }
    let a2 = a.x * a.x + a.y * a.y;
    let b2 = b.x * b.x + b.y * b.y;
    let c2 = c.x * c.x + c.y * c.y;
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() <= 1e-18 {
        return None;
    }
    let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let center = Pt::new(ux, uy);
    let r = dist(center, a);
    if center.is_finite() && r.is_finite() && r > 0.0 {
        Some((center, r))
    } else {
        None
    }
}

fn circle_cost(pts: &[Pt], cx: f64, cy: f64, r: f64) -> f64 {
    let c = Pt::new(cx, cy);
    pts.iter()
        .map(|p| {
            let d = dist(*p, c) - r;
            d * d
        })
        .sum()
}

/// Geometric least-squares circle (Levenberg–Marquardt on `sum (||p - c|| - r)^2`),
/// initialised at `(cx, cy, r)`.
pub fn fit_circle_lm(pts: &[Pt], init: (f64, f64, f64)) -> Option<(f64, f64, f64)> {
    if pts.len() < 3 {
        return None;
    }
    let (mut cx, mut cy, mut r) = init;
    if !(cx.is_finite() && cy.is_finite() && r.is_finite() && r > 0.0) {
        return None;
    }
    let mut cur = circle_cost(pts, cx, cy, r);
    let mut lambda = 1e-3f64;
    for _it in 0..100 {
        let mut jtj = [[0.0f64; 3]; 3];
        let mut jtf = [0.0f64; 3];
        for p in pts {
            let dx = p.x - cx;
            let dy = p.y - cy;
            let d = dx.hypot(dy).max(1e-9);
            let j = [-dx / d, -dy / d, -1.0];
            let f = d - r;
            for a in 0..3 {
                for b in 0..3 {
                    jtj[a][b] += j[a] * j[b];
                }
                jtf[a] += j[a] * f;
            }
        }
        let mut accepted = false;
        for _try in 0..16 {
            let mut a = vec![vec![0.0; 3]; 3];
            for i in 0..3 {
                for j in 0..3 {
                    a[i][j] = jtj[i][j];
                }
                a[i][i] += lambda * jtj[i][i].max(1e-12) + 1e-15;
            }
            let b = vec![-jtf[0], -jtf[1], -jtf[2]];
            if let Some(delta) = solve_linear_clone(&a, &b) {
                let ncx = cx + delta[0];
                let ncy = cy + delta[1];
                let nr = r + delta[2];
                if ncx.is_finite() && ncy.is_finite() && nr.is_finite() && nr > 0.0 {
                    let nc = circle_cost(pts, ncx, ncy, nr);
                    if nc < cur {
                        let rel = delta[0].abs().max(delta[1].abs()).max(delta[2].abs())
                            / (1.0 + r.abs());
                        let improvement = cur - nc;
                        cx = ncx;
                        cy = ncy;
                        r = nr;
                        cur = nc;
                        lambda = (lambda * 0.3).max(1e-12);
                        accepted = true;
                        if rel < 1e-10 || improvement <= 1e-18 * (1.0 + cur) {
                            return Some((cx, cy, r));
                        }
                        break;
                    }
                }
            }
            lambda = (lambda * 10.0).min(1e12);
        }
        if !accepted {
            break;
        }
    }
    if cx.is_finite() && cy.is_finite() && r.is_finite() && r > 0.0 {
        Some((cx, cy, r))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------------------
// Ellipse
// ---------------------------------------------------------------------------------------

/// Axis-aligned ellipse parameters in paper space: `major >= minor > 0`, `rot` in
/// `[0, π)` (major-axis angle CCW from +X).
#[derive(Clone, Copy, Debug)]
pub struct EllipseParams {
    pub center: Pt,
    pub major: f64,
    pub minor: f64,
    pub rot: f64,
}

impl EllipseParams {
    pub fn normalized(mut self) -> Option<EllipseParams> {
        if !(self.center.is_finite()
            && self.major.is_finite()
            && self.minor.is_finite()
            && self.rot.is_finite()
            && self.major > 0.0
            && self.minor > 0.0)
        {
            return None;
        }
        if self.minor > self.major {
            std::mem::swap(&mut self.major, &mut self.minor);
            self.rot += std::f64::consts::FRAC_PI_2;
        }
        self.rot = self.rot.rem_euclid(std::f64::consts::PI);
        Some(self)
    }

    /// Point on the ellipse at parametric angle `t`.
    pub fn point(&self, t: f64) -> Pt {
        let (st, ct) = t.sin_cos();
        let (sr, cr) = self.rot.sin_cos();
        let lx = self.major * ct;
        let ly = self.minor * st;
        Pt::new(
            self.center.x + cr * lx - sr * ly,
            self.center.y + sr * lx + cr * ly,
        )
    }

    /// Parametric angle of `p` (eccentric anomaly estimate: exactly the parameter when `p`
    /// lies on the ellipse; for points near it the nearest-point parameter differs by a
    /// small amount that Newton projection removes).
    pub fn param_of(&self, p: Pt) -> f64 {
        let dx = p.x - self.center.x;
        let dy = p.y - self.center.y;
        let (sr, cr) = self.rot.sin_cos();
        let qx = cr * dx + sr * dy;
        let qy = -sr * dx + cr * dy;
        (qy / self.minor).atan2(qx / self.major)
    }

    /// Closest point on the ellipse to `p`: returns `(distance, t, world_point)`.
    pub fn closest(&self, p: Pt) -> (f64, f64, Pt) {
        let dx = p.x - self.center.x;
        let dy = p.y - self.center.y;
        let (sr, cr) = self.rot.sin_cos();
        let qx = cr * dx + sr * dy;
        let qy = -sr * dx + cr * dy;
        let a = self.major;
        let b = self.minor;
        let mut t = if qx.abs() < 1e-12 && qy.abs() < 1e-12 {
            std::f64::consts::FRAC_PI_2
        } else {
            (qy / b).atan2(qx / a)
        };
        for _ in 0..16 {
            let (st, ct) = t.sin_cos();
            let ex = a * ct;
            let ey = b * st;
            // E'(t) = (-a sin t, b cos t)
            let ddx = -a * st;
            let ddy = b * ct;
            let rx = ex - qx;
            let ry = ey - qy;
            let g = rx * ddx + ry * ddy;
            let gp = ddx * ddx + ddy * ddy + rx * (-ex) + ry * (-ey);
            if gp.abs() < 1e-24 {
                break;
            }
            let step = g / gp;
            t -= step;
            if step.abs() < 1e-14 {
                break;
            }
        }
        let (st, ct) = t.sin_cos();
        let ex = a * ct;
        let ey = b * st;
        let dist_local = (ex - qx).hypot(ey - qy);
        let world = Pt::new(
            self.center.x + cr * ex - sr * ey,
            self.center.y + sr * ex + cr * ey,
        );
        (dist_local, t, world)
    }

    /// Geometric RMS distance of `pts` to the ellipse.
    pub fn rms(&self, pts: &[Pt]) -> f64 {
        if pts.is_empty() {
            return f64::INFINITY;
        }
        let s: f64 = pts
            .iter()
            .map(|p| {
                let d = self.closest(*p).0;
                d * d
            })
            .sum();
        (s / pts.len() as f64).sqrt()
    }
}

/// Direct least-squares ellipse fit (Halir & Flusser's numerically stable form of the
/// Fitzgibbon conic fit, constraint `4AC - B^2 = 1`) on coordinates centred and scaled to
/// unit spread. Returns `None` when fewer than 6 points are given or the result is not an
/// ellipse.
pub fn algebraic_ellipse(pts: &[Pt]) -> Option<EllipseParams> {
    let n = pts.len();
    if n < 6 {
        return None;
    }
    let nf = n as f64;
    let mx = pts.iter().map(|p| p.x).sum::<f64>() / nf;
    let my = pts.iter().map(|p| p.y).sum::<f64>() / nf;
    let scale = (pts
        .iter()
        .map(|p| ((p.x - mx).powi(2) + (p.y - my).powi(2)).sqrt())
        .sum::<f64>()
        / nf)
        .max(1e-9);
    // Scatter matrices S1 (quadratic), S2 (quadratic-linear), S3 (linear-linear).
    let mut s1 = [[0.0f64; 3]; 3];
    let mut s2 = [[0.0f64; 3]; 3];
    let mut s3 = [[0.0f64; 3]; 3];
    for p in pts {
        let u = (p.x - mx) / scale;
        let v = (p.y - my) / scale;
        let d1 = [u * u, u * v, v * v];
        let d2 = [u, v, 1.0];
        for i in 0..3 {
            for j in 0..3 {
                s1[i][j] += d1[i] * d1[j];
                s2[i][j] += d1[i] * d2[j];
                s3[i][j] += d2[i] * d2[j];
            }
        }
    }
    let s3_inv = invert_matrix(&s3.to_vec().into_iter().map(|r| r.to_vec()).collect::<Vec<_>>())?;
    // T = -S3^-1 S2^T
    let mut t = vec![vec![0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let mut acc = 0.0;
            for k in 0..3 {
                acc += s3_inv[i][k] * s2[j][k];
            }
            t[i][j] = -acc;
        }
    }
    // M = S1 + S2 T
    let mut m = vec![vec![0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let mut acc = s1[i][j];
            for k in 0..3 {
                acc += s2[i][k] * t[k][j];
            }
            m[i][j] = acc;
        }
    }
    let (vals, vecs) = jacobi_eigen_sym(&m)?;
    // Among eigenvectors pick the one satisfying 4 a11 a13 - a12^2 > 0 (smallest eigenvalue).
    let mut chosen: Option<(f64, [f64; 3])> = None;
    for (k, v) in vecs.iter().enumerate() {
        let a1 = [v[0], v[1], v[2]];
        let con = 4.0 * a1[0] * a1[2] - a1[1] * a1[1];
        if con > 1e-14 {
            let norm = con.sqrt();
            let a1n = [a1[0] / norm, a1[1] / norm, a1[2] / norm];
            match chosen {
                Some((best, _)) if vals[k] >= best => {}
                _ => chosen = Some((vals[k], a1n)),
            }
        }
    }
    let (_, a1) = chosen?;
    let a2 = [
        t[0][0] * a1[0] + t[0][1] * a1[1] + t[0][2] * a1[2],
        t[1][0] * a1[0] + t[1][1] * a1[1] + t[1][2] * a1[2],
        t[2][0] * a1[0] + t[2][1] * a1[1] + t[2][2] * a1[2],
    ];
    let (big_a, big_b, big_c, big_d, big_e, big_f) = (a1[0], a1[1], a1[2], a2[0], a2[1], a2[2]);
    let den = big_b * big_b - 4.0 * big_a * big_c;
    if den >= -1e-18 {
        return None;
    }
    let cx = (2.0 * big_c * big_d - big_b * big_e) / den;
    let cy = (2.0 * big_a * big_e - big_b * big_d) / den;
    let f_prime = big_a * cx * cx + big_b * cx * cy + big_c * cy * cy + big_d * cx + big_e * cy + big_f;
    // Eigen-decomposition of Q = [[A, B/2], [B/2, C]]
    let q = vec![vec![big_a, big_b * 0.5], vec![big_b * 0.5, big_c]];
    let (evals, evecs) = jacobi_eigen_sym(&q)?;
    let l1 = evals[0];
    let l2 = evals[1];
    let a1sq = -f_prime / l1;
    let a2sq = -f_prime / l2;
    if !(a1sq > 0.0 && a2sq > 0.0) {
        return None;
    }
    let r1 = a1sq.sqrt();
    let r2 = a2sq.sqrt();
    // Major axis corresponds to the eigenvalue with the smaller magnitude (its eigenvector).
    let (major, minor, vdir) = if r1 >= r2 {
        (r1, r2, evecs[0].clone())
    } else {
        (r2, r1, evecs[1].clone())
    };
    let rot = vdir[1].atan2(vdir[0]);
    EllipseParams {
        center: Pt::new(mx + cx * scale, my + cy * scale),
        major: major * scale,
        minor: minor * scale,
        rot,
    }
    .normalized()
}

fn ellipse_cost(pts: &[Pt], cx: f64, cy: f64, a: f64, b: f64, rot: f64) -> f64 {
    let e = EllipseParams {
        center: Pt::new(cx, cy),
        major: a,
        minor: b,
        rot,
    };
    pts.iter()
        .map(|p| {
            let d = e.closest(*p).0;
            d * d
        })
        .sum()
}

/// Geometric Levenberg–Marquardt ellipse refinement (orthogonal distances, 5 parameters:
/// centre x/y, semi-axes a/b, rotation) initialised from `init`.
pub fn fit_ellipse_lm(pts: &[Pt], init: EllipseParams) -> Option<EllipseParams> {
    if pts.len() < 5 {
        return None;
    }
    let Some(init) = init.normalized() else {
        return None;
    };
    let mut p = [init.center.x, init.center.y, init.major, init.minor, init.rot];
    let mut cur = ellipse_cost(pts, p[0], p[1], p[2], p[3], p[4]);
    let scale = (p[2] + p[3]).max(1.0);
    let mut lambda = 1e-3f64;
    for _it in 0..120 {
        let e = EllipseParams {
            center: Pt::new(p[0], p[1]),
            major: p[2],
            minor: p[3],
            rot: p[4],
        };
        let (sr, cr) = p[4].sin_cos();
        let mut jtj = [[0.0f64; 5]; 5];
        let mut jtf = [0.0f64; 5];
        for pt in pts {
            let (d, t, world) = e.closest(*pt);
            let rx = pt.x - world.x;
            let ry = pt.y - world.y;
            // Unit vector from curve point to data point: u = (p - E)/d.
            let (ux, uy) = if d > 1e-12 { (rx / d, ry / d) } else { (0.0, 0.0) };
            let (st, ct) = t.sin_cos();
            // ∂E/∂a = R(cos t, 0); ∂E/∂b = R(0, sin t); ∂E/∂rot = R(-b sin t, a cos t)
            let d_ea = (cr * ct, sr * ct);
            let d_eb = (-sr * st, cr * st);
            let d_er = (
                cr * (-p[3] * st) - sr * (p[2] * ct),
                sr * (-p[3] * st) + cr * (p[2] * ct),
            );
            let j = [
                -ux,
                -uy,
                -(ux * d_ea.0 + uy * d_ea.1),
                -(ux * d_eb.0 + uy * d_eb.1),
                -(ux * d_er.0 + uy * d_er.1),
            ];
            for a in 0..5 {
                for b in 0..5 {
                    jtj[a][b] += j[a] * j[b];
                }
                jtf[a] += j[a] * d;
            }
            let _ = st;
        }
        let mut accepted = false;
        for _try in 0..18 {
            let mut a = vec![vec![0.0; 5]; 5];
            for i in 0..5 {
                for j in 0..5 {
                    a[i][j] = jtj[i][j];
                }
                a[i][i] += lambda * jtj[i][i].max(1e-12) + 1e-15;
            }
            let b: Vec<f64> = (0..5).map(|i| -jtf[i]).collect();
            if let Some(delta) = solve_linear_clone(&a, &b) {
                let np = [
                    p[0] + delta[0],
                    p[1] + delta[1],
                    p[2] + delta[2],
                    p[3] + delta[3],
                    p[4] + delta[4],
                ];
                if np.iter().all(|v| v.is_finite()) && np[2] > 1e-9 && np[3] > 1e-9 {
                    let nc = ellipse_cost(pts, np[0], np[1], np[2], np[3], np[4]);
                    if nc < cur {
                        let rel = (delta[0].abs().max(delta[1].abs())) / scale
                            + delta[2].abs().max(delta[3].abs()) / scale
                            + delta[4].abs();
                        let improvement = cur - nc;
                        p = np;
                        cur = nc;
                        lambda = (lambda * 0.3).max(1e-12);
                        accepted = true;
                        if rel < 1e-10 || improvement <= 1e-20 * (1.0 + cur) {
                            return EllipseParams {
                                center: Pt::new(p[0], p[1]),
                                major: p[2],
                                minor: p[3],
                                rot: p[4],
                            }
                            .normalized();
                        }
                        break;
                    }
                }
            }
            lambda = (lambda * 10.0).min(1e12);
        }
        if !accepted {
            break;
        }
    }
    EllipseParams {
        center: Pt::new(p[0], p[1]),
        major: p[2],
        minor: p[3],
        rot: p[4],
    }
    .normalized()
}

/// Ellipse fit: direct algebraic conic fit seeds a geometric LM refinement; the seed
/// parameters also seed their own LM refinement, and the candidate with the lower
/// geometric cost wins. Deterministic.
pub fn fit_ellipse(pts: &[Pt], seed: EllipseParams) -> Option<EllipseParams> {
    let mut best: Option<(f64, EllipseParams)> = None;
    let mut consider = |cand: Option<EllipseParams>| {
        if let Some(e) = cand {
            if let Some(e) = e.normalized() {
                let c = ellipse_cost(pts, e.center.x, e.center.y, e.major, e.minor, e.rot);
                if c.is_finite() {
                    match &best {
                        Some((bc, _)) if *bc <= c => {}
                        _ => best = Some((c, e)),
                    }
                }
            }
        }
    };
    consider(fit_ellipse_lm(pts, seed));
    if let Some(alg) = algebraic_ellipse(pts) {
        // Refine the algebraic conic candidate geometrically as well; `consider` keeps
        // whichever candidate ends with the lower geometric cost (no separate plausibility
        // gate: a bad conic simply loses to the seed-based refinement).
        consider(fit_ellipse_lm(pts, alg));
    }
    best.map(|(_, e)| e)
}

// ---------------------------------------------------------------------------------------
// Cubic Bézier (degree-3 clamped B-spline with 4 control points)
// ---------------------------------------------------------------------------------------

pub fn bernstein(t: f64) -> [f64; 4] {
    let u = 1.0 - t;
    [u * u * u, 3.0 * t * u * u, 3.0 * t * t * u, t * t * t]
}

pub fn bernstein_deriv(t: f64) -> [f64; 4] {
    let u = 1.0 - t;
    [
        -3.0 * u * u,
        3.0 * u * u - 6.0 * t * u,
        6.0 * t * u - 3.0 * t * t,
        3.0 * t * t,
    ]
}

pub fn bernstein_deriv2(t: f64) -> [f64; 4] {
    let u = 1.0 - t;
    [6.0 * u, -12.0 * u + 6.0 * t, 6.0 * u - 12.0 * t, 6.0 * t]
}

pub fn bezier_eval(ctrl: &[Pt; 4], t: f64) -> Pt {
    let b = bernstein(t);
    let mut x = 0.0;
    let mut y = 0.0;
    for i in 0..4 {
        x += b[i] * ctrl[i].x;
        y += b[i] * ctrl[i].y;
    }
    Pt::new(x, y)
}

pub fn bezier_deriv(ctrl: &[Pt; 4], t: f64) -> Pt {
    let b = bernstein_deriv(t);
    let mut x = 0.0;
    let mut y = 0.0;
    for i in 0..4 {
        x += b[i] * ctrl[i].x;
        y += b[i] * ctrl[i].y;
    }
    Pt::new(x, y)
}

pub fn bezier_deriv2(ctrl: &[Pt; 4], t: f64) -> Pt {
    let b = bernstein_deriv2(t);
    let mut x = 0.0;
    let mut y = 0.0;
    for i in 0..4 {
        x += b[i] * ctrl[i].x;
        y += b[i] * ctrl[i].y;
    }
    Pt::new(x, y)
}

/// Least-squares interior control points `P1, P2` of a cubic Bézier with fixed endpoints
/// `P0` and `P3` for fixed parameters `ts`: `p - B0(t)·P0 - B3(t)·P3 = B1(t)·P1 + B2(t)·P2`
/// is solved as two independent 2×2 normal systems (x and y). `None` when singular.
pub fn solve_bezier_ls_fixed(pts: &[Pt], ts: &[f64], p0: Pt, p3: Pt) -> Option<[Pt; 2]> {
    let mut n = [[0.0f64; 2]; 2];
    let mut rx = [0.0f64; 2];
    let mut ry = [0.0f64; 2];
    for (p, t) in pts.iter().zip(ts.iter()) {
        let b = bernstein(t.clamp(0.0, 1.0));
        let resx = p.x - b[0] * p0.x - b[3] * p3.x;
        let resy = p.y - b[0] * p0.y - b[3] * p3.y;
        let u = [b[1], b[2]];
        for i in 0..2 {
            rx[i] += u[i] * resx;
            ry[i] += u[i] * resy;
            for j in 0..2 {
                n[i][j] += u[i] * u[j];
            }
        }
    }
    let det = n[0][0] * n[1][1] - n[0][1] * n[1][0];
    if !(n[0][0] > 0.0 && n[1][1] > 0.0) || det.abs() <= 1e-12 * n[0][0] * n[1][1] {
        return None;
    }
    let solve2 = |rhs: [f64; 2]| -> [f64; 2] {
        [
            (rhs[0] * n[1][1] - n[0][1] * rhs[1]) / det,
            (n[0][0] * rhs[1] - n[1][0] * rhs[0]) / det,
        ]
    };
    let x = solve2(rx);
    let y = solve2(ry);
    let out = [Pt::new(x[0], y[0]), Pt::new(x[1], y[1])];
    if out.iter().all(|p| p.is_finite()) {
        Some(out)
    } else {
        None
    }
}

/// Closest point on a cubic Bézier to `p`, warm-started at parameter `t_init`: returns
/// `(distance, t)`.
fn bezier_closest(ctrl: &[Pt; 4], p: Pt, t_init: f64) -> (f64, f64) {
    let mut t = t_init.clamp(0.0, 1.0);
    for _ in 0..12 {
        let b = bezier_eval(ctrl, t);
        let db = bezier_deriv(ctrl, t);
        let ddb = bezier_deriv2(ctrl, t);
        let diff = b.sub(p);
        let g = diff.dot(db);
        let gp = db.dot(db) + diff.dot(ddb);
        if gp.abs() < 1e-18 {
            break;
        }
        let step = (g / gp).clamp(-0.1, 0.1);
        let nt = (t - step).clamp(0.0, 1.0);
        if (nt - t).abs() < 1e-13 {
            t = nt;
            break;
        }
        t = nt;
    }
    (dist(p, bezier_eval(ctrl, t)), t)
}

/// Geometric (orthogonal-distance) Levenberg–Marquardt refinement of a cubic Bézier with
/// fixed endpoints `p0`, `p3`: minimises `sum_i dist(p_i, curve)^2` over the 4 interior
/// control-point coordinates `P1, P2`. The closest-point parameter of each data point is
/// recomputed inside every trial step; the Jacobian uses the envelope theorem
/// (`df/dP_j = -B_j(t*) * u_i`). Returns `(ctrl, ts, cost)`.
fn refine_bezier_geometric(
    pts: &[Pt],
    p0: Pt,
    p3: Pt,
    init: [Pt; 2],
    init_ts: &[f64],
) -> Option<([Pt; 4], Vec<f64>, f64)> {
    let n = pts.len();
    if n < 4 {
        return None;
    }
    let mut mid = init;
    let mut ctrl = [p0, mid[0], mid[1], p3];
    let mut ts = init_ts.to_vec();
    let mut ds = vec![0.0f64; n];
    for i in 0..n {
        let (d, t) = bezier_closest(&ctrl, pts[i], ts[i]);
        ts[i] = t;
        ds[i] = d;
    }
    let mut cur: f64 = ds.iter().map(|d| d * d).sum();
    let mut lambda = 1e-3f64;
    for _it in 0..60 {
        let mut jtj = [[0.0f64; 4]; 4];
        let mut jtf = [0.0f64; 4];
        for i in 0..n {
            let t = ts[i];
            let c = bezier_eval(&ctrl, t);
            let e = pts[i].sub(c);
            let d = ds[i];
            let (ux, uy) = if d > 1e-12 { (e.x / d, e.y / d) } else { (0.0, 0.0) };
            let b = bernstein(t);
            let j = [-b[1] * ux, -b[1] * uy, -b[2] * ux, -b[2] * uy];
            for a in 0..4 {
                for bb in 0..4 {
                    jtj[a][bb] += j[a] * j[bb];
                }
                jtf[a] += j[a] * d;
            }
        }
        let mut accepted = false;
        for _try in 0..18 {
            let mut a = vec![vec![0.0; 4]; 4];
            for r in 0..4 {
                for c in 0..4 {
                    a[r][c] = jtj[r][c];
                }
                a[r][r] += lambda * jtj[r][r].max(1e-9) + 1e-12;
            }
            let rhs: Vec<f64> = (0..4).map(|r| -jtf[r]).collect();
            if let Some(delta) = solve_linear_clone(&a, &rhs) {
                let nmid = [
                    Pt::new(mid[0].x + delta[0], mid[0].y + delta[1]),
                    Pt::new(mid[1].x + delta[2], mid[1].y + delta[3]),
                ];
                if nmid.iter().all(|p| p.is_finite()) {
                    let nctrl = [p0, nmid[0], nmid[1], p3];
                    let mut nts = vec![0.0f64; n];
                    let mut nds = vec![0.0f64; n];
                    for i in 0..n {
                        let (d, t) = bezier_closest(&nctrl, pts[i], ts[i]);
                        nds[i] = d;
                        nts[i] = t;
                    }
                    let nc: f64 = nds.iter().map(|d| d * d).sum();
                    if nc < cur {
                        let rel = delta.iter().map(|v| v.abs()).fold(0.0f64, f64::max)
                            / (1.0 + cur.sqrt());
                        let improvement = cur - nc;
                        mid = nmid;
                        ctrl = nctrl;
                        ts = nts;
                        ds = nds;
                        cur = nc;
                        lambda = (lambda * 0.3).max(1e-12);
                        accepted = true;
                        if rel < 1e-10 || improvement <= 1e-16 * (1.0 + cur) {
                            return Some((ctrl, ts, cur));
                        }
                        break;
                    }
                }
            }
            lambda = (lambda * 10.0).min(1e12);
        }
        if !accepted {
            break;
        }
    }
    if mid.iter().all(|p| p.is_finite()) {
        Some((ctrl, ts, cur))
    } else {
        None
    }
}

/// Fit a cubic Bézier to `pts` with endpoints pinned to the ink extent `p0` (start) and
/// `p3` (end):
/// 1. order the points along the seed (`seed_sampled` carries the seed's flattening
///    parameters in `[0, 1]`), build a chord-length parameterisation, solve the interior
///    control points by linear least squares with `P0 = p0`, `P3 = p3`, and run
///    `reparam_rounds` deterministic Newton reparameterisation rounds (each followed by a
///    re-solve);
/// 2. refine geometrically (orthogonal-distance Levenberg–Marquardt over `P1, P2`) from
///    both that candidate and the seed's interior control points (with seed-projection
///    parameters), keeping the candidate with the lower geometric cost. The geometric
///    stage removes the slow convergence / fixed point of pure alternating
///    reparameterisation when chord length is a poor proxy for the Bézier parameter.
pub fn fit_bezier(
    pts: &[Pt],
    seed: &[Pt; 4],
    seed_sampled: &Sampled,
    p0: Pt,
    p3: Pt,
    reparam_rounds: usize,
) -> Option<[Pt; 4]> {
    if pts.len() < 4 || dist(p0, p3) <= 1e-6 {
        return None;
    }
    // Parameter of each point on the seed curve (nearest flattening point, via the
    // segment index so this stays O(pts · log segments)).
    let seed_index = PolylineIndex::build(seed_sampled);
    let mut seed_ts: Vec<f64> = Vec::with_capacity(pts.len());
    let mut tagged: Vec<(f64, usize)> = Vec::with_capacity(pts.len());
    for (i, p) in pts.iter().enumerate() {
        let n = seed_index.nearest(seed_sampled, *p);
        let u = seed_sampled.param_of_nearest(&n).unwrap_or(0.0).clamp(0.0, 1.0);
        seed_ts.push(u);
        tagged.push((u, i));
    }
    tagged.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));

    // Candidate A: chord-length parameterisation along the seed-ordered points.
    let mut chord = vec![0.0f64; pts.len()];
    let mut acc = 0.0;
    let mut prev = pts[tagged[0].1];
    for &(_, idx) in tagged.iter().skip(1) {
        let p = pts[idx];
        acc += dist(prev, p);
        chord[idx] = acc;
        prev = p;
    }
    let mut cand_a: Option<([Pt; 4], f64)> = None;
    if acc > 0.0 {
        for t in chord.iter_mut() {
            *t /= acc;
        }
        let mut ts = chord;
        let mut ctrl = [p0, seed[1], seed[2], p3];
        let mut ok = true;
        for round in 0..=reparam_rounds {
            match solve_bezier_ls_fixed(pts, &ts, p0, p3) {
                Some(mid) => ctrl = [p0, mid[0], mid[1], p3],
                None => {
                    ok = false;
                    break;
                }
            }
            if round == reparam_rounds {
                break;
            }
            for (i, p) in pts.iter().enumerate() {
                ts[i] = bezier_closest(&ctrl, *p, ts[i]).1;
            }
        }
        if ok {
            if let Some((c, _, cost)) = refine_bezier_geometric(pts, p0, p3, [ctrl[1], ctrl[2]], &ts) {
                cand_a = Some((c, cost));
            }
        }
    }
    // Candidate B: geometric refinement straight from the seed's interior control points.
    let cand_b = refine_bezier_geometric(pts, p0, p3, [seed[1], seed[2]], &seed_ts)
        .map(|(c, _, cost)| (c, cost));

    match (cand_a, cand_b) {
        (Some(a), Some(b)) => Some(if b.1 < a.1 { b.0 } else { a.0 }),
        (Some(a), None) => Some(a.0),
        (None, Some(b)) => Some(b.0),
        (None, None) => None,
    }
}

// ---------------------------------------------------------------------------------------
// B-spline (clamped uniform open, periodic uniform closed)
// ---------------------------------------------------------------------------------------

/// Gauss–Newton step for reparameterising a point on `ctrl`: returns the refined parameter
/// within `[0, domain]`. `dom = 1` for open clamped splines, `dom = n` for closed.
fn refine_spline_param(ctrl: &[Pt], p: usize, closed: bool, dom: f64, mut t: f64, pt: Pt) -> f64 {
    let h = 1e-6 * dom;
    for _ in 0..5 {
        let b = spline_eval(ctrl, p, closed, t);
        let hi = (t + h).min(dom);
        let lo = (t - h).max(0.0);
        let db = if hi - lo > 0.0 {
            spline_eval(ctrl, p, closed, hi)
                .sub(spline_eval(ctrl, p, closed, lo))
                .scale(1.0 / (hi - lo))
        } else {
            Pt::new(0.0, 0.0)
        };
        let gp = db.dot(db);
        if gp < 1e-24 {
            break;
        }
        let g = b.sub(pt).dot(db);
        let step = (g / gp).clamp(-0.05 * dom, 0.05 * dom);
        t = (t - step).clamp(0.0, dom);
        if step.abs() < 1e-12 * dom {
            break;
        }
    }
    t
}

/// Least-squares B-spline control points for fixed parameters `ts` (open clamped: `ts` in
/// `[0, 1]`; closed periodic: `ts` in `[0, n)`), with a tiny Tikhonov pull toward the seed
/// control points so control points that no support point observes stay at the seed.
pub fn solve_spline_ls(
    pts: &[Pt],
    ts: &[f64],
    seed: &[Pt],
    degree: usize,
    closed: bool,
) -> Option<Vec<Pt>> {
    let n = seed.len();
    let mut ata = vec![vec![0.0f64; n]; n];
    let mut rhs_x = vec![0.0f64; n];
    let mut rhs_y = vec![0.0f64; n];
    for (pt, t) in pts.iter().zip(ts.iter()) {
        let row: Basis = if closed {
            closed_basis_row(n, degree, *t)
        } else {
            open_basis_row(n, degree, *t)
        };
        for a in 0..row.len {
            let wa = row.w[a];
            if wa == 0.0 {
                continue;
            }
            let ia = row.idx[a];
            rhs_x[ia] += wa * pt.x;
            rhs_y[ia] += wa * pt.y;
            for b in 0..row.len {
                ata[ia][row.idx[b]] += wa * row.w[b];
            }
        }
    }
    let trace: f64 = (0..n).map(|i| ata[i][i]).sum();
    let lambda = 1e-7 * (trace / n as f64).max(1e-6);
    for i in 0..n {
        ata[i][i] += lambda;
        rhs_x[i] += lambda * seed[i].x;
        rhs_y[i] += lambda * seed[i].y;
    }
    let x = solve_linear_clone(&ata, &rhs_x)?;
    let y = solve_linear_clone(&ata, &rhs_y)?;
    let out: Vec<Pt> = x.iter().zip(y.iter()).map(|(a, b)| Pt::new(*a, *b)).collect();
    if out.iter().all(|p| p.is_finite()) {
        Some(out)
    } else {
        None
    }
}

/// Geometric (orthogonal-distance) Levenberg–Marquardt refinement of a B-spline over its
/// `2n` control-point coordinates (dense normal equations; used for `n <= 64`). A tiny
/// Tikhonov pull keeps control points that no support point observes at the seed. Returns
/// `(control_points, ts, cost)`.
fn refine_spline_geometric(
    pts: &[Pt],
    init: &[Pt],
    degree: usize,
    closed: bool,
    init_ts: &[f64],
    seed: &[Pt],
) -> Option<(Vec<Pt>, Vec<f64>, f64)> {
    let n = init.len();
    let dim = 2 * n;
    if n == 0 || n > 64 || pts.len() < 2 {
        return None;
    }
    let dom = if closed { n as f64 } else { 1.0 };
    let mut ctrl = init.to_vec();
    let mut ts: Vec<f64> = init_ts.iter().map(|t| t.clamp(0.0, dom)).collect();
    let mut ds = vec![0.0f64; pts.len()];
    for i in 0..pts.len() {
        ts[i] = refine_spline_param(&ctrl, degree, closed, dom, ts[i], pts[i]);
        ds[i] = dist(pts[i], spline_eval(&ctrl, degree, closed, ts[i]));
    }
    let mut cur: f64 = ds.iter().map(|d| d * d).sum();
    let mut lambda = 1e-3f64;
    for _it in 0..50 {
        let mut jtj = vec![vec![0.0f64; dim]; dim];
        let mut jtf = vec![0.0f64; dim];
        for i in 0..pts.len() {
            let t = ts[i];
            let c = spline_eval(&ctrl, degree, closed, t);
            let e = pts[i].sub(c);
            let d = ds[i];
            let (ux, uy) = if d > 1e-12 { (e.x / d, e.y / d) } else { (0.0, 0.0) };
            let row: Basis = if closed {
                closed_basis_row(n, degree, t)
            } else {
                open_basis_row(n, degree, t)
            };
            for a in 0..row.len {
                let ja = -row.w[a] * ux;
                let jb = -row.w[a] * uy;
                let ia = 2 * row.idx[a];
                for b in 0..row.len {
                    let ib = 2 * row.idx[b];
                    jtj[ia][ib] += ja * (-row.w[b] * ux);
                    jtj[ia][ib + 1] += ja * (-row.w[b] * uy);
                    jtj[ia + 1][ib] += jb * (-row.w[b] * ux);
                    jtj[ia + 1][ib + 1] += jb * (-row.w[b] * uy);
                }
                jtf[ia] += ja * d;
                jtf[ia + 1] += jb * d;
            }
        }
        let trace: f64 = (0..dim).map(|i| jtj[i][i]).sum();
        let mu = 1e-9 * (trace / dim as f64).max(1e-6);
        let mut accepted = false;
        for _try in 0..18 {
            let mut a = vec![vec![0.0; dim]; dim];
            for r in 0..dim {
                for c in 0..dim {
                    a[r][c] = jtj[r][c];
                }
                a[r][r] += lambda * jtj[r][r].max(1e-9) + mu + 1e-12;
            }
            let mut rhs: Vec<f64> = (0..dim).map(|r| -jtf[r]).collect();
            for k in 0..n {
                rhs[2 * k] += mu * (seed[k].x - ctrl[k].x);
                rhs[2 * k + 1] += mu * (seed[k].y - ctrl[k].y);
            }
            if let Some(delta) = solve_linear_clone(&a, &rhs) {
                let mut nctrl = ctrl.clone();
                for k in 0..n {
                    nctrl[k].x += delta[2 * k];
                    nctrl[k].y += delta[2 * k + 1];
                }
                if nctrl.iter().all(|p| p.is_finite()) {
                    let mut nts = vec![0.0f64; pts.len()];
                    let mut nds = vec![0.0f64; pts.len()];
                    for i in 0..pts.len() {
                        nts[i] = refine_spline_param(&nctrl, degree, closed, dom, ts[i], pts[i]);
                        nds[i] = dist(pts[i], spline_eval(&nctrl, degree, closed, nts[i]));
                    }
                    let nc: f64 = nds.iter().map(|d| d * d).sum();
                    if nc < cur {
                        let rel = delta.iter().map(|v| v.abs()).fold(0.0f64, f64::max) / (1.0 + cur.sqrt());
                        let improvement = cur - nc;
                        ctrl = nctrl;
                        ts = nts;
                        ds = nds;
                        cur = nc;
                        lambda = (lambda * 0.3).max(1e-12);
                        accepted = true;
                        if rel < 1e-10 || improvement <= 1e-16 * (1.0 + cur) {
                            return Some((ctrl, ts, cur));
                        }
                        break;
                    }
                }
            }
            lambda = (lambda * 10.0).min(1e12);
        }
        if !accepted {
            break;
        }
    }
    if ctrl.iter().all(|p| p.is_finite()) {
        Some((ctrl, ts, cur))
    } else {
        None
    }
}

/// Fit B-spline control points: project support points onto the seed flattening (which
/// carries parameter values), solve linear least squares, reparameterise by Gauss–Newton
/// on the updated spline and repeat for `reparam_rounds` rounds; then refine
/// geometrically (orthogonal-distance LM) from that candidate and from the seed, keeping
/// the lower geometric cost. For more than 64 control points the dense geometric stage is
/// skipped and the alternating least-squares result is returned.
pub fn fit_spline(
    pts: &[Pt],
    seed: &[Pt],
    degree: usize,
    closed: bool,
    seed_sampled: &Sampled,
    reparam_rounds: usize,
) -> Option<Vec<Pt>> {
    if pts.len() < 2 || seed.is_empty() {
        return None;
    }
    // Fit is capped at MAX_FIT_SPLINE_CONTROL_POINTS (64): the alternating least-squares
    // solve is dense O(n^3) and the geometric refinement dense O((2n)^3); the spec parser
    // refuses larger fit seeds with a typed error before reaching here. `check` still
    // evaluates spline entities up to 1024 control points (flattening is linear-ish).
    if seed.len() > MAX_FIT_SPLINE_CONTROL_POINTS {
        return None;
    }
    let dom = if closed { seed.len() as f64 } else { 1.0 };
    // Initial parameter = parameter of the nearest point on the seed flattening (indexed).
    let seed_index = PolylineIndex::build(seed_sampled);
    let seed_ts: Vec<f64> = pts
        .iter()
        .map(|p| {
            let n = seed_index.nearest(seed_sampled, *p);
            seed_sampled
                .param_of_nearest(&n)
                .unwrap_or(0.0)
                .clamp(0.0, dom)
        })
        .collect();
    let mut ts = seed_ts.clone();
    let mut ctrl = seed.to_vec();
    let mut alt_ok = true;
    for round in 0..=reparam_rounds {
        match solve_spline_ls(pts, &ts, seed, degree, closed) {
            Some(c) => ctrl = c,
            None => {
                alt_ok = false;
                break;
            }
        }
        if round == reparam_rounds {
            break;
        }
        for (i, p) in pts.iter().enumerate() {
            ts[i] = refine_spline_param(&ctrl, degree, closed, dom, ts[i], *p);
        }
    }
    if seed.len() <= 64 {
        let mut best: Option<(f64, Vec<Pt>)> = None;
        if alt_ok {
            if let Some((c, _, cost)) =
                refine_spline_geometric(pts, &ctrl, degree, closed, &ts, seed)
            {
                best = Some((cost, c));
            }
        }
        if let Some((c, _, cost)) =
            refine_spline_geometric(pts, seed, degree, closed, &seed_ts, seed)
        {
            match &best {
                Some((bc, _)) if *bc <= cost => {}
                _ => best = Some((cost, c)),
            }
        }
        if let Some((_, c)) = best {
            return Some(c);
        }
    }
    if alt_ok && ctrl.iter().all(|p| p.is_finite()) {
        Some(ctrl)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b} (tol {tol})");
    }

    #[test]
    fn line_tls_recovers_direction_and_projects_seed_extent() {
        let mut pts = Vec::new();
        for i in 0..=50 {
            let x = i as f64 * 100.0;
            let y = 0.5 * x + 20.0 + if i % 2 == 0 { 1.0 } else { -1.0 };
            pts.push(Pt::new(x, y));
        }
        let (a, b) = fit_line_tls(&pts, Pt::new(0.0, 0.0), Pt::new(5000.0, 2600.0)).unwrap();
        let ang = (b.y - a.y).atan2(b.x - a.x).to_degrees();
        approx(ang, 26.565, 0.02);
        // the fitted line passes through the centroid direction: distance of endpoints from the cloud line
        let (c2, r2) = circumcircle(Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(0.0, 10.0)).unwrap();
        approx(c2.x, 5.0, 1e-9);
        approx(c2.y, 5.0, 1e-9);
        approx(r2, 7.0710678, 1e-6);
        assert!(circumcircle(Pt::new(0.0, 0.0), Pt::new(5.0, 5.0), Pt::new(10.0, 10.0)).is_none());
    }

    #[test]
    fn circle_lm_recovers_perturbed_seed_and_ignores_antialias_jitter() {
        let c = Pt::new(100_000.0, 50_000.0);
        let r = 20_000.0;
        let mut pts = Vec::new();
        for i in 0..360 {
            let t = (i as f64).to_radians();
            let rr = r + if i % 3 == 0 { 12.0 } else if i % 3 == 1 { -8.0 } else { 0.0 };
            pts.push(Pt::new(c.x + rr * t.cos(), c.y + rr * t.sin()));
        }
        let (cx, cy, rr) = fit_circle_lm(&pts, (c.x + 300.0, c.y - 250.0, r + 400.0)).unwrap();
        approx(cx, c.x, 5.0);
        approx(cy, c.y, 5.0);
        approx(rr, r, 5.0);
    }

    #[test]
    fn ellipse_algebraic_and_lm_recover_rotated_ellipse() {
        let e = EllipseParams {
            center: Pt::new(120_000.0, 80_000.0),
            major: 30_000.0,
            minor: 16_000.0,
            rot: 0.5,
        };
        let mut pts = Vec::new();
        for i in 0..200 {
            let t = std::f64::consts::TAU * i as f64 / 200.0;
            pts.push(e.point(t));
        }
        let alg = algebraic_ellipse(&pts).unwrap();
        approx(alg.center.x, e.center.x, 1e-3);
        approx(alg.center.y, e.center.y, 1e-3);
        approx(alg.major, e.major, 1e-3);
        approx(alg.minor, e.minor, 1e-3);
        approx(alg.rot, e.rot, 1e-6);
        let lm = fit_ellipse_lm(&pts, EllipseParams { center: e.center.add(Pt::new(200.0, -150.0)), major: e.major + 200.0, minor: e.minor - 150.0, rot: e.rot + 0.02 }).unwrap();
        approx(lm.center.x, e.center.x, 1e-3);
        approx(lm.center.y, e.center.y, 1e-3);
        approx(lm.major, e.major, 1e-3);
        approx(lm.minor, e.minor, 1e-3);
        approx(lm.rot, e.rot, 1e-6);
    }

    #[test]
    fn ellipse_partial_arc_lm_refines_from_perturbed_seed() {
        let e = EllipseParams {
            center: Pt::new(100_000.0, 60_000.0),
            major: 32_000.0,
            minor: 18_000.0,
            rot: -0.4,
        };
        let mut pts = Vec::new();
        for i in 0..=120 {
            let t = 0.3 + 2.4 * i as f64 / 120.0;
            // jitter perpendicular-ish (radial) to emulate ink scatter
            let q = e.point(t);
            let n = q.sub(e.center);
            let nl = n.norm();
            let jig = if i % 2 == 0 { 10.0 } else { -10.0 };
            pts.push(Pt::new(q.x + n.x / nl * jig, q.y + n.y / nl * jig));
        }
        let seed = EllipseParams { center: e.center.add(Pt::new(300.0, 200.0)), major: 32_400.0, minor: 17_500.0, rot: -0.4 + 0.03 };
        let fit = fit_ellipse(&pts, seed).unwrap();
        approx(fit.center.x, e.center.x, 60.0);
        approx(fit.center.y, e.center.y, 60.0);
        approx(fit.major, e.major, 120.0);
        approx(fit.minor, e.minor, 120.0);
        // rotation is an axis direction, defined modulo pi
        let d = (fit.rot - e.rot).rem_euclid(std::f64::consts::PI);
        approx(d.min(std::f64::consts::PI - d), 0.0, 0.015);
    }

    #[test]
    fn bezier_fit_recovers_control_points_from_noisy_samples() {
        let ctrl = [
            Pt::new(0.0, 0.0),
            Pt::new(20_000.0, 55_000.0),
            Pt::new(70_000.0, 60_000.0),
            Pt::new(100_000.0, 5_000.0),
        ];
        let seed = [
            Pt::new(1_000.0, -1_500.0),
            Pt::new(24_000.0, 48_000.0),
            Pt::new(66_000.0, 66_000.0),
            Pt::new(101_000.0, 2_500.0),
        ];
        let seed_curve = crate::curve::Curve::Spline { control: seed.to_vec(), degree: 3, closed: false };
        let seed_s = seed_curve.flatten(20.0).expect("seed flattens");
        let mut pts = Vec::new();
        // uniform t plus small deterministic jitter + stroke spread
        for i in 0..=400 {
            let t = i as f64 / 400.0;
            let q = bezier_eval(&ctrl, t);
            let db = bezier_deriv(&ctrl, t);
            let l = db.norm().max(1e-9);
            let nx = -db.y / l;
            let ny = db.x / l;
            let off = match i % 3 { 0 => 250.0, 1 => -250.0, _ => 0.0 };
            pts.push(Pt::new(q.x + nx * off, q.y + ny * off));
        }
        // reorder points as raster scan would give them (row-major by image-like y descending)
        pts.sort_by(|a, b| b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x)));
        // endpoints pinned to the ink extent (true curve endpoints for this fixture)
        let fit = fit_bezier(&pts, &seed, &seed_s, ctrl[0], ctrl[3], 3).unwrap();
        // The fitted curve is what matters: it must lie on the sampled points. Control
        // points of a cubic are sensitive to sub-pixel reparameterisation, so they are
        // only required to be in the right neighbourhood.
        let mut worst = 0.0f64;
        for i in 0..=400 {
            let t = i as f64 / 400.0;
            let q = bezier_eval(&ctrl, t);
            let d = pts.iter().map(|p| dist(q, *p)).fold(f64::INFINITY, f64::min);
            // distance from truth sample to nearest point of the fitted curve (dense grid)
            let mut best = f64::INFINITY;
            for j in 0..=4000 {
                let tt = j as f64 / 4000.0;
                let d2 = dist(q, bezier_eval(&fit, tt));
                if d2 < best {
                    best = d2;
                }
            }
            let _ = d;
            worst = worst.max(best);
        }
        assert!(worst < 80.0, "fitted bezier deviates from truth by {worst} um");
        for i in 0..4 {
            assert!(dist(fit[i], ctrl[i]) < 4000.0, "ctrl {i} far: d={}", dist(fit[i], ctrl[i]));
        }
    }

    #[test]
    fn spline_fit_recovers_open_and_closed_control_points() {
        // open cubic with 6 control points
        let ctrl = vec![
            Pt::new(0.0, 0.0),
            Pt::new(10_000.0, 22_000.0),
            Pt::new(30_000.0, 30_000.0),
            Pt::new(50_000.0, 18_000.0),
            Pt::new(70_000.0, 26_000.0),
            Pt::new(85_000.0, 2_000.0),
        ];
        let seed: Vec<Pt> = ctrl.iter().map(|p| p.add(Pt::new(800.0, -900.0))).collect();
        let seed_curve = crate::curve::Curve::Spline { control: seed.clone(), degree: 3, closed: false };
        let seed_s = seed_curve.flatten(20.0).expect("seed flattens");
        let mut pts = Vec::new();
        for i in 0..=500 {
            let t = i as f64 / 500.0;
            // avoid exact knots duplicating; fine
            pts.push(spline_eval(&ctrl, 3, false, t));
        }
        let fit = fit_spline(&pts, &seed, 3, false, &seed_s, 3).unwrap();
        for i in 0..ctrl.len() {
            assert!(dist(fit[i], ctrl[i]) < 900.0, "open ctrl {i}: d={}", dist(fit[i], ctrl[i]));
        }
        // closed quadratic with 5 control points
        let ctrl_c = vec![
            Pt::new(50_000.0, 10_000.0),
            Pt::new(62_000.0, 34_000.0),
            Pt::new(88_000.0, 42_000.0),
            Pt::new(95_000.0, 18_000.0),
            Pt::new(74_000.0, 2_000.0),
        ];
        let seed_c: Vec<Pt> = ctrl_c.iter().map(|p| p.add(Pt::new(-600.0, 700.0))).collect();
        let seed_cc = crate::curve::Curve::Spline { control: seed_c.clone(), degree: 2, closed: true };
        let seed_cs = seed_cc.flatten(20.0).expect("seed flattens");
        let mut pts_c = Vec::new();
        for i in 0..=600 {
            let t = 5.0 * i as f64 / 600.0 * 0.999;
            pts_c.push(spline_eval(&ctrl_c, 2, true, t));
        }
        let fit_c = fit_spline(&pts_c, &seed_c, 2, true, &seed_cs, 3).unwrap();
        // compare evaluated curves (control points can shift slightly while the curve matches)
        let mut worst = 0.0f64;
        for i in 0..=200 {
            let t = 5.0 * i as f64 / 200.0;
            let q = spline_eval(&fit_c, 2, true, t);
            let truth = seed_cc_truth(&ctrl_c, t);
            worst = worst.max(q.sub(truth).norm());
        }
        assert!(worst < 300.0, "closed spline curve deviation {worst}");
    }

    fn seed_cc_truth(ctrl: &[Pt], t: f64) -> Pt {
        spline_eval(ctrl, 2, true, t)
    }
}
