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

    /// Segment index containing arc-length position `s` (`0..=total_length()`), found by
    /// binary search over the non-decreasing cumulative lengths. Returns
    /// `(segment_index, segment_start_arc, segment_length)`.
    fn segment_at_arc(&self, s: f64) -> (usize, f64, f64) {
        let n = self.pts.len();
        let segs = self.segment_count();
        if segs == 0 {
            return (0, 0.0, 0.0);
        }
        // First sample whose cumulative length is >= s; its predecessor's segment holds s.
        // Zero-length segments are skipped naturally because the first boundary wins.
        let p = self.cum.partition_point(|&c| c < s);
        let i = p.saturating_sub(1).min(segs - 1);
        let (a, b) = self.segment(i);
        let start = self.cum[i];
        let end = if i + 1 < n {
            self.cum[i + 1]
        } else {
            start + dist(a, b)
        };
        (i, start, end - start)
    }

    /// Point at arc-length fraction `u` in `0..=1` (clamped), measured along the flattened
    /// curve (including the closing segment when closed). O(log segments).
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
        let (i, start, len) = self.segment_at_arc(s);
        let (a, b) = self.segment(i);
        if len <= 0.0 {
            return a;
        }
        let t = ((s - start) / len).clamp(0.0, 1.0);
        Pt::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y))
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
        let (i, start, len) = self.segment_at_arc(s);
        let t = if len <= 0.0 {
            0.0
        } else {
            ((s - start) / len).clamp(0.0, 1.0)
        };
        let pa = self.params[i];
        let pb = if i + 1 < self.params.len() {
            self.params[i + 1]
        } else {
            self.params[0]
        };
        Some(pa + t * (pb - pa))
    }

    /// Nearest point on the flattened curve via a spatial index (same result as
    /// [`Sampled::nearest`]; ties broken by lowest segment index).
    pub fn nearest_indexed(&self, index: &PolylineIndex, p: Pt) -> Nearest {
        index.nearest(self, p)
    }
}

// ---------------------------------------------------------------------------------------
// Spatial indices (deterministic; used to avoid quadratic brute-force nearest queries)
// ---------------------------------------------------------------------------------------

/// Bounding-volume hierarchy over the segments of a flattened curve. `nearest` returns
/// exactly the same result as [`Sampled::nearest`] (minimum distance, ties broken by the
/// lowest segment index), pruning subtrees whose bounding box is farther than the best
/// distance found so far. Build is O(S log² S); average query is O(log S).
#[derive(Clone, Debug)]
pub struct PolylineIndex {
    nodes: Vec<BvhNode>,
    order: Vec<u32>,
    total_segs: usize,
}

#[derive(Clone, Copy, Debug)]
struct BvhNode {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
    /// `left == u32::MAX` marks a leaf (`start`, `count` index into `order`).
    left: u32,
    right: u32,
    start: u32,
    count: u32,
}

#[inline]
fn bbox_distance(min_x: f64, min_y: f64, max_x: f64, max_y: f64, p: Pt) -> f64 {
    let dx = if p.x < min_x {
        min_x - p.x
    } else if p.x > max_x {
        p.x - max_x
    } else {
        0.0
    };
    let dy = if p.y < min_y {
        min_y - p.y
    } else if p.y > max_y {
        p.y - max_y
    } else {
        0.0
    };
    dx.hypot(dy)
}

const LEAF_SIZE: usize = 8;

fn build_bvh(
    items: &mut [u32],
    boxes: &[[f64; 4]],
    nodes: &mut Vec<BvhNode>,
    order: &mut Vec<u32>,
) -> u32 {
    let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for &idx in items.iter() {
        let b = boxes[idx as usize];
        bb[0] = bb[0].min(b[0]);
        bb[1] = bb[1].min(b[1]);
        bb[2] = bb[2].max(b[2]);
        bb[3] = bb[3].max(b[3]);
    }
    let node_idx = nodes.len() as u32;
    nodes.push(BvhNode {
        min_x: bb[0],
        min_y: bb[1],
        max_x: bb[2],
        max_y: bb[3],
        left: u32::MAX,
        right: u32::MAX,
        start: 0,
        count: items.len() as u32,
    });
    if items.len() <= LEAF_SIZE {
        let start = order.len() as u32;
        order.extend_from_slice(items);
        nodes[node_idx as usize].start = start;
        return node_idx;
    }
    let axis_x = (bb[2] - bb[0]) >= (bb[3] - bb[1]);
    items.sort_unstable_by(|&a, &b| {
        let ca = boxes[a as usize];
        let cb = boxes[b as usize];
        let ka = if axis_x { ca[0] + ca[2] } else { ca[1] + ca[3] };
        let kb = if axis_x { cb[0] + cb[2] } else { cb[1] + cb[3] };
        ka.total_cmp(&kb).then(a.cmp(&b))
    });
    let mid = items.len() / 2;
    let (l, r) = items.split_at_mut(mid);
    let li = build_bvh(l, boxes, nodes, order);
    let ri = build_bvh(r, boxes, nodes, order);
    nodes[node_idx as usize].left = li;
    nodes[node_idx as usize].right = ri;
    node_idx
}

