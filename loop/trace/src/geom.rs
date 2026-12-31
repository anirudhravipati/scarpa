//! Deterministic 2D geometry helpers: points, distances, linear solves and a small
//! symmetric Jacobi eigensolver. Units are documented by the caller (pixels or µm).

/// A 2D point in `f64`. Units are pixels (image space, +Y down) or paper µm (+Y up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn add(self, o: Pt) -> Pt {
        Pt::new(self.x + o.x, self.y + o.y)
    }
    pub fn sub(self, o: Pt) -> Pt {
        Pt::new(self.x - o.x, self.y - o.y)
    }
    pub fn scale(self, s: f64) -> Pt {
        Pt::new(self.x * s, self.y * s)
    }
    pub fn dot(self, o: Pt) -> f64 {
        self.x * o.x + self.y * o.y
    }
    pub fn cross(self, o: Pt) -> f64 {
        self.x * o.y - self.y * o.x
    }
    pub fn norm(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

pub fn dist(a: Pt, b: Pt) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

/// Nearest point on the segment `a`–`b`: returns `(nearest, distance, t)` with `t` clamped
/// to `0..=1`.
pub fn nearest_on_segment(p: Pt, a: Pt, b: Pt) -> (Pt, f64, f64) {
    let vx = b.x - a.x;
    let vy = b.y - a.y;
    let len2 = vx * vx + vy * vy;
    if len2 <= 1e-24 {
        return (a, dist(p, a), 0.0);
    }
    let t = (((p.x - a.x) * vx + (p.y - a.y) * vy) / len2).clamp(0.0, 1.0);
    let q = Pt::new(a.x + t * vx, a.y + t * vy);
    (q, dist(p, q), t)
}

/// Distance from `p` to the segment `a`–`b` (clamped to the endpoints).
pub fn point_segment_distance(p: Pt, a: Pt, b: Pt) -> f64 {
    nearest_on_segment(p, a, b).1
}

/// Solve an `n×n` linear system `a·x = b` by Gaussian elimination with partial pivoting.
/// Deterministic. Returns `None` for singular or non-finite systems.
pub fn solve_linear(a: &mut [Vec<f64>], b: &mut [f64]) -> Option<Vec<f64>> {
    let n = b.len();
    if a.len() != n || a.iter().any(|row| row.len() != n) {
        return None;
    }
    for col in 0..n {
        let mut piv = col;
        for r in (col + 1)..n {
            if a[r][col].abs() > a[piv][col].abs() {
                piv = r;
            }
        }
        let pv = a[piv][col];
        if !pv.is_finite() || pv.abs() < 1e-14 {
            return None;
        }
        if piv != col {
            a.swap(piv, col);
            b.swap(piv, col);
        }
        let d = a[col][col];
        for r in (col + 1)..n {
            let f = a[r][col] / d;
            if f != 0.0 {
                for c in col..n {
                    a[r][c] -= f * a[col][c];
                }
                b[r] -= f * b[col];
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut s = b[i];
        for c in (i + 1)..n {
            s -= a[i][c] * x[c];
        }
        x[i] = s / a[i][i];
        if !x[i].is_finite() {
            return None;
        }
    }
    Some(x)
}

/// Convenience wrapper over [`solve_linear`] that clones the inputs.
pub fn solve_linear_clone(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let mut aa = a.to_vec();
    let mut bb = b.to_vec();
    solve_linear(&mut aa, &mut bb)
}

/// Symmetric Jacobi eigendecomposition of a small square matrix.
/// Returns `(eigenvalues ascending, eigenvectors)` where `eigenvectors[k]` is the unit
/// eigenvector for `eigenvalues[k]`. Deterministic.
pub fn jacobi_eigen_sym(a: &[Vec<f64>]) -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
    let n = a.len();
    if n == 0 || a.iter().any(|r| r.len() != n) {
        return None;
    }
    let mut m = a.to_vec();
    for row in &m {
        if row.iter().any(|v| !v.is_finite()) {
            return None;
        }
    }
    let mut v = vec![vec![0.0; n]; n];
    for i in 0..n {
        v[i][i] = 1.0;
    }
    for _sweep in 0..100 {
        let mut off = 0.0;
        for i in 0..n {
            for j in (i + 1)..n {
                off += m[i][j] * m[i][j];
            }
        }
        if off < 1e-30 {
            break;
        }
        for p in 0..n {
            for q in (p + 1)..n {
                let apq = m[p][q];
                if apq.abs() < 1e-300 {
                    continue;
                }
                let theta = (m[q][q] - m[p][p]) / (2.0 * apq);
                let t = if theta >= 0.0 {
                    1.0 / (theta + (1.0 + theta * theta).sqrt())
                } else {
                    -1.0 / (-theta + (1.0 + theta * theta).sqrt())
                };
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = t * c;
                for k in 0..n {
                    let mkp = m[k][p];
                    let mkq = m[k][q];
                    m[k][p] = c * mkp - s * mkq;
                    m[k][q] = s * mkp + c * mkq;
                }
                for k in 0..n {
                    let mpk = m[p][k];
                    let mqk = m[q][k];
                    m[p][k] = c * mpk - s * mqk;
                    m[q][k] = s * mpk + c * mqk;
                }
                for k in 0..n {
                    let vkp = v[k][p];
                    let vkq = v[k][q];
                    v[k][p] = c * vkp - s * vkq;
                    v[k][q] = s * vkp + c * vkq;
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| m[i][i].total_cmp(&m[j][j]));
    let vals = order.iter().map(|&i| m[i][i]).collect();
    let vecs = order
        .iter()
        .map(|&k| (0..n).map(|i| v[i][k]).collect())
        .collect();
    Some((vals, vecs))
}

/// Inverse of a small square matrix via Gauss-Jordan with partial pivoting. Deterministic.
pub fn invert_matrix(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    if n == 0 || a.iter().any(|r| r.len() != n) {
        return None;
    }
    let mut m: Vec<Vec<f64>> = a.to_vec();
    let mut inv = vec![vec![0.0; n]; n];
    for i in 0..n {
        inv[i][i] = 1.0;
    }
    for col in 0..n {
        let mut piv = col;
        for r in (col + 1)..n {
            if m[r][col].abs() > m[piv][col].abs() {
                piv = r;
            }
        }
        let pv = m[piv][col];
        if !pv.is_finite() || pv.abs() < 1e-14 {
            return None;
        }
        if piv != col {
            m.swap(piv, col);
            inv.swap(piv, col);
        }
        let d = m[col][col];
        for c in 0..n {
            m[col][c] /= d;
            inv[col][c] /= d;
        }
        for r in 0..n {
            if r == col {
                continue;
            }
            let f = m[r][col];
            if f != 0.0 {
                for c in 0..n {
                    m[r][c] -= f * m[col][c];
                    inv[r][c] -= f * inv[col][c];
                }
            }
        }
    }
    for row in &inv {
        if row.iter().any(|v| !v.is_finite()) {
            return None;
        }
    }
    Some(inv)
}

/// A flattened polyline with a closed flag (when closed, the last point connects to the
/// first and the first point is not repeated).
#[derive(Clone, Debug)]
pub struct Polyline {
    pub pts: Vec<Pt>,
    pub closed: bool,
}

/// Result of locating the nearest point on a flattened curve.
#[derive(Clone, Copy, Debug)]
pub struct Nearest {
    pub dist: f64,
    pub point: Pt,
    /// Segment index `i` (segment `pts[i] → pts[i+1]`, or `pts[n-1] → pts[0]` when closed).
    pub seg: usize,
    /// Position along the polyline, in `0..=total_length` (metres of the caller's unit).
    pub arc: f64,
}

/// Flattened curve with cumulative arc length, used for distance, coverage sampling and
/// parameterised projection.
#[derive(Clone, Debug)]
pub struct Sampled {
    pub pts: Vec<Pt>,
    pub closed: bool,
    /// Native parameter value of each sampled point (spline / Bézier fitting).
    pub params: Vec<f64>,
    /// Cumulative chord length at each sampled point (`cum[i]` = length from `pts[0]` to
    /// `pts[i]`); `cum.last()` is the open length. For closed curves the closing segment
    /// length is added when sampling by arc fraction.
    pub cum: Vec<f64>,
}

impl Sampled {
    pub fn from_polyline(pts: Vec<Pt>, closed: bool) -> Self {
        let mut cum = Vec::with_capacity(pts.len());
        let mut acc = 0.0;
        for (i, p) in pts.iter().enumerate() {
            if i > 0 {
                acc += dist(pts[i - 1], *p);
            }
            cum.push(acc);
        }
        let params = Vec::new();
        Self {
            pts,
            closed,
            params,
            cum,
        }
    }

    /// Total length of the flattened curve (including the closing segment when closed).
    pub fn total_length(&self) -> f64 {
        let open = self.cum.last().copied().unwrap_or(0.0);
        if self.closed && self.pts.len() >= 2 {
            open + dist(self.pts[self.pts.len() - 1], self.pts[0])
        } else {
            open
        }
    }

    pub fn segment_count(&self) -> usize {
        let n = self.pts.len();
        if n < 2 {
            0
        } else if self.closed {
            n
        } else {
            n - 1
        }
    }

    pub fn segment(&self, i: usize) -> (Pt, Pt) {
        let n = self.pts.len();
        if i + 1 < n {
            (self.pts[i], self.pts[i + 1])
        } else {
            (self.pts[n - 1], self.pts[0])
        }
    }

    /// Nearest point on the flattened curve. Deterministic first-minimum tie break.
    pub fn nearest(&self, p: Pt) -> Nearest {
        let mut best = Nearest {
            dist: f64::INFINITY,
            point: self.pts.first().copied().unwrap_or(p),
            seg: 0,
            arc: 0.0,
        };
        for i in 0..self.segment_count() {
            let (a, b) = self.segment(i);
            let (q, d, t) = nearest_on_segment(p, a, b);
            if d < best.dist {
                let seg_len = dist(a, b);
                best = Nearest {
                    dist: d,
                    point: q,
                    seg: i,
                    arc: self.cum[i] + t * seg_len,
                };
            }
        }
        if self.pts.len() == 1 {
            best.dist = dist(p, self.pts[0]);
            best.point = self.pts[0];
        }
        best
    }

    /// Point at arc-length fraction `u` in `0..=1` (clamped), measured along the flattened
    /// curve (including the closing segment when closed).
    pub fn point_at_fraction(&self, u: f64) -> Pt {
        let n = self.pts.len();
        if n == 0 {
            return Pt::new(0.0, 0.0);
        }
        if n == 1 {
            return self.pts[0];
        }
        let total = self.total_length();
        if total <= 0.0 {
            return self.pts[0];
        }
        let s = u.clamp(0.0, 1.0) * total;
        let segs = self.segment_count();
        // Find the segment whose arc range contains s.
        for i in 0..segs {
            let (a, b) = self.segment(i);
            let seg_len = dist(a, b);
            let start = self.cum[i];
            let end = start + seg_len;
            let is_last = i + 1 == segs;
            if s <= end || is_last {
                if seg_len <= 0.0 {
                    return a;
                }
                let t = ((s - start) / seg_len).clamp(0.0, 1.0);
                return Pt::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y));
            }
        }
        self.pts[0]
    }

    /// Interpolated native parameter at a nearest point returned by [`Sampled::nearest`]
    /// (requires `params` to be populated, e.g. for splines).
    pub fn param_of_nearest(&self, n: &Nearest) -> Option<f64> {
        if self.params.len() != self.pts.len() || self.pts.is_empty() {
            return None;
        }
        let segs = self.segment_count();
        if segs == 0 {
            return Some(self.params[0]);
        }
        let i = n.seg.min(segs - 1);
        let (a, b) = self.segment(i);
        let vx = b.x - a.x;
        let vy = b.y - a.y;
        let len2 = vx * vx + vy * vy;
        let t = if len2 <= 1e-24 {
            0.0
        } else {
            (((n.point.x - a.x) * vx + (n.point.y - a.y) * vy) / len2).clamp(0.0, 1.0)
        };
        let pa = self.params[i];
        let pb = if i + 1 < self.params.len() {
            self.params[i + 1]
        } else {
            self.params[0]
        };
        Some(pa + t * (pb - pa))
    }

    /// Native parameter at arc-length fraction `u` (interpolates `params` when present).
    pub fn param_at_fraction(&self, u: f64) -> Option<f64> {
        if self.params.len() != self.pts.len() || self.pts.is_empty() {
            return None;
        }
        if self.pts.len() == 1 {
            return Some(self.params[0]);
        }
        let total = self.total_length();
        if total <= 0.0 {
            return Some(self.params[0]);
        }
        let s = u.clamp(0.0, 1.0) * total;
        let segs = self.segment_count();
        for i in 0..segs {
            let (a, b) = self.segment(i);
            let seg_len = dist(a, b);
            let start = self.cum[i];
            let end = start + seg_len;
            let is_last = i + 1 == segs;
            if s <= end || is_last {
                let t = if seg_len <= 0.0 {
                    0.0
                } else {
                    ((s - start) / seg_len).clamp(0.0, 1.0)
                };
                let pa = self.params[i];
                let pb = if i + 1 < self.params.len() {
                    self.params[i + 1]
                } else {
                    self.params[0]
                };
                return Some(pa + t * (pb - pa));
            }
        }
        Some(self.params[0])
    }
}

/// Nearest point on a flattened curve (see [`Sampled::nearest`]).
pub fn nearest_on_polyline(p: Pt, poly: &Polyline) -> (Pt, f64) {
    let mut best_d = f64::INFINITY;
    let mut best_q = p;
    let n = poly.pts.len();
    if n == 0 {
        return (best_q, best_d);
    }
    if n == 1 {
        return (poly.pts[0], dist(p, poly.pts[0]));
    }
    let segs = if poly.closed { n } else { n - 1 };
    for i in 0..segs {
        let a = poly.pts[i];
        let b = if i + 1 < n { poly.pts[i + 1] } else { poly.pts[0] };
        let (q, d, _) = nearest_on_segment(p, a, b);
        if d < best_d {
            best_d = d;
            best_q = q;
        }
    }
    (best_q, best_d)
}

/// Wrap degrees into `[0, 360)`.
pub fn wrap_deg(deg: f64) -> f64 {
    let r = deg.rem_euclid(360.0);
    if r >= 360.0 {
        0.0
    } else {
        r
    }
}

/// Wrap millidegrees into `[0, 360000)` (integer).
pub fn wrap_mdeg_i64(mdeg: i64) -> i64 {
    mdeg.rem_euclid(360_000)
}

/// Round to `dp` decimal places; normalises `-0.0` to `0.0`.
pub fn round_dp(x: f64, dp: i32) -> f64 {
    let f = 10f64.powi(dp);
    let r = (x * f).round() / f;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b} (tol {tol})");
    }

    #[test]
    fn segment_distance_and_nearest() {
        let a = Pt::new(0.0, 0.0);
        let b = Pt::new(10.0, 0.0);
        approx(point_segment_distance(Pt::new(5.0, 3.0), a, b), 3.0, 1e-12);
        approx(point_segment_distance(Pt::new(-4.0, 3.0), a, b), 5.0, 1e-12);
        let (q, d, t) = nearest_on_segment(Pt::new(14.0, 3.0), a, b);
        assert_eq!(q, b);
        approx(d, 5.0, 1e-12);
        approx(t, 1.0, 1e-12);
    }

    #[test]
    fn linear_solve_and_singular() {
        let mut a = vec![vec![2.0, 1.0, -1.0], vec![-3.0, -1.0, 2.0], vec![-2.0, 1.0, 2.0]];
        let mut b = vec![8.0, -11.0, -3.0];
        let x = solve_linear(&mut a, &mut b).unwrap();
        approx(x[0], 2.0, 1e-9);
        approx(x[1], 3.0, 1e-9);
        approx(x[2], -1.0, 1e-9);
        let mut singular = vec![vec![1.0, 2.0], vec![2.0, 4.0]];
        let mut rhs = vec![1.0, 2.0];
        assert!(solve_linear(&mut singular, &mut rhs).is_none());
    }

    #[test]
    fn jacobi_eigen_reproduces_symmetric_matrix() {
        let a = vec![vec![2.0, 1.0, 0.5], vec![1.0, 3.0, 0.2], vec![0.5, 0.2, 1.0]];
        let (vals, vecs) = jacobi_eigen_sym(&a).unwrap();
        assert!(vals[0] <= vals[1] && vals[1] <= vals[2]);
        for (k, v) in vecs.iter().enumerate() {
            // A v = lambda v
            for i in 0..3 {
                let av: f64 = (0..3).map(|j| a[i][j] * v[j]).sum();
                approx(av, vals[k] * v[i], 1e-9);
            }
            let norm: f64 = v.iter().map(|c| c * c).sum::<f64>().sqrt();
            approx(norm, 1.0, 1e-9);
        }
    }

    #[test]
    fn invert_matrix_roundtrip() {
        let a = vec![vec![4.0, 7.0, 2.0], vec![3.0, 6.0, 1.0], vec![2.0, 5.0, 3.0]];
        let inv = invert_matrix(&a).unwrap();
        for i in 0..3 {
            for j in 0..3 {
                let s: f64 = (0..3).map(|k| a[i][k] * inv[k][j]).sum();
                approx(s, if i == j { 1.0 } else { 0.0 }, 1e-9);
            }
        }
    }

    #[test]
    fn sampled_polyline_nearest_and_fraction() {
        let s = Sampled::from_polyline(vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 10.0)], false);
        approx(s.total_length(), 20.0, 1e-12);
        let n = s.nearest(Pt::new(4.0, 2.0));
        approx(n.dist, 2.0, 1e-12);
        approx(n.arc, 4.0, 1e-12);
        let q = s.point_at_fraction(0.75);
        approx(q.x, 10.0, 1e-12);
        approx(q.y, 5.0, 1e-12);
        // closed square: closing segment counts
        let c = Sampled::from_polyline(
            vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 10.0), Pt::new(0.0, 10.0)],
            true,
        );
        approx(c.total_length(), 40.0, 1e-12);
        let n = c.nearest(Pt::new(-2.0, 5.0));
        approx(n.dist, 2.0, 1e-12);
        approx(n.arc, 35.0, 1e-12);
        // 0.875 of 40 = 35: 30 along the first three edges + 5 up the closing left edge
        let q = c.point_at_fraction(0.875);
        approx(q.x, 0.0, 1e-12);
        approx(q.y, 5.0, 1e-12);
        // 0.625 of 40 = 25: 20 along the first two edges + 5 across the top edge
        let q2 = c.point_at_fraction(0.625);
        approx(q2.x, 5.0, 1e-12);
        approx(q2.y, 10.0, 1e-12);
    }

    #[test]
    fn angle_wrapping_and_rounding() {
        assert_eq!(wrap_mdeg_i64(-1), 359_999);
        assert_eq!(wrap_mdeg_i64(360_000), 0);
        assert_eq!(wrap_mdeg_i64(450_000), 90_000);
        assert_eq!(round_dp(-0.00001, 2), 0.0);
        approx(wrap_deg(-90.0), 270.0, 1e-12);
    }
}
