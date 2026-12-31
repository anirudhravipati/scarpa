//! Analytic pixel coverage for strokes.
//!
//! The stroke model is the same capsule the linework card uses
//! (`viewer/src/linework.rs`): `{ dist(p, segment) <= half }`, i.e. a strip of
//! half-width `half` clipped to the segment slab plus two half-disc caps.
//!
//! The box-filter coverage of one pixel is computed in closed form:
//!
//! * deep inside the segment (pixel centre at least half a pixel diagonal
//!   from both end planes) the capsule is just an infinite strip. The area of
//!   `{ a <= n·p <= b }` inside the unit pixel square, for a unit normal
//!   `n = (nx, ny)`, is `F(b) - F(a)` where `F(t)` is the area of
//!   `{ n·p <= t }`. `F` is piecewise quadratic and closed-form
//!   (see [`halfplane_cdf`]) — no LUT, no sampling, a handful of flops;
//! * in the half-pixel band around either end, the square is clipped in
//!   local `(along, perp)` coordinates against the strip and the slab
//!   (Sutherland–Hodgman on 4 half-planes) and the two end caps are added
//!   with the exact circle–polygon intersection sum (the same sum the
//!   linework card's shader uses), with cheap containment / separation
//!   early-outs.
//!
//! Everything here is `f64` and deterministic.

/// Half the diagonal of a pixel: no point of a pixel is further than this
/// from its centre (1/sqrt(2) rounded up, same constant as linework.rs).
pub const HALF_DIAG: f64 = 0.70711;

/// Precomputed shape constants for the unit-square half-plane CDF of a unit
/// normal `n = (nx, ny)`. With `c = max(|nx|,|ny|)`, `s = min(|nx|,|ny|)`,
/// `m = (c+s)/2` and `d0 = (c-s)/2`.
#[derive(Clone, Copy, Debug)]
pub struct StripParams {
    pub c: f64,
    pub s: f64,
    pub d0: f64,
    pub m: f64,
    pub inv_c: f64,
    pub inv_2cs: f64,
}

impl StripParams {
    pub fn new(nx: f64, ny: f64) -> Self {
        debug_assert!((nx * nx + ny * ny - 1.0).abs() < 1e-9);
        let ax = nx.abs();
        let ay = ny.abs();
        let c = ax.max(ay);
        let s = ax.min(ay);
        StripParams {
            c,
            s,
            d0: 0.5 * (c - s),
            m: 0.5 * (c + s),
            inv_c: if c > 0.0 { 1.0 / c } else { 0.0 },
            inv_2cs: if s > 1e-12 { 1.0 / (2.0 * c * s) } else { 0.0 },
        }
    }
}

/// Area of `{ p in [-0.5,0.5]^2 : n·p <= t }` for unit `n`.
///
/// For `0 <= t <= m`, `F(t) = 1 - G(t)` where the region `{n·p > t}` is
/// * a trapezoid of area `1/2 - t/c` when `t <= d0` (the cut crosses the two
///   edges parallel to the major axis; for an axis-aligned normal
///   `d0 = m = 1/2` so this is the whole 1-D ramp), and
/// * a right triangle at the far corner of area `(m - t)^2 / (2 c s)`
///   when `d0 < t < m`.
/// By symmetry `F(-t) = 1 - F(t)`.
#[inline(always)]
pub fn halfplane_cdf(t: f64, sp: &StripParams) -> f64 {
    if t <= -sp.m {
        return 0.0;
    }
    if t >= sp.m {
        return 1.0;
    }
    let (ta, neg) = if t < 0.0 { (-t, true) } else { (t, false) };
    let g = if ta <= sp.d0 {
        0.5 - ta * sp.inv_c
    } else {
        let r = sp.m - ta;
        r * r * sp.inv_2cs
    };
    if neg {
        g
    } else {
        1.0 - g
    }
}

/// Exact box-filter coverage of an infinite strip `|perp| <= half` in one
/// unit pixel whose centre is at signed offset `perp` from the centre line.
#[inline(always)]
pub fn strip_coverage(perp: f64, half: f64, sp: &StripParams) -> f64 {
    let hi = halfplane_cdf(perp + half, sp);
    let lo = halfplane_cdf(perp - half, sp);
    (hi - lo).clamp(0.0, 1.0)
}