impl PolylineIndex {
    /// Build the index for the segments of `s`.
    pub fn build(s: &Sampled) -> PolylineIndex {
        let segs = s.segment_count();
        if segs == 0 {
            return PolylineIndex {
                nodes: Vec::new(),
                order: Vec::new(),
                total_segs: 0,
            };
        }
        let mut boxes: Vec<[f64; 4]> = Vec::with_capacity(segs);
        for i in 0..segs {
            let (a, b) = s.segment(i);
            boxes.push([
                a.x.min(b.x),
                a.y.min(b.y),
                a.x.max(b.x),
                a.y.max(b.y),
            ]);
        }
        let mut items: Vec<u32> = (0..segs as u32).collect();
        let mut nodes = Vec::with_capacity(2 * segs);
        let mut order = Vec::with_capacity(segs);
        build_bvh(&mut items, &boxes, &mut nodes, &mut order);
        PolylineIndex {
            nodes,
            order,
            total_segs: segs,
        }
    }

    /// Exact nearest point on `s` to `p` (falls back to the linear scan when the index was
    /// built for a different segment count).
    pub fn nearest(&self, s: &Sampled, p: Pt) -> Nearest {
        if self.nodes.is_empty() || self.total_segs != s.segment_count() || s.pts.is_empty() {
            return s.nearest(p);
        }
        let mut best = Nearest {
            dist: f64::INFINITY,
            point: s.pts[0],
            seg: 0,
            arc: 0.0,
        };
        self.visit(0, s, p, &mut best);
        best
    }

    fn visit(&self, node: u32, s: &Sampled, p: Pt, best: &mut Nearest) {
        let n = &self.nodes[node as usize];
        if bbox_distance(n.min_x, n.min_y, n.max_x, n.max_y, p) > best.dist {
            return;
        }
        if n.left == u32::MAX {
            for k in n.start..n.start + n.count {
                let i = self.order[k as usize] as usize;
                let (a, b) = s.segment(i);
                let (q, d, t) = nearest_on_segment(p, a, b);
                let better = d < best.dist || (d == best.dist && i < best.seg);
                if better {
                    let seg_len = dist(a, b);
                    *best = Nearest {
                        dist: d,
                        point: q,
                        seg: i,
                        arc: s.cum[i] + t * seg_len,
                    };
                }
            }
            return;
        }
        let l = &self.nodes[n.left as usize];
        let r = &self.nodes[n.right as usize];
        let dl = bbox_distance(l.min_x, l.min_y, l.max_x, l.max_y, p);
        let dr = bbox_distance(r.min_x, r.min_y, r.max_x, r.max_y, p);
        // Nearer child first; prune children whose box is farther than the current best
        // (ties are not pruned so the lowest segment index wins).
        let (first, d_first, second, d_second) = if dl <= dr {
            (n.left, dl, n.right, dr)
        } else {
            (n.right, dr, n.left, dl)
        };
        if d_first <= best.dist {
            self.visit(first, s, p, best);
        }
        if d_second <= best.dist {
            self.visit(second, s, p, best);
        }
    }
}

/// Balanced 2D kd-tree over a point list for exact nearest-point queries (ties broken by
/// lowest point index). Deterministic. Build is O(N log² N); average query O(log N).
#[derive(Clone, Debug)]
pub struct PointIndex {
    nodes: Vec<BvhNode>,
    order: Vec<u32>,
    count: usize,
}

fn build_kd(items: &mut [u32], pts: &[Pt], nodes: &mut Vec<BvhNode>, order: &mut Vec<u32>) -> u32 {
    let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for &idx in items.iter() {
        let q = pts[idx as usize];
        bb[0] = bb[0].min(q.x);
        bb[1] = bb[1].min(q.y);
        bb[2] = bb[2].max(q.x);
        bb[3] = bb[3].max(q.y);
    }
    let node_idx = nodes.len() as u32;
    nodes.push(BvhNode {
        min_x: bb[0],
        min_y: bb[1],
        max_x: bb[2],
        max_y: bb[3],
        left: u32::MAX,
        right: u32::MAX,
        start: 0,
        count: items.len() as u32,
    });
    if items.len() <= LEAF_SIZE {
        let start = order.len() as u32;
        order.extend_from_slice(items);
        nodes[node_idx as usize].start = start;
        return node_idx;
    }
    let axis_x = (bb[2] - bb[0]) >= (bb[3] - bb[1]);
    items.sort_unstable_by(|&a, &b| {
        let pa = pts[a as usize];
        let pb = pts[b as usize];
        let ka = if axis_x { pa.x } else { pa.y };
        let kb = if axis_x { pb.x } else { pb.y };
        ka.total_cmp(&kb).then(a.cmp(&b))
    });
    let mid = items.len() / 2;
    let (l, r) = items.split_at_mut(mid);
    let li = build_kd(l, pts, nodes, order);
    let ri = build_kd(r, pts, nodes, order);
    nodes[node_idx as usize].left = li;
    nodes[node_idx as usize].right = ri;
    node_idx
}

