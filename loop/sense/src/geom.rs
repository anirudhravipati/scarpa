//! Deterministic 2D geometry helpers: distances, RDP simplification, convex hull,
//! Gaussian elimination, 3×3 homographies.

/// A 2D point in `f64`. Units are documented by the caller (pixels or millimetres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

pub fn dist(a: Pt, b: Pt) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn cross(a: Pt, b: Pt, c: Pt) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Distance from `p` to the segment `a`–`b` (clamped to the endpoints).
pub fn point_segment_distance(p: Pt, a: Pt, b: Pt) -> f64 {
    let vx = b.x - a.x;
    let vy = b.y - a.y;
    let len2 = vx * vx + vy * vy;
    if len2 <= 1e-18 {
        return dist(p, a);
    }
    let t = (((p.x - a.x) * vx + (p.y - a.y) * vy) / len2).clamp(0.0, 1.0);
    let q = Pt::new(a.x + t * vx, a.y + t * vy);
    dist(p, q)
}

/// Distance from `p` to the infinite line through `a` and `b`.
pub fn point_line_distance(p: Pt, a: Pt, b: Pt) -> f64 {
    let vx = b.x - a.x;
    let vy = b.y - a.y;
    let len = vx.hypot(vy);
    if len <= 1e-18 {
        return dist(p, a);
    }
    (((p.x - a.x) * vy - (p.y - a.y) * vx) / len).abs()
}

/// Total length of an open polyline through `points`.
pub fn polyline_length(points: &[Pt]) -> f64 {
    points.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// Ramer–Douglas–Peucker simplification of an open polyline. Endpoints are always kept.
/// Iterative with deterministic first-maximum tie breaking.
pub fn rdp(points: &[Pt], eps: f64) -> Vec<Pt> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let n = points.len();
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack: Vec<(usize, usize)> = vec![(0, n - 1)];
    while let Some((s, e)) = stack.pop() {
        let mut best = 0.0f64;
        let mut best_i: Option<usize> = None;
        for i in (s + 1)..e {
            let d = point_segment_distance(points[i], points[s], points[e]);
            if d > best {
                best = d;
                best_i = Some(i);
            }
        }
        if let Some(i) = best_i {
            if best > eps {
                keep[i] = true;
                stack.push((s, i));
                stack.push((i, e));
            }
        }
    }
    points
        .iter()
        .zip(keep.iter())
        .filter(|(_, k)| **k)
        .map(|(p, _)| *p)
        .collect()
}

/// Convex hull (Andrew monotone chain) without collinear edge points and without a repeated
/// closing point. Returns fewer than 3 points when the input is degenerate.
pub fn convex_hull(points: &[Pt]) -> Vec<Pt> {
    let mut pts: Vec<Pt> = points.to_vec();
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| a.x == b.x && a.y == b.y);
    if pts.len() < 3 {
        return pts;
    }
    let mut lower: Vec<Pt> = Vec::new();
    for &p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<Pt> = Vec::new();
    for &p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    if lower.len() < 3 {
        return Vec::new();
    }
    lower
}

/// Signed shoelace area (positive for counter-clockwise in a y-up frame).
pub fn signed_area(points: &[Pt]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        s += a.x * b.y - b.x * a.y;
    }
    s * 0.5
}