/// Absolute shoelace area of a simple polygon.
#[inline]
pub fn poly_area(poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    let sx = poly[0][0];
    let sy = poly[0][1];
    let mut s = 0.0;
    for i in 0..n {
        let a = [poly[i][0] - sx, poly[i][1] - sy];
        let b = [poly[(i + 1) % n][0] - sx, poly[(i + 1) % n][1] - sy];
        s += a[0] * b[1] - a[1] * b[0];
    }
    0.5 * s.abs()
}

#[inline]
fn dist2_origin_seg(a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 {
        (-(a[0] * d[0] + a[1] * d[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let x = a[0] + d[0] * t;
    let y = a[1] + d[1] * t;
    x * x + y * y
}

/// Signed area contribution of edge `a -> b` to `disc(0, r) ∩ polygon`, in
/// disc-centred coordinates. Cheap branches for the common cases (both ends
/// inside the disc, or no circle crossing) avoid root solving and extra
/// `atan2` calls.
#[inline]
fn edge_disc_contrib(a: [f64; 2], b: [f64; 2], r2: f64) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let a2 = a[0] * a[0] + a[1] * a[1];
    let b2 = b[0] * b[0] + b[1] * b[1];
    let cross = a[0] * b[1] - a[1] * b[0];
    let dot = a[0] * b[0] + a[1] * b[1];
    if a2 <= r2 && b2 <= r2 {
        return 0.5 * cross; // triangle(0,a,b) lies in the convex disc
    }
    let qa = dx * dx + dy * dy;
    if qa < 1e-18 {
        return 0.0;
    }
    let half_b = a[0] * dx + a[1] * dy;
    let disc = half_b * half_b - qa * (a2 - r2);
    if disc <= 0.0 {
        return 0.5 * r2 * cross.atan2(dot); // no crossing: arc piece
    }
    let sq = disc.sqrt();
    let inv = 1.0 / qa;
    let t1 = (-half_b - sq) * inv;
    let t2 = (-half_b + sq) * inv;
    #[inline]
    fn sector(p: [f64; 2], q: [f64; 2], r2: f64) -> f64 {
        0.5 * r2 * (p[0] * q[1] - p[1] * q[0]).atan2(p[0] * q[0] + p[1] * q[1])
    }
    if t2 <= 0.0 || t1 >= 1.0 {
        // the infinite line crosses the circle, but outside this edge
        return sector(a, b, r2);
    }
    let mut s = 0.0;
    if t1 > 0.0 {
        s += sector(a, [a[0] + dx * t1, a[1] + dy * t1], r2);
    }
    let ia = t1.max(0.0);
    let ib = t2.min(1.0);
    if ib > ia {
        let p = [a[0] + dx * ia, a[1] + dy * ia];
        let q = [a[0] + dx * ib, a[1] + dy * ib];
        s += 0.5 * (p[0] * q[1] - p[1] * q[0]);
    }
    if t2 < 1.0 {
        s += sector([a[0] + dx * t2, a[1] + dy * t2], b, r2);
    }
    s
}

/// Exact area of `disc(0, r) ∩ convex polygon` (vertices in disc-centred
/// coordinates, any winding, 3..=8 vertices).
#[inline]
fn disc_area_convex(verts: &[[f64; 2]], r: f64) -> f64 {
    let n = verts.len();
    if n < 3 || r <= 0.0 {
        return 0.0;
    }
    let r2 = r * r;
    let mut s = 0.0;
    for i in 0..n {
        s += edge_disc_contrib(verts[i], verts[(i + 1) % n], r2);
    }
    s.abs()
}

/// Exact area of `disc(centre, r) ∩ polygon` (simple polygon, any winding).
pub fn disc_poly_area(poly: &[[f64; 2]], centre: [f64; 2], r: f64) -> f64 {
    let n = poly.len();
    if n < 3 || r <= 0.0 {
        return 0.0;
    }
    let r2 = r * r;
    let mut all_in = true;
    let mut min_d2 = f64::INFINITY;
    let mut verts = [[0.0f64; 2]; 8];
    if n > 8 {
        let mut s = 0.0;
        for i in 0..n {
            let a = [poly[i][0] - centre[0], poly[i][1] - centre[1]];
            let b = [poly[(i + 1) % n][0] - centre[0], poly[(i + 1) % n][1] - centre[1]];
            s += edge_disc_contrib(a, b, r2);
        }
        return s.abs().min(poly_area(poly));
    }
    for i in 0..n {
        let a = [poly[i][0] - centre[0], poly[i][1] - centre[1]];
        let b = [poly[(i + 1) % n][0] - centre[0], poly[(i + 1) % n][1] - centre[1]];
        if a[0] * a[0] + a[1] * a[1] > r2 {
            all_in = false;
        }
        min_d2 = min_d2.min(dist2_origin_seg(a, b));
        verts[i] = a;
    }
    if all_in {
        return poly_area(poly);
    }
    let pa = poly_area(poly);
    if min_d2 >= r2 {
        // the disc boundary does not cut the polygon: the disc is either
        // wholly inside the polygon or wholly outside it
        return if point_in_poly(poly, centre) {
            (std::f64::consts::PI * r2).min(pa)
        } else {
            0.0
        };
    }
    let mut s = 0.0;
    for i in 0..n {
        s += edge_disc_contrib(verts[i], verts[(i + 1) % n], r2);
    }
    s.abs().min(pa)
}

fn point_in_poly(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = poly.len();
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (poly[i][0], poly[i][1]);
        let (xj, yj) = (poly[j][0], poly[j][1]);
        if (yi > p[1]) != (yj > p[1]) {
            let x = (xj - xi) * (p[1] - yi) / (yj - yi) + xi;
            if p[0] < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Clip polygon `src[..n]` to `coord[axis] <= bound` (`keep_le`) or
/// `>= bound`, writing into `dst` (capacity 8: a quad clipped by four
/// half-planes has at most 8 vertices). Returns the new vertex count.
#[inline]
fn clip_buf(src: &[[f64; 2]], n: usize, dst: &mut [[f64; 2]; 8], axis: usize, bound: f64, keep_le: bool) -> usize {
    if n == 0 {
        return 0;
    }
    let mut out_n = 0usize;
    for i in 0..n {
        let a = src[i];
        let b = src[(i + 1) % n];
        let da = if keep_le { a[axis] - bound } else { bound - a[axis] };
        let db = if keep_le { b[axis] - bound } else { bound - b[axis] };
        let ina = da <= 0.0;
        let inb = db <= 0.0;
        if ina && out_n < 8 {
            dst[out_n] = a;
            out_n += 1;
        }
        if ina != inb && out_n < 8 {
            let t = da / (da - db);
            dst[out_n] = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            out_n += 1;
        }
    }
    out_n
}

#[inline]
fn poly_area_n(v: &[[f64; 2]], n: usize) -> f64 {
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        let a = v[i];
        let b = v[(i + 1) % n];
        s += a[0] * b[1] - a[1] * b[0];
    }
    0.5 * s.abs()
}

/// Exact box-filter coverage of the half-disc cap that pokes past one end
/// of a stroke: `sq` is the pixel square in local `(along, perp)`
/// coordinates relative to the end point, and the half-disc is
/// `{ along <= 0 } ∩ disc(0, h)`.
#[inline]
fn cap_half_area(sq: &[[f64; 2]; 4], h: f64) -> f64 {
    // quick reject: whole square in front of the end plane
    if sq[0][0] > 0.0 && sq[1][0] > 0.0 && sq[2][0] > 0.0 && sq[3][0] > 0.0 {
        return 0.0;
    }
    let mut buf = [[0.0f64; 2]; 8];
    let n = clip_buf(sq, 4, &mut buf, 0, 0.0, true);
    if n < 3 {
        return 0.0;
    }
    disc_area_convex(&buf[..n], h)
}

/// General path: strip ∩ slab ∩ pixel plus both half-disc caps, in local
/// `(along, perp)` coordinates. Called only for pixels whose square touches an
/// end plane. `sp` is the stroke's precomputed strip CDF constants.
#[inline]
pub fn capsule_general_sp(ux: f64, uy: f64, len: f64, h: f64, along: f64, perp: f64, sp: &StripParams) -> f64 {
    // Half-extent of the pixel square along either local axis:
    // 0.5*(|ux| + |uy|) <= HALF_DIAG.
    let he = 0.5 * (ux.abs() + uy.abs());
    // capsule ⊆ strip |perp| <= h: reject rows/columns clear of the strip
    if perp - he >= h || perp + he <= -h {
        return 0.0;
    }
    if len < 1e-6 {
        // zero-length stroke: disc at the local origin intersected with the
        // square (rotation invariant)
        let hx = 0.5 * ux;
        let hy = 0.5 * uy;
        let sq = [
            [along + hx + hy, perp - hy + hx],
            [along - hx + hy, perp + hy + hx],
            [along - hx - hy, perp + hy - hx],
            [along + hx - hy, perp - hy - hx],
        ];
        return disc_area_convex(&sq, h).clamp(0.0, 1.0);
    }
    // whole square inside the slab? pure infinite strip (closed-form CDF)
    if along - he >= 0.0 && along + he <= len {
        if perp.abs() <= h - he {
            return 1.0;
        }
        return strip_coverage(perp, h, sp);
    }
    // whole-pixel classification from the centre's distance to the segment:
    // every point of the pixel is within HALF_DIAG of the centre
    let tc = along.clamp(0.0, len);
    let ex = along - tc;
    let d2 = ex * ex + perp * perp;
    let outer = h + HALF_DIAG;
    if d2 >= outer * outer {
        return 0.0;
    }
    let inner = h - HALF_DIAG;
    if inner > 0.0 && d2 <= inner * inner {
        return 1.0;
    }
    let hx = 0.5 * ux;
    let hy = 0.5 * uy;
    // pixel square corners in (along, perp) local coordinates
    let sq = [
        [along + hx + hy, perp - hy + hx],
        [along - hx + hy, perp + hy + hx],
        [along - hx - hy, perp + hy - hx],
        [along + hx - hy, perp - hy - hx],
    ];
    let mut area = 0.0;
    // slab part: square ∩ { -h <= perp <= h } ∩ { 0 <= along <= len }
    if along + he > 0.0 && along - he < len {
        let mut b0 = [[0.0f64; 2]; 8];
        let mut b1 = [[0.0f64; 2]; 8];
        let n = clip_buf(&sq, 4, &mut b0, 1, h, true);
        let n = clip_buf(&b0[..n], n, &mut b1, 1, -h, false);
        let n = clip_buf(&b1[..n], n, &mut b0, 0, len, true);
        let n = clip_buf(&b0[..n], n, &mut b1, 0, 0.0, false);
        area += poly_area_n(&b1[..n], n);
    }
    if along - he < 0.0 {
        area += cap_half_area(&sq, h);
    }
    if along + he > len {
        // mirror along about the end B: x'' = len - along, so the region
        // beyond B (along >= len) becomes x'' <= 0 and B sits at the origin
        let mut sqb = sq;
        for c in sqb.iter_mut() {
            c[0] = len - c[0];
        }
        area += cap_half_area(&sqb, h);
    }
    area.clamp(0.0, 1.0)
}

/// Convenience wrapper for tests / callers without precomputed strip params.
pub fn capsule_general(ux: f64, uy: f64, len: f64, h: f64, along: f64, perp: f64) -> f64 {
    let sp = StripParams::new(-uy, ux);
    capsule_general_sp(ux, uy, len, h, along, perp, &sp)
}

// ------------------------------------------------- axis-aligned capsules ---

/// `∫_0^x sqrt(h² - t²) dt` for `0 <= x <= h`.
#[inline]
fn disc_sqrt_antideriv(x: f64, h: f64) -> f64 {
    let x = x.clamp(0.0, h);
    let r = (h * h - x * x).max(0.0).sqrt();
    0.5 * (x * r + h * h * (x / h).asin())
}

/// Area of `disc(0, h) ∩ ([0, x] × [0, y])` for `x >= 0`, `y >= 0`.
/// Integrates `min(y, sqrt(h² - t²))` over `t in [0, x]` in closed form.
#[inline]
fn disc_corner_area(x: f64, y: f64, h: f64) -> f64 {
    if x <= 0.0 || y <= 0.0 {
        return 0.0;
    }
    let xx = x.min(h);
    let yy = y.min(h);
    // t* where the circle height equals y: t* = sqrt(h² - y²) if y < h, else 0
    let t_star = if y < h { (h * h - y * y).max(0.0).sqrt() } else { 0.0 };
    if xx <= t_star {
        xx * yy
    } else {
        y * t_star + (disc_sqrt_antideriv(xx, h) - disc_sqrt_antideriv(t_star, h))
    }
}

/// Area of `[xa, xb] × [ya, yb] ∩ disc(0, h)` with `0 <= xa <= xb` and
/// `0 <= ya <= yb` (inclusion–exclusion of four corner areas).
#[inline]
fn disc_first_quadrant_rect(xa: f64, xb: f64, ya: f64, yb: f64, h: f64) -> f64 {
    if xa >= h || ya >= h || xb <= xa || yb <= ya {
        return 0.0;
    }
    let a = disc_corner_area(xb, yb, h) - disc_corner_area(xa, yb, h);
    let b = disc_corner_area(xb, ya, h) - disc_corner_area(xa, ya, h);
    (a - b).max(0.0)
}

/// Exact area of `disc(0, h) ∩ [x0, x1] × [y0, y1]` for an axis-aligned
/// rectangle anywhere relative to the disc centre.
#[inline]
pub fn disc_rect_area(x0: f64, x1: f64, y0: f64, y1: f64, h: f64) -> f64 {
    if h <= 0.0 {
        return 0.0;
    }
    let x0 = x0.max(-h);
    let x1 = x1.min(h);
    let y0 = y0.max(-h);
    let y1 = y1.min(h);
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    // split the rectangle into sign quadrants around the disc centre
    let mut xparts = [(0.0f64, 0.0f64); 2];
    let mut nx = 0usize;
    if x1 > 0.0 {
        xparts[nx] = (x0.max(0.0), x1);
        nx += 1;
    }
    if x0 < 0.0 {
        xparts[nx] = ((-x1).max(0.0), -x0);
        nx += 1;
    }
    let mut yparts = [(0.0f64, 0.0f64); 2];
    let mut ny = 0usize;
    if y1 > 0.0 {
        yparts[ny] = (y0.max(0.0), y1);
        ny += 1;
    }
    if y0 < 0.0 {
        yparts[ny] = ((-y1).max(0.0), -y0);
        ny += 1;
    }
    let mut total = 0.0;
    for &(xa, xb) in &xparts[..nx] {
        for &(ya, yb) in &yparts[..ny] {
            total += disc_first_quadrant_rect(xa, xb, ya, yb, h);
        }
    }
    total
}

/// Exact capsule coverage for an axis-aligned stroke: the pixel square is
/// axis-aligned in local `(along, perp)` coordinates, so the strip ∩ slab
/// part is a product of two 1-D overlaps and each end cap is a disc ∩
/// axis-aligned rectangle (closed form, no polygon clipping).
#[inline]
pub fn axis_capsule_coverage(along: f64, perp: f64, len: f64, h: f64) -> f64 {
    let x0 = along - 0.5;
    let x1 = along + 0.5;
    let y0 = perp - 0.5;
    let y1 = perp + 0.5;
    // square ∩ slab ∩ strip
    let ox = (x1.min(len) - x0.max(0.0)).max(0.0);
    let sy = (y1.min(h) - y0.max(-h)).max(0.0);
    let mut area = ox * sy;
    // cap behind the start (along <= 0)
    if x0 < 0.0 {
        area += disc_rect_area(x0, x1.min(0.0), y0, y1, h);
    }
    // cap beyond the end (along >= len), shifted so the end is at 0
    if x1 > len {
        area += disc_rect_area(x0.max(len) - len, x1 - len, y0, y1, h);
    }
    area.clamp(0.0, 1.0)
}

/// Coverage of a zero-length stroke (a round dot) centred at local `(along,
/// perp)` — the disc is rotation invariant, so an axis-aligned unit square is
/// enough.
#[inline]
pub fn dot_coverage(along: f64, perp: f64, h: f64) -> f64 {
    let sq = [
        [-0.5, -0.5],
        [0.5, -0.5],
        [0.5, 0.5],
        [-0.5, 0.5],
    ];
    disc_poly_area(&sq, [along, perp], h).clamp(0.0, 1.0)
}

/// One pixel of an analytic capsule stroke, from the segment's local
/// coordinates of the pixel centre.
#[inline(always)]
pub fn capsule_pixel_coverage(
    ux: f64,
    uy: f64,
    len: f64,
    h: f64,
    sp: &StripParams,
    along: f64,
    perp: f64,
) -> f64 {
    let lim = h + HALF_DIAG;
    if along < -lim || along > len + lim || perp > lim || perp < -lim {
        return 0.0;
    }
    if len < 1e-6 {
        return dot_coverage(along, perp, h);
    }
    if along >= HALF_DIAG && along <= len - HALF_DIAG {
        if perp.abs() <= h - HALF_DIAG {
            return 1.0;
        }
        return strip_coverage(perp, h, sp);
    }
    capsule_general_sp(ux, uy, len, h, along, perp, sp)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numerical integration of `area{ n·p <= t }` over the unit square.
    fn numeric_cdf(nx: f64, ny: f64, t: f64, n: usize) -> f64 {
        let mut sum = 0.0;
        let inv = 1.0 / n as f64;
        for j in 0..n {
            let y = -0.5 + (j as f64 + 0.5) * inv;
            for i in 0..n {
                let x = -0.5 + (i as f64 + 0.5) * inv;
                if nx * x + ny * y <= t {
                    sum += 1.0;
                }
            }
        }
        sum * inv * inv
    }

    #[test]
    fn halfplane_cdf_matches_numeric() {
        let n = 400;
        for deg in [0.0f64, 5.0, 22.5, 30.0, 45.0, 60.0, 78.0, 90.0] {
            let a = deg.to_radians();
            let (nx, ny) = (a.cos(), a.sin());
            let sp = StripParams::new(nx, ny);
            for k in -12..=12 {
                let t = k as f64 * 0.06;
                let exact = halfplane_cdf(t, &sp);
                let approx = numeric_cdf(nx, ny, t, n);
                assert!(
                    (exact - approx).abs() < 0.006,
                    "deg={deg} t={t} exact={exact} approx={approx}"
                );
            }
        }
    }

    #[test]
    fn strip_coverage_is_exact_on_axis_aligned_lines() {
        for deg in [0.0f64, 90.0] {
            let a = deg.to_radians();
            let nx = a.cos();
            let ny = a.sin();
            let sp = StripParams::new(nx, ny);
            for half in [0.1, 0.325, 0.62, 0.9, 1.5, 3.0] {
                for k in -20..=20 {
                    let perp = k as f64 * 0.1;
                    let got = strip_coverage(perp, half, &sp);
                    let lo = (-half - perp).max(-0.5);
                    let hi = (half - perp).min(0.5);
                    let want = (hi - lo).clamp(0.0, 1.0);
                    assert!((got - want).abs() < 1e-12, "perp={perp} half={half} got={got} want={want}");
                }
            }
        }
    }

    #[test]
    fn strip_coverage_integrates_to_strip_width() {
        // Integrating coverage over all pixel offsets along the normal gives
        // the strip width 2*half for every orientation (Fubini: each point of
        // the unit pixel square is covered for an interval of offsets of
        // length 2*half).
        for deg in [0.0f64, 17.0, 30.0, 45.0, 70.0, 90.0] {
            let a = deg.to_radians();
            let (nx, ny) = (a.cos(), a.sin());
            let sp = StripParams::new(nx, ny);
            for half in [0.2, 0.65, 1.1] {
                let mut sum = 0.0;
                for k in -400..400 {
                    let perp = k as f64 * 0.01;
                    sum += strip_coverage(perp, half, &sp) * 0.01;
                }
                let want = 2.0 * half;
                assert!((sum - want).abs() < 0.01, "deg={deg} half={half} sum={sum} want={want}");
            }
        }
    }

    #[test]
    fn disc_poly_area_matches_numeric() {
        let sq = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
        let n = 600;
        for &(cx, cy, r) in &[
            (0.0, 0.0, 0.3),
            (0.4, 0.2, 0.65),
            (1.2, 1.1, 0.8),
            (0.1, -0.35, 1.2),
            (2.0, 0.0, 0.5),
        ] {
            let mut hits = 0u32;
            let inv = 1.0 / n as f64;
            for j in 0..n {
                let y = j as f64 * inv;
                for i in 0..n {
                    let x = i as f64 * inv;
                    let dx = x + 0.5 * inv - (0.5 + cx);
                    let dy = y + 0.5 * inv - (0.5 + cy);
                    if dx * dx + dy * dy <= r * r {
                        hits += 1;
                    }
                }
            }
            let approx = hits as f64 * inv * inv;
            let exact = disc_poly_area(&sq, [cx, cy], r);
            assert!((exact - approx).abs() < 0.004, "c=({cx},{cy}) r={r} exact={exact} approx={approx}");
        }
    }

    #[test]
    fn disc_rect_area_matches_numeric() {
        let n = 500;
        let inv = 1.0 / n as f64;
        for &(x0, x1, y0, y1, h) in &[
            (-1.5, 0.0, -0.5, 0.5, 0.625),
            (-0.8, 0.0, 0.3, 1.3, 0.875),
            (0.0, 2.0, -2.0, 2.0, 1.25),
            (0.5, 1.2, -1.2, -0.1, 0.9),
            (-2.0, 2.0, -2.0, 2.0, 0.325),
        ] {
            let mut hits = 0u32;
            for j in 0..n {
                let y = y0 + (j as f64 + 0.5) * (y1 - y0) * inv;
                for i in 0..n {
                    let x = x0 + (i as f64 + 0.5) * (x1 - x0) * inv;
                    if x * x + y * y <= h * h {
                        hits += 1;
                    }
                }
            }
            let approx = hits as f64 * inv * inv * (x1 - x0) * (y1 - y0);
            let exact = disc_rect_area(x0, x1, y0, y1, h);
            assert!(
                (exact - approx).abs() < 0.002,
                "rect=({x0},{x1},{y0},{y1}) h={h} exact={exact} approx={approx}"
            );
        }
    }

    #[test]
    fn axis_capsule_matches_general_capsule() {
        let sp = StripParams::new(0.0, 1.0);
        for &len in &[0.4f64, 3.0, 12.5, 40.0] {
            for &h in &[0.325f64, 0.625, 0.875, 1.5, 2.5] {
                for &along in &[-1.5, -0.8, -0.3, 0.0, 0.2, 0.49, 0.51, 1.3] {
                    for &perp in &[-2.0, -1.0, -0.4, 0.0, 0.35, 0.9, 1.4] {
                        for &(l, a) in &[(len, along), (len, len + along)] {
                            if a < -h - 1.0 || a > l + h + 1.0 {
                                continue;
                            }
                            let want = capsule_pixel_coverage(1.0, 0.0, l, h, &sp, a, perp);
                            let got = axis_capsule_coverage(a, perp, l, h);
                            assert!(
                                (got - want).abs() < 1e-9,
                                "len={l} h={h} along={a} perp={perp} axis={got} general={want}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn capsule_coverage_matches_dense_sampling() {
        // brute-force coverage of capsule ∩ pixel by N x N point sampling
        let n = 400u32;
        let inv = 1.0 / n as f64;
        let cases: &[(f64, f64, f64, f64, f64, f64, f64)] = &[
            // ax, ay, ux, uy, len, half, pixel centre (cx, cy) packed below
            (0.3, 0.3, 1.0, 0.0, 10.0, 0.325, 4.2),
            (0.3, 0.3, 1.0, 0.0, 10.0, 0.325, -0.1),
            (0.13, 0.41, 0.8, 0.6, 10.0, 0.62, 0.4),
            (0.13, 0.41, 0.8, 0.6, 10.0, 0.62, -0.42),
            (0.13, 0.41, 0.8, 0.6, 10.0, 0.62, 5.0),
            (2.05, 1.77, 0.6, -0.8, 3.3, 1.4, -0.3),
        ];
        for &(ax, ay, ux, uy, len, h, along_px) in cases {
            let sp = StripParams::new(-uy, ux);
            // test a few pixels around the interesting places (start, middle, end)
            for &along_px in &[along_px, 10.0, len + 0.2, len - 0.1] {
                for &perp_px in &[-h + 0.1, 0.0, 0.2, h - 0.05, h + 0.4] {
                    // pixel centre in world = a + u*along_px + n*perp_px
                    // we only need its local coordinates, which are (along_px, perp_px)
                    let _ = (ax, ay);
                    let mut hits = 0u32;
                    for j in 0..n {
                        let oy = (j as f64 + 0.5) * inv - 0.5;
                        for i in 0..n {
                            let ox = (i as f64 + 0.5) * inv - 0.5;
                            let along = along_px + ox * ux + oy * uy;
                            let perp = perp_px - ox * uy + oy * ux;
                            let t = along.clamp(0.0, len);
                            let da = along - t;
                            if da * da + perp * perp <= h * h {
                                hits += 1;
                            }
                        }
                    }
                    let approx = hits as f64 * inv * inv;
                    let exact = capsule_pixel_coverage(ux, uy, len, h, &sp, along_px, perp_px);
                    assert!(
                        (exact - approx).abs() < 0.006,
                        "along={along_px} perp={perp_px} h={h} exact={exact} approx={approx}"
                    );
                }
            }
        }
    }
}