impl PointIndex {
    pub fn build(pts: &[Pt]) -> PointIndex {
        let n = pts.len();
        if n == 0 {
            return PointIndex {
                nodes: Vec::new(),
                order: Vec::new(),
                count: 0,
            };
        }
        let mut items: Vec<u32> = (0..n as u32).collect();
        let mut nodes = Vec::with_capacity(2 * n);
        let mut order = Vec::with_capacity(n);
        build_kd(&mut items, pts, &mut nodes, &mut order);
        PointIndex {
            nodes,
            order,
            count: n,
        }
    }

    /// Nearest point in `pts` to `q`: `Some((index, distance))`, ties broken by lowest
    /// index. Returns `None` when empty or when `pts` does not match the indexed count.
    pub fn nearest(&self, pts: &[Pt], q: Pt) -> Option<(usize, f64)> {
        if self.count == 0 || self.count != pts.len() || self.nodes.is_empty() {
            return None;
        }
        let mut best: (usize, f64) = (usize::MAX, f64::INFINITY);
        self.visit(0, pts, q, &mut best);
        if best.0 == usize::MAX {
            None
        } else {
            Some(best)
        }
    }

    fn visit(&self, node: u32, pts: &[Pt], q: Pt, best: &mut (usize, f64)) {
        let n = &self.nodes[node as usize];
        if bbox_distance(n.min_x, n.min_y, n.max_x, n.max_y, q) > best.1 {
            return;
        }
        if n.left == u32::MAX {
            for k in n.start..n.start + n.count {
                let i = self.order[k as usize] as usize;
                let d = dist(q, pts[i]);
                if d < best.1 || (d == best.1 && i < best.0) {
                    *best = (i, d);
                }
            }
            return;
        }
        let l = &self.nodes[n.left as usize];
        let r = &self.nodes[n.right as usize];
        let dl = bbox_distance(l.min_x, l.min_y, l.max_x, l.max_y, q);
        let dr = bbox_distance(r.min_x, r.min_y, r.max_x, r.max_y, q);
        let (first, d_first, second, d_second) = if dl <= dr {
            (n.left, dl, n.right, dr)
        } else {
            (n.right, dr, n.left, dl)
        };
        if d_first <= best.1 {
            self.visit(first, pts, q, best);
        }
        if d_second <= best.1 {
            self.visit(second, pts, q, best);
        }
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

    fn lcg(state: &mut u64) -> f64 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((*state >> 33) as f64) / (u32::MAX as f64)
    }

    fn brute_nearest(pts: &[Pt], q: Pt) -> (usize, f64) {
        let mut best = (usize::MAX, f64::INFINITY);
        for (i, p) in pts.iter().enumerate() {
            let d = dist(q, *p);
            if d < best.1 || (d == best.1 && i < best.0) {
                best = (i, d);
            }
        }
        best
    }