/// Absolute polygon area.
pub fn polygon_area(points: &[Pt]) -> f64 {
    signed_area(points).abs()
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
        if !pv.is_finite() || pv.abs() < 1e-12 {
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

/// 3×3 homography `h` (row-major) mapping the four `src` points to the four `dst` points.
/// `src[i]` corresponds to `dst[i]`. Solved as an 8×8 linear system with `h[2][2] = 1`.
pub fn homography_from_quads(src: [Pt; 4], dst: [Pt; 4]) -> Option<[[f64; 3]; 3]> {
    let mut a = vec![vec![0.0f64; 8]; 8];
    let mut b = vec![0.0f64; 8];
    for i in 0..4 {
        let (x, y) = (src[i].x, src[i].y);
        let (u, v) = (dst[i].x, dst[i].y);
        let r = 2 * i;
        a[r] = vec![x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y];
        b[r] = u;
        a[r + 1] = vec![0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y];
        b[r + 1] = v;
    }
    let sol = solve_linear(&mut a, &mut b)?;
    let h = [
        [sol[0], sol[1], sol[2]],
        [sol[3], sol[4], sol[5]],
        [sol[6], sol[7], 1.0],
    ];
    // Reject numerically bogus solutions.
    let scale = dst.iter().map(|p| p.x.abs().max(p.y.abs())).fold(1.0f64, f64::max);
    for i in 0..4 {
        let q = homography_apply(&h, src[i])?;
        if dist(q, dst[i]) > 1e-3 * scale {
            return None;
        }
    }
    Some(h)
}

/// Apply a homography to a point. Returns `None` when the projective denominator vanishes.
pub fn homography_apply(h: &[[f64; 3]; 3], p: Pt) -> Option<Pt> {
    let w = h[2][0] * p.x + h[2][1] * p.y + h[2][2];
    if !w.is_finite() || w.abs() < 1e-12 {
        return None;
    }
    let x = (h[0][0] * p.x + h[0][1] * p.y + h[0][2]) / w;
    let y = (h[1][0] * p.x + h[1][1] * p.y + h[1][2]) / w;
    if x.is_finite() && y.is_finite() {
        Some(Pt::new(x, y))
    } else {
        None
    }
}

/// Invert a 3×3 homography via the adjugate. Returns `None` when singular.
pub fn homography_invert(h: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c00 = h[1][1] * h[2][2] - h[1][2] * h[2][1];
    let c01 = h[1][2] * h[2][0] - h[1][0] * h[2][2];
    let c02 = h[1][0] * h[2][1] - h[1][1] * h[2][0];
    let det = h[0][0] * c00 + h[0][1] * c01 + h[0][2] * c02;
    if !det.is_finite() || det.abs() < 1e-18 {
        return None;
    }
    let inv = [
        [
            c00 / det,
            (h[0][2] * h[2][1] - h[0][1] * h[2][2]) / det,
            (h[0][1] * h[1][2] - h[0][2] * h[1][1]) / det,
        ],
        [
            c01 / det,
            (h[0][0] * h[2][2] - h[0][2] * h[2][0]) / det,
            (h[0][2] * h[1][0] - h[0][0] * h[1][2]) / det,
        ],
        [
            c02 / det,
            (h[0][1] * h[2][0] - h[0][0] * h[2][1]) / det,
            (h[0][0] * h[1][1] - h[0][1] * h[1][0]) / det,
        ],
    ];
    Some(inv)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b} (tol {tol})");
    }

    #[test]
    fn segment_distance_clamps_to_endpoints() {
        let a = Pt::new(0.0, 0.0);
        let b = Pt::new(10.0, 0.0);
        approx(point_segment_distance(Pt::new(5.0, 3.0), a, b), 3.0, 1e-12);
        approx(point_segment_distance(Pt::new(-4.0, 3.0), a, b), 5.0, 1e-12);
        approx(point_segment_distance(Pt::new(14.0, 3.0), a, b), 5.0, 1e-12);
        approx(point_line_distance(Pt::new(14.0, 3.0), a, b), 3.0, 1e-12);
    }

    #[test]
    fn rdp_keeps_corners_and_drops_collinear_points() {
        let pts = vec![
            Pt::new(0.0, 0.0),
            Pt::new(5.0, 0.05),
            Pt::new(10.0, 0.0),
            Pt::new(10.0, 5.0),
            Pt::new(10.0, 10.0),
        ];
        let out = rdp(&pts, 0.5);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], Pt::new(0.0, 0.0));
        assert_eq!(out[1], Pt::new(10.0, 0.0));
        assert_eq!(out[2], Pt::new(10.0, 10.0));
    }

    #[test]
    fn rdp_tolerates_deviation_within_eps() {
        let pts = vec![Pt::new(0.0, 0.0), Pt::new(5.0, 0.4), Pt::new(10.0, 0.0)];
        assert_eq!(rdp(&pts, 0.5).len(), 2);
        assert_eq!(rdp(&pts, 0.3).len(), 3);
    }

    #[test]
    fn convex_hull_square_with_interior_and_collinear_points() {
        let mut pts = vec![
            Pt::new(0.0, 0.0),
            Pt::new(10.0, 0.0),
            Pt::new(10.0, 10.0),
            Pt::new(0.0, 10.0),
            Pt::new(5.0, 0.0),
            Pt::new(5.0, 5.0),
        ];
        // shuffled input must give the same hull
        pts.swap(0, 5);
        let hull = convex_hull(&pts);
        assert_eq!(hull.len(), 4);
        approx(polygon_area(&hull), 100.0, 1e-9);
    }

    #[test]
    fn solve_linear_handles_3x3() {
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
    fn homography_maps_quad_and_inverts() {
        let src = [Pt::new(0.0, 0.0), Pt::new(100.0, 0.0), Pt::new(100.0, 50.0), Pt::new(0.0, 50.0)];
        let dst = [Pt::new(120.0, 80.0), Pt::new(900.0, 130.0), Pt::new(870.0, 600.0), Pt::new(150.0, 560.0)];
        let h = homography_from_quads(src, dst).unwrap();
        for i in 0..4 {
            let q = homography_apply(&h, src[i]).unwrap();
            approx(q.x, dst[i].x, 1e-6);
            approx(q.y, dst[i].y, 1e-6);
        }
        let inv = homography_invert(&h).unwrap();
        let p = Pt::new(37.0, 21.0);
        let q = homography_apply(&h, p).unwrap();
        let r = homography_apply(&inv, q).unwrap();
        approx(r.x, p.x, 1e-6);
        approx(r.y, p.y, 1e-6);
    }

    #[test]
    fn degenerate_homography_is_rejected() {
        let line = [Pt::new(0.0, 0.0), Pt::new(1.0, 1.0), Pt::new(2.0, 2.0), Pt::new(3.0, 3.0)];
        assert!(homography_from_quads(line, line).is_none());
    }
}