    #[test]
    fn polyline_index_matches_linear_scan() {
        // Dense wiggly closed curve (200 segments, many beyond the leaf size of 8).
        let n = 200;
        let pts: Vec<Pt> = (0..n)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / n as f64;
                Pt::new(
                    100.0 + 60.0 * t.cos() + 10.0 * (3.0 * t).sin(),
                    50.0 + 40.0 * t.sin(),
                )
            })
            .collect();
        let s = Sampled::from_polyline(pts, true);
        let idx = PolylineIndex::build(&s);
        let mut state = 0x1234_5678_9abc_def0u64;
        for _ in 0..400 {
            let p = Pt::new(-50.0 + 300.0 * lcg(&mut state), -60.0 + 220.0 * lcg(&mut state));
            let a = s.nearest(p);
            let b = idx.nearest(&s, p);
            approx(a.dist, b.dist, 1e-9);
            assert_eq!(a.seg, b.seg, "segment index for {p:?}");
            approx(a.point.x, b.point.x, 1e-9);
            approx(a.point.y, b.point.y, 1e-9);
            approx(a.arc, b.arc, 1e-9);
        }
        // Open curve, queries beyond both endpoints and exactly on vertices.
        let open = Sampled::from_polyline(
            vec![
                Pt::new(0.0, 0.0),
                Pt::new(10.0, 0.0),
                Pt::new(10.0, 10.0),
                Pt::new(0.0, 8.0),
            ],
            false,
        );
        let oi = PolylineIndex::build(&open);
        for q in [
            Pt::new(-5.0, 3.0),
            Pt::new(5.0, 5.0),
            Pt::new(12.0, 12.0),
            Pt::new(15.0, -2.0),
            Pt::new(10.0, 0.0),
            Pt::new(0.0, 8.0),
        ] {
            let a = open.nearest(q);
            let b = oi.nearest(&open, q);
            approx(a.dist, b.dist, 1e-12);
            assert_eq!(a.seg, b.seg);
        }
        // Degenerate: single point curve, empty-ish (one point) fallback.
        let one = Sampled::from_polyline(vec![Pt::new(3.0, 4.0)], false);
        let one_idx = PolylineIndex::build(&one);
        approx(one_idx.nearest(&one, Pt::new(0.0, 0.0)).dist, 5.0, 1e-12);
        assert!(PolylineIndex::build(&Sampled::from_polyline(vec![], false))
            .nearest(&Sampled::from_polyline(vec![], false), Pt::new(0.0, 0.0))
            .dist
            .is_infinite());
    }

    #[test]
    fn point_index_matches_brute_force_nearest() {
        let mut state = 0x0fed_cba9_8765_4321u64;
        let mut pts = Vec::new();
        for _ in 0..1500 {
            pts.push(Pt::new(1000.0 * lcg(&mut state), 1000.0 * lcg(&mut state)));
        }
        let idx = PointIndex::build(&pts);
        for _ in 0..500 {
            let q = Pt::new(-200.0 + 1400.0 * lcg(&mut state), -200.0 + 1400.0 * lcg(&mut state));
            let (bi, bd) = brute_nearest(&pts, q);
            let (i, d) = idx.nearest(&pts, q).unwrap();
            assert_eq!(i, bi, "index mismatch for {q:?}: {i} ({d}) vs {bi} ({bd})");
            approx(d, bd, 1e-12);
        }
        // Points on a regular grid (exact distance ties) and query on lattice points.
        let grid: Vec<Pt> = (0..12)
            .flat_map(|r| (0..12).map(move |c| Pt::new(c as f64, r as f64)))
            .collect();
        let gi = PointIndex::build(&grid);
        for q in [Pt::new(3.0, 4.0), Pt::new(5.5, 5.5), Pt::new(-2.0, 0.5), Pt::new(11.2, 13.7)] {
            let (bi, bd) = brute_nearest(&grid, q);
            let (i, d) = gi.nearest(&grid, q).unwrap();
            assert_eq!(i, bi);
            approx(d, bd, 1e-12);
        }
        // Empty and single-point clouds.
        let empty = PointIndex::build(&[]);
        assert!(empty.nearest(&[], Pt::new(0.0, 0.0)).is_none());
        let single = [Pt::new(2.0, 3.0)];
        let si = PointIndex::build(&single);
        assert_eq!(si.nearest(&single, Pt::new(0.0, 0.0)), Some((0, 13.0f64.sqrt())));
    }

    #[test]
    fn binary_search_arc_fraction_handles_zero_length_segments_and_closed_duplicates() {
        // Closed spline representation: first point repeated at the end, closed = true.
        let sq = vec![
            Pt::new(0.0, 0.0),
            Pt::new(10.0, 0.0),
            Pt::new(10.0, 10.0),
            Pt::new(0.0, 10.0),
            Pt::new(0.0, 0.0),
        ];
        let s = Sampled::from_polyline(sq, true);
        approx(s.total_length(), 40.0, 1e-12);
        for u in [0.0, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0] {
            let p = s.point_at_fraction(u);
            // brute reference: walk segments linearly
            let total = s.total_length();
            let target = u * total;
            let mut acc = 0.0;
            let mut expect = s.pts[0];
            for i in 0..s.segment_count() {
                let (a, b) = s.segment(i);
                let len = dist(a, b);
                if target <= acc + len + 1e-12 {
                    let t = if len > 0.0 { ((target - acc) / len).clamp(0.0, 1.0) } else { 0.0 };
                    expect = Pt::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y));
                    break;
                }
                acc += len;
            }
            approx(p.x, expect.x, 1e-9);
            approx(p.y, expect.y, 1e-9);
        }
        // Polyline with a repeated interior vertex (zero-length segment).
        let dup = Sampled::from_polyline(
            vec![Pt::new(0.0, 0.0), Pt::new(5.0, 0.0), Pt::new(5.0, 0.0), Pt::new(10.0, 0.0)],
            false,
        );
        approx(dup.total_length(), 10.0, 1e-12);
        approx(dup.point_at_fraction(0.5).x, 5.0, 1e-12);
        approx(dup.point_at_fraction(0.75).x, 7.5, 1e-12);
        approx(dup.point_at_fraction(1.0).x, 10.0, 1e-12);
    }
}
