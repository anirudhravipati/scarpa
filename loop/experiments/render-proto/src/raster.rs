//! Tiled painters-order rasteriser with two selectable coverage methods:
//!
//! * [`Method::Analytic`] — exact box-filter capsule coverage in closed form
//!   (see `coverage.rs`), fills via supersampled scanline accumulation.
//! * [`Method::Ssaa`] — the same tile traversal and compositing, but each
//!   pixel's coverage is the fraction of an `ss x ss` grid of point samples
//!   that falls inside the capsule / polygon (SDF point sampling). This is
//!   the honest "straightforward" baseline.
//!
//! Tiles (64x64 px) are binned with each primitive's bounding box and
//! rendered in parallel; tiles own disjoint pixels, and every pixel applies
//! the primitives that cover it in the same global order, so the output is
//! bit-identical for any thread count.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::coverage::{axis_capsule_coverage, capsule_general_sp, dot_coverage, HALF_DIAG};
use crate::display::{Fill, FillSet, Prim, Stroke, BACKGROUND, DASH_OFF_MM, DASH_ON_MM};

pub const TILE: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Analytic,
    Ssaa,
}

impl Method {
    pub fn name(&self) -> &'static str {
        match self {
            Method::Analytic => "analytic",
            Method::Ssaa => "ssaa",
        }
    }
    pub fn parse(s: &str) -> Result<Method, String> {
        match s.to_ascii_lowercase().as_str() {
            "analytic" | "a" | "tile-analytic" => Ok(Method::Analytic),
            "ssaa" | "b" | "sdf" | "supersample" => Ok(Method::Ssaa),
            other => Err(format!("unknown method {other:?} (expected analytic|ssaa)")),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RasterOpts {
    pub method: Method,
    /// supersampling factor per axis for `Method::Ssaa` (1..=8)
    pub ss: u32,
    /// worker threads; 0 = available parallelism, 1 = single-threaded
    pub threads: usize,
    /// vertical sub-samples for analytic fill scanline
    pub fill_subrows: u32,
    pub bg: [u8; 3],
}

impl Default for RasterOpts {
    fn default() -> Self {
        RasterOpts {
            method: Method::Analytic,
            ss: 4,
            threads: 0,
            fill_subrows: 32,
            bg: BACKGROUND,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RenderStats {
    pub tiles: usize,
    pub tiles_nonempty: usize,
    /// primitive references pushed into tile bins
    pub binned_refs: usize,
    /// primitive references actually visited by tiles
    pub prims_drawn: usize,
    pub bin_ms: f64,
    pub raster_ms: f64,
    pub threads_used: usize,
}

#[derive(Clone)]
pub struct RenderOutput {
    pub rgb: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub stats: RenderStats,
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl Rect {
    #[inline]
    fn w(&self) -> usize {
        self.x1 - self.x0
    }
    #[inline]
    fn h(&self) -> usize {
        self.y1 - self.y0
    }
}

#[inline(always)]
fn blend_px(fb: &mut [u8], idx: usize, color: [u8; 3], cov: f64) {
    if cov <= 0.0 {
        return;
    }
    // 257-level fixed point (0..=256) so coverage 1.0 is an exact replace
    let a = if cov >= 1.0 { 256 } else { (cov * 256.0 + 0.5) as i32 };
    if a <= 0 {
        return;
    }
    let p = &mut fb[idx..idx + 3];
    let d0 = p[0] as i32;
    let d1 = p[1] as i32;
    let d2 = p[2] as i32;
    p[0] = (d0 + (((color[0] as i32 - d0) * a + 128) >> 8)) as u8;
    p[1] = (d1 + (((color[1] as i32 - d1) * a + 128) >> 8)) as u8;
    p[2] = (d2 + (((color[2] as i32 - d2) * a + 128) >> 8)) as u8;
}

/// Pixel rectangle (px0, py0, px1, py1) exclusive touched by a bbox clipped
/// to a clip rect.
#[inline]
fn bbox_pixels(b: [f64; 4], clip: Rect) -> Option<(usize, usize, usize, usize)> {
    let px0 = (b[0].floor() as i64).max(clip.x0 as i64);
    let py0 = (b[1].floor() as i64).max(clip.y0 as i64);
    let px1 = (b[2].ceil() as i64).min(clip.x1 as i64);
    let py1 = (b[3].ceil() as i64).min(clip.y1 as i64);
    if px0 >= px1 || py0 >= py1 {
        None
    } else {
        Some((px0 as usize, py0 as usize, px1 as usize, py1 as usize))
    }
}

// ------------------------------------------------------------- binning ----

fn bin_primitives(prims: &[Prim], w: usize, h: usize, tx_n: usize, ty_n: usize) -> (Vec<Vec<u32>>, usize) {
    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); tx_n * ty_n];
    let mut refs = 0usize;
    let w_i = w as i64;
    let h_i = h as i64;
    for (i, p) in prims.iter().enumerate() {
        let b = p.bbox();
        // bboxes are already expanded by at least 1 px for AA, so floor/ceil
        // is conservative; clip to the image.
        let x0 = (b[0].floor() as i64).clamp(0, w_i) as usize;
        let y0 = (b[1].floor() as i64).clamp(0, h_i) as usize;
        let x1 = (b[2].ceil() as i64).clamp(0, w_i) as usize;
        let y1 = (b[3].ceil() as i64).clamp(0, h_i) as usize;
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let tx0 = x0 / TILE;
        let tx1 = (x1 - 1) / TILE;
        let ty0 = y0 / TILE;
        let ty1 = (y1 - 1) / TILE;
        for ty in ty0..=ty1 {
            let row = ty * tx_n;
            for tx in tx0..=tx1 {
                bins[row + tx].push(i as u32);
                refs += 1;
            }
        }
    }
    (bins, refs)
}

// ------------------------------------------------------------ main entry ---

pub fn render(prims: &[Prim], w: usize, h: usize, opts: &RasterOpts) -> RenderOutput {
    let t_start = std::time::Instant::now();
    let tx_n = (w + TILE - 1) / TILE;
    let ty_n = (h + TILE - 1) / TILE;
    let n_tiles = tx_n * ty_n;
    let (bins, binned_refs) = bin_primitives(prims, w, h, tx_n, ty_n);
    let bin_ms = t_start.elapsed().as_secs_f64() * 1000.0;

    let t_raster = std::time::Instant::now();
    let mut fb = vec![0u8; w * h * 3];

    let want_threads = if opts.threads == 0 {
        std::thread::available_parallelism().map(|v| v.get()).unwrap_or(1)
    } else {
        opts.threads
    };
    let threads = want_threads.clamp(1, n_tiles.max(1));

    // Safety: every tile writes only the pixels of its own disjoint 64x64
    // rectangle inside `fb`, and tiles are handed out exactly once through
    // the atomic counter, so no two threads ever touch the same byte. The
    // Vec is not reallocated or otherwise accessed while workers run.
    struct FbPtr(*mut u8);
    unsafe impl Send for FbPtr {}
    unsafe impl Sync for FbPtr {}
    let fb_ptr = FbPtr(fb.as_mut_ptr());

    let next_tile = AtomicUsize::new(0);
    let mut drawn_refs = 0usize;
    let mut nonempty = 0usize;

    let run_tile = |t: usize, fb_ptr: &FbPtr| -> (usize, bool) {
        let tx = t % tx_n;
        let ty = t / tx_n;
        let rect = Rect {
            x0: tx * TILE,
            y0: ty * TILE,
            x1: ((tx + 1) * TILE).min(w),
            y1: ((ty + 1) * TILE).min(h),
        };
        // Safety: see FbPtr note above; the region is inside fb.
        let fb_slice: &mut [u8] =
            unsafe { std::slice::from_raw_parts_mut(fb_ptr.0.add(rect.y0 * w * 3), (rect.y1 - rect.y0) * w * 3) };
        // clear tile (row stride = w * 3)
        for row in 0..rect.h() {
            let s = &mut fb_slice[row * w * 3 + rect.x0 * 3..row * w * 3 + rect.x1 * 3];
            for px in s.chunks_exact_mut(3) {
                px[0] = opts.bg[0];
                px[1] = opts.bg[1];
                px[2] = opts.bg[2];
            }
        }
        let bin = &bins[t];
        for &pi in bin {
            match &prims[pi as usize] {
                Prim::Stroke(st) => match opts.method {
                    Method::Analytic => draw_stroke_analytic(st, fb_slice, w, rect),
                    Method::Ssaa => draw_stroke_ssaa(st, fb_slice, w, rect, opts.ss),
                },
                Prim::Fill(f) => match opts.method {
                    Method::Analytic => draw_fill_scanline(f, fb_slice, w, rect, opts.fill_subrows),
                    Method::Ssaa => draw_fill_ssaa(f, fb_slice, w, rect, opts.ss),
                },
                Prim::FillSet(s) => match opts.method {
                    Method::Analytic => draw_fillset_scanline(s, fb_slice, w, rect, opts.fill_subrows),
                    Method::Ssaa => draw_fillset_ssaa(s, fb_slice, w, rect, opts.ss),
                },
            }
        }
        (bin.len(), !bin.is_empty())
    };

    if threads <= 1 {
        for t in 0..n_tiles {
            let (n, ne) = run_tile(t, &fb_ptr);
            drawn_refs += n;
            if ne {
                nonempty += 1;
            }
        }
    } else {
        let results: Vec<(usize, usize)> = std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(threads);
            for _ in 0..threads {
                let run_tile = &run_tile;
                let next_tile = &next_tile;
                let fb_ptr = &fb_ptr;
                let bins = &bins;
                handles.push(scope.spawn(move || {
                    let mut refs = 0usize;
                    let mut ne = 0usize;
                    loop {
                        let t = next_tile.fetch_add(1, Ordering::Relaxed);
                        if t >= bins.len() {
                            break;
                        }
                        let (n, nonempty) = run_tile(t, fb_ptr);
                        refs += n;
                        if nonempty {
                            ne += 1;
                        }
                    }
                    (refs, ne)
                }));
            }
            handles.into_iter().map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        for (r, ne) in results {
            drawn_refs += r;
            nonempty += ne;
        }
    }
    let raster_ms = t_raster.elapsed().as_secs_f64() * 1000.0;
    RenderOutput {
        rgb: fb,
        width: w as u32,
        height: h as u32,
        stats: RenderStats {
            tiles: n_tiles,
            tiles_nonempty: nonempty,
            binned_refs,
            prims_drawn: drawn_refs,
            bin_ms,
            raster_ms,
            threads_used: threads,
        },
    }
}

// ----------------------------------------------------- stroke: analytic ----

fn draw_stroke_analytic(st: &Stroke, fb: &mut [u8], img_w: usize, clip: Rect) {
    let (px0, py0, px1, py1) = match bbox_pixels(st.bbox, clip) {
        Some(v) => v,
        None => return,
    };
    // Axis-aligned strokes (the majority of plan linework) take a fast path
    // that computes the strip coverage once per row (or column) and only
    // sends the two end pixels per line to the general capsule formula.
    if st.uy == 0.0 && st.ux != 0.0 {
        draw_stroke_horizontal(st, fb, img_w, clip, px0, py0, px1, py1);
    } else if st.ux == 0.0 && st.uy != 0.0 {
        draw_stroke_vertical(st, fb, img_w, clip, px0, py0, px1, py1);
    } else {
        draw_stroke_oblique(st, fb, img_w, clip, px0, py0, px1, py1);
    }
}

/// 1-D coverage of an axis-aligned strip `|perp| <= h` in a pixel interval
/// `[perp - 0.5, perp + 0.5]`.
#[inline(always)]
fn axis_strip_cov(perp_abs: f64, h: f64) -> f64 {
    let lo = (-h - perp_abs).max(-0.5);
    let hi = (h - perp_abs).min(0.5);
    (hi - lo).clamp(0.0, 1.0)
}

/// Interior index range `[lo, hi)` of pixel rows/cols whose coordinate
/// `along = (i + 0.5 - origin) * sign` lies in `[HALF_DIAG, len - HALF_DIAG]`,
/// clamped to `[start, end)`.
#[inline]
fn interior_range(origin: f64, sign: f64, len: f64, start: usize, end: usize) -> (usize, usize) {
    let at = |a: f64| origin - 0.5 + a * sign;
    let e0 = at(HALF_DIAG);
    let e1 = at(len - HALF_DIAG);
    let (xi0, xi1) = if e0 <= e1 { (e0, e1) } else { (e1, e0) };
    let lo = (xi0.ceil() as i64).clamp(start as i64, end as i64) as usize;
    let hi = ((xi1.floor() as i64 + 1).clamp(lo as i64, end as i64)) as usize;
    (lo, hi)
}

fn draw_stroke_horizontal(
    st: &Stroke,
    fb: &mut [u8],
    img_w: usize,
    clip: Rect,
    px0: usize,
    py0: usize,
    px1: usize,
    py1: usize,
) {
    let ax = st.a[0];
    let ay = st.a[1];
    let ux = st.ux; // ±1
    let uy = st.uy; // 0
    let len = st.len;
    let h = st.half;
    let col = st.color;
    let zero_len = len < 1e-6;
    let (cin0, cin1) = if zero_len {
        (px0, px0)
    } else {
        interior_range(ax, ux, len, px0, px1)
    };
    // `u32::MAX`-style marker: when the interior is empty the whole range is
    // handled by the before/after loops.
    for py in py0..py1 {
        let perp_abs = ((py as f64 + 0.5 - ay) * ux).abs();
        let cov_y = axis_strip_cov(perp_abs, h);
        if cov_y <= 0.0 {
            continue;
        }
        let row3 = (py - clip.y0) * img_w * 3;
        let px_end_before = if zero_len { px1 } else { cin0 };
        for px in px0..px_end_before.min(px1) {
            let a = (px as f64 + 0.5 - ax) * ux + ((py as f64 + 0.5 - ay) * uy);
            let p = -(px as f64 + 0.5 - ax) * uy + (py as f64 + 0.5 - ay) * ux;
            let cov = if zero_len {
                dot_coverage(a, p, h)
            } else {
                axis_capsule_coverage(a, p, len, h)
            };
            if cov > 0.0 {
                blend_px(fb, row3 + px * 3, col, cov);
            }
        }
        if !zero_len {
            for px in cin0..cin1 {
                blend_px(fb, row3 + px * 3, col, cov_y);
            }
            for px in cin1..px1 {
                let a = (px as f64 + 0.5 - ax) * ux;
                let p = (py as f64 + 0.5 - ay) * ux;
                let cov = if a >= HALF_DIAG && a <= len - HALF_DIAG {
                    cov_y
                } else {
                    axis_capsule_coverage(a, p, len, h)
                };
                if cov > 0.0 {
                    blend_px(fb, row3 + px * 3, col, cov);
                }
            }
        }
    }
}

fn draw_stroke_vertical(
    st: &Stroke,
    fb: &mut [u8],
    img_w: usize,
    clip: Rect,
    px0: usize,
    py0: usize,
    px1: usize,
    py1: usize,
) {
    let ax = st.a[0];
    let ay = st.a[1];
    let ux = st.ux; // 0
    let uy = st.uy; // ±1
    let len = st.len;
    let h = st.half;
    let col = st.color;
    let zero_len = len < 1e-6;
    let (cin0, cin1) = if zero_len {
        (py0, py0)
    } else {
        interior_range(ay, uy, len, py0, py1)
    };
    for px in px0..px1 {
        let perp_abs = (-(px as f64 + 0.5 - ax) * uy).abs();
        let cov_x = axis_strip_cov(perp_abs, h);
        if cov_x <= 0.0 {
            continue;
        }
        let col3 = px * 3;
        let py_end_before = if zero_len { py1 } else { cin0 };
        for py in py0..py_end_before.min(py1) {
            let a = (py as f64 + 0.5 - ay) * uy;
            let p = -(px as f64 + 0.5 - ax) * uy + (py as f64 + 0.5 - ay) * ux;
            let cov = if zero_len {
                dot_coverage(a, p, h)
            } else {
                axis_capsule_coverage(a, p, len, h)
            };
            if cov > 0.0 {
                blend_px(fb, (py - clip.y0) * img_w * 3 + col3, col, cov);
            }
        }
        if !zero_len {
            for py in cin0..cin1 {
                blend_px(fb, (py - clip.y0) * img_w * 3 + col3, col, cov_x);
            }
            for py in cin1..py1 {
                let a = (py as f64 + 0.5 - ay) * uy;
                let p = -(px as f64 + 0.5 - ax) * uy;
                let cov = if a >= HALF_DIAG && a <= len - HALF_DIAG {
                    cov_x
                } else {
                    axis_capsule_coverage(a, p, len, h)
                };
                if cov > 0.0 {
                    blend_px(fb, (py - clip.y0) * img_w * 3 + col3, col, cov);
                }
            }
        }
    }
}

fn draw_stroke_oblique(
    st: &Stroke,
    fb: &mut [u8],
    img_w: usize,
    clip: Rect,
    px0: usize,
    py0: usize,
    px1: usize,
    py1: usize,
) {
    let ax = st.a[0];
    let ay = st.a[1];
    let ux = st.ux;
    let uy = st.uy;
    let len = st.len;
    let h = st.half;
    let lim = h + HALF_DIAG;
    let inner = h - HALF_DIAG;
    let col = st.color;
    let sp = &st.sp;
    let inv_ux = 1.0 / ux;
    let inv_uy = 1.0 / uy;
    for py in py0..py1 {
        // Per-row x range where the pixel centre can satisfy
        // |perp| <= lim and along in [-lim, len + lim] (conservative, exact
        // for the rejection test below). Cuts the bounding-box waste on
        // diagonals, where the bbox is L^2/2 px for a ~2h*L stroke.
        let cy = py as f64 + 0.5 - ay;
        let along_a = (-lim - cy * uy) * inv_ux;
        let along_b = (len + lim - cy * uy) * inv_ux;
        let (ax0, ax1) = if along_a <= along_b { (along_a, along_b) } else { (along_b, along_a) };
        let perp_c = cy * ux;
        let p_a = (perp_c - lim) * inv_uy;
        let p_b = (perp_c + lim) * inv_uy;
        let (px_lo, px_hi) = if p_a <= p_b { (p_a, p_b) } else { (p_b, p_a) };
        let x_line = ax - 0.5;
        let xlo = (x_line + ax0.max(px_lo)).ceil() as i64;
        let xhi = (x_line + ax1.min(px_hi)).floor() as i64 + 1;
        let xs = xlo.max(px0 as i64);
        let xe = xhi.min(px1 as i64);
        if xs >= xe {
            continue;
        }
        let mut qx = xs as f64 + 0.5 - ax;
        let mut along = qx * ux + cy * uy;
        let mut perp = -qx * uy + cy * ux;
        let row3 = (py - clip.y0) * img_w * 3;
        for px in xs as usize..xe as usize {
            let a = along;
            let p = perp;
            along += ux;
            perp -= uy; // perp = -qx*uy + qy*ux
            if a < -lim || a > len + lim || p > lim || p < -lim {
                continue;
            }
            let cov = if a >= HALF_DIAG && a <= len - HALF_DIAG {
                if p.abs() <= inner {
                    1.0
                } else {
                    crate::coverage::strip_coverage(p, h, sp)
                }
            } else {
                capsule_general_sp(ux, uy, len, h, a, p, sp)
            };
            if cov > 0.0 {
                blend_px(fb, row3 + px * 3, col, cov);
            }
        }
    }
}

// -------------------------------------------------------- stroke: ssaa ----

fn draw_stroke_ssaa(st: &Stroke, fb: &mut [u8], img_w: usize, clip: Rect, ss: u32) {
    let (px0, py0, px1, py1) = match bbox_pixels(st.bbox, clip) {
        Some(v) => v,
        None => return,
    };
    let n = ss.clamp(1, 8);
    let mut ox = [0.0f64; 64];
    let mut oy = [0.0f64; 64];
    let mut count = 0usize;
    for j in 0..n {
        let y = (j as f64 + 0.5) / n as f64 - 0.5;
        for i in 0..n {
            ox[count] = (i as f64 + 0.5) / n as f64 - 0.5;
            oy[count] = y;
            count += 1;
        }
    }
    let ax = st.a[0];
    let ay = st.a[1];
    let ux = st.ux;
    let uy = st.uy;
    let len = st.len;
    let half = st.half;
    let h2 = half * half;
    let inv = 1.0 / count as f64;
    let col = st.color;
    let lim = half + HALF_DIAG;
    let lim2 = lim * lim;
    let inner = (half - HALF_DIAG).max(0.0);
    let inner2 = inner * inner;
    for py in py0..py1 {
        let cy = py as f64 + 0.5 - ay;
        let mut along = (px0 as f64 + 0.5 - ax) * ux + cy * uy;
        let mut perp = -(px0 as f64 + 0.5 - ax) * uy + cy * ux;
        let row3 = (py - clip.y0) * img_w * 3;
        for px in px0..px1 {
            let a0 = along;
            let p0 = perp;
            along += ux;
            perp -= uy; // perp = -qx*uy + qy*ux
            // quick reject / full accept on the pixel centre, same bound as analytic
            let tc = a0.clamp(0.0, len);
            let dc = (a0 - tc) * (a0 - tc) + p0 * p0;
            if dc > lim2 {
                continue;
            }
            let mut hits = 0u32;
            if inner > 0.0 && dc <= inner2 && a0 > HALF_DIAG && a0 < len - HALF_DIAG {
                hits = count as u32;
            } else {
                for k in 0..count {
                    let a = a0 + ox[k] * ux + oy[k] * uy;
                    let p = p0 - ox[k] * uy + oy[k] * ux;
                    let t = a.clamp(0.0, len);
                    let da_ = a - t;
                    if da_ * da_ + p * p <= h2 {
                        hits += 1;
                    }
                }
            }
            if hits > 0 {
                blend_px(fb, row3 + px * 3, col, hits as f64 * inv);
            }
        }
    }
}

// ------------------------------------------------------- fill: scanline ----

fn point_in_poly(px: f64, py: f64, poly: &[[f64; 2]]) -> bool {
    let n = poly.len();
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (poly[i][0], poly[i][1]);
        let (xj, yj) = (poly[j][0], poly[j][1]);
        if (yi > py) != (yj > py) {
            let x = (xj - xi) * (py - yi) / (yj - yi) + xi;
            if px < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

fn push_edges(poly: &[[f64; 2]], edges: &mut Vec<[f64; 4]>) {
    let n = poly.len();
    if n < 3 {
        return;
    }
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if a[1] != b[1] {
            edges.push([a[0], a[1], b[0], b[1]]);
        }
    }
}

/// Coverage of a set of edges in the region `[rx0, rx1) x [ry0, ry1)` by
/// `subrows` vertical sub-scanlines with exact horizontal pixel coverage
/// (non-zero winding). `cov` is row-major `rw x rh`.
fn fill_scanline_from_edges(
    edges: &[[f64; 4]],
    rx0: usize,
    ry0: usize,
    rw: usize,
    rh: usize,
    subrows: u32,
    cov: &mut [f64],
) {
    let sub = subrows.max(1) as usize;
    let weight = 1.0 / sub as f64;
    let x_min = rx0 as f64;
    let x_max = (rx0 + rw) as f64;
    let mut xs: Vec<(f64, i32)> = Vec::with_capacity(16);
    for row in 0..rh {
        let py = ry0 + row;
        for s in 0..sub {
            let y = py as f64 + (s as f64 + 0.5) * weight;
            xs.clear();
            for e in edges {
                let y0 = e[1];
                let y1 = e[3];
                // half-open edge rule: a scanline through a vertex counts it once
                if (y0 <= y && y < y1) || (y1 <= y && y < y0) {
                    let t = (y - y0) / (y1 - y0);
                    let x = e[0] + (e[2] - e[0]) * t;
                    let dir = if y1 > y0 { 1 } else { -1 };
                    xs.push((x, dir));
                }
            }
            if xs.len() < 2 {
                continue;
            }
            xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut winding = 0i32;
            let mut span_start = 0.0f64;
            for &(x, dir) in xs.iter() {
                let prev = winding;
                winding += dir;
                if prev == 0 && winding != 0 {
                    span_start = x;
                } else if prev != 0 && winding == 0 {
                    let xa = span_start.max(x_min);
                    let xb = x.max(x_min).min(x_max);
                    if xb > xa {
                        // horizontal span: fractional first / last column,
                        // full weight for the columns in between
                        let c_first = (xa.floor() as usize).min(rx0 + rw - 1);
                        let c_last = ((xb.ceil() as usize).saturating_sub(1)).clamp(c_first, rx0 + rw - 1);
                        let row_cov = &mut cov[row * rw..(row + 1) * rw];
                        if c_first == c_last {
                            row_cov[c_first - rx0] += (xb - xa) * weight;
                        } else {
                            row_cov[c_first - rx0] += ((c_first + 1) as f64 - xa) * weight;
                            let m0 = c_first + 1 - rx0;
                            let m1 = c_last - rx0;
                            for v in &mut row_cov[m0..m1] {
                                *v += weight;
                            }
                            row_cov[c_last - rx0] += (xb - c_last as f64) * weight;
                        }
                    }
                }
            }
        }
    }
    // clamp (overlapping same-sign sub-polygons can only reach 1; guard anyway)
    for v in cov.iter_mut() {
        if *v > 1.0 {
            *v = 1.0;
        }
    }
}

fn composite_coverage(cov: &[f64], color: [u8; 3], fb: &mut [u8], img_w: usize, clip_y0: usize, px0: usize, py0: usize, rw: usize, rh: usize) {
    for row in 0..rh {
        let row3 = (py0 + row - clip_y0) * img_w * 3;
        for col in 0..rw {
            let c = cov[row * rw + col];
            if c > 0.0 {
                blend_px(fb, row3 + (px0 + col) * 3, color, c);
            }
        }
    }
}

fn draw_fill_scanline(f: &Fill, fb: &mut [u8], img_w: usize, clip: Rect, subrows: u32) {
    let (px0, py0, px1, py1) = match bbox_pixels(f.bbox, clip) {
        Some(v) => v,
        None => return,
    };
    let rw = px1 - px0;
    let rh = py1 - py0;
    let mut edges: Vec<[f64; 4]> = Vec::with_capacity(f.poly.len());
    push_edges(&f.poly, &mut edges);
    let mut cov = vec![0.0f64; rw * rh];
    fill_scanline_from_edges(&edges, px0, py0, rw, rh, subrows, &mut cov);
    composite_coverage(&cov, f.color, fb, img_w, clip.y0, px0, py0, rw, rh);
}

fn draw_fillset_scanline(s: &FillSet, fb: &mut [u8], img_w: usize, clip: Rect, subrows: u32) {
    let (px0, py0, px1, py1) = match bbox_pixels(s.bbox, clip) {
        Some(v) => v,
        None => return,
    };
    let rw = px1 - px0;
    let rh = py1 - py0;
    let mut edges: Vec<[f64; 4]> = Vec::with_capacity(s.quads.len() * 4);
    for q in &s.quads {
        push_edges(q, &mut edges);
    }
    let mut cov = vec![0.0f64; rw * rh];
    fill_scanline_from_edges(&edges, px0, py0, rw, rh, subrows, &mut cov);
    composite_coverage(&cov, s.color, fb, img_w, clip.y0, px0, py0, rw, rh);
}

fn sample_offsets(ss: u32) -> ([f64; 64], [f64; 64], usize) {
    let n = ss.clamp(1, 8);
    let mut ox = [0.0f64; 64];
    let mut oy = [0.0f64; 64];
    let mut count = 0usize;
    for j in 0..n {
        let y = (j as f64 + 0.5) / n as f64 - 0.5;
        for i in 0..n {
            ox[count] = (i as f64 + 0.5) / n as f64 - 0.5;
            oy[count] = y;
            count += 1;
        }
    }
    (ox, oy, count)
}

fn fill_ssaa_cov(fb: &mut [u8], img_w: usize, clip: Rect, px0: usize, py0: usize, px1: usize, py1: usize, color: [u8; 3], ss: u32, inside: impl Fn(f64, f64) -> bool) {
    let (ox, oy, count) = sample_offsets(ss);
    let inv = 1.0 / count as f64;
    for py in py0..py1 {
        let row3 = (py - clip.y0) * img_w * 3;
        for px in px0..px1 {
            let cx = px as f64 + 0.5;
            let cy = py as f64 + 0.5;
            let mut hits = 0u32;
            for k in 0..count {
                if inside(cx + ox[k], cy + oy[k]) {
                    hits += 1;
                }
            }
            if hits > 0 {
                blend_px(fb, row3 + px * 3, color, hits as f64 * inv);
            }
        }
    }
}

fn draw_fill_ssaa(f: &Fill, fb: &mut [u8], img_w: usize, clip: Rect, ss: u32) {
    let (px0, py0, px1, py1) = match bbox_pixels(f.bbox, clip) {
        Some(v) => v,
        None => return,
    };
    fill_ssaa_cov(fb, img_w, clip, px0, py0, px1, py1, f.color, ss, |x, y| point_in_poly(x, y, &f.poly));
}

fn draw_fillset_ssaa(s: &FillSet, fb: &mut [u8], img_w: usize, clip: Rect, ss: u32) {
    let (px0, py0, px1, py1) = match bbox_pixels(s.bbox, clip) {
        Some(v) => v,
        None => return,
    };
    fill_ssaa_cov(fb, img_w, clip, px0, py0, px1, py1, s.color, ss, |x, y| {
        s.quads.iter().any(|q| point_in_poly(x, y, q))
    });
}

// ------------------------------------------------------------ reference ----

fn reference_fill_poly(buf: &mut [u8], sw: usize, sh: usize, poly: &[[f64; 2]], bbox: [f64; 4], scale: f64, color: [u8; 3]) {
    let b = [bbox[0] * scale, bbox[1] * scale, bbox[2] * scale, bbox[3] * scale];
    let sx0 = (b[0].floor() as i64).clamp(0, sw as i64) as usize;
    let sy0 = (b[1].floor() as i64).clamp(0, sh as i64) as usize;
    let sx1 = (b[2].ceil() as i64).clamp(0, sw as i64) as usize;
    let sy1 = (b[3].ceil() as i64).clamp(0, sh as i64) as usize;
    for sy in sy0..sy1 {
        let cy = sy as f64 + 0.5;
        for sx in sx0..sx1 {
            let cx = sx as f64 + 0.5;
            if point_in_poly(cx, cy, poly) {
                let idx = (sy * sw + sx) * 3;
                buf[idx] = color[0];
                buf[idx + 1] = color[1];
                buf[idx + 2] = color[2];
            }
        }
    }
}

/// Brute-force reference: rasterise every primitive with 1-bit coverage into
/// an `n`-times-larger RGB buffer (i.e. n x n point samples per output pixel,
/// last writer wins in painter order), then box-average n x n blocks down.
/// Deterministic and independent of the tile code paths.
pub fn render_reference(prims: &[Prim], w: usize, h: usize, n: u32) -> Vec<u8> {
    let n = n.max(1) as usize;
    let sw = w * n;
    let sh = h * n;
    let mut buf = vec![255u8; sw * sh * 3];
    let scale = n as f64;

    for prim in prims {
        match prim {
            Prim::Stroke(st) => {
                // scale geometry to sample space
                let ax = st.a[0] * scale;
                let ay = st.a[1] * scale;
                let bx = st.b[0] * scale;
                let by = st.b[1] * scale;
                let half = st.half * scale;
                let half2 = half * half;
                let dx = bx - ax;
                let dy = by - ay;
                let l2 = dx * dx + dy * dy;
                let b = [st.bbox[0] * scale, st.bbox[1] * scale, st.bbox[2] * scale, st.bbox[3] * scale];
                let sx0 = (b[0].floor() as i64).clamp(0, sw as i64) as usize;
                let sy0 = (b[1].floor() as i64).clamp(0, sh as i64) as usize;
                let sx1 = (b[2].ceil() as i64).clamp(0, sw as i64) as usize;
                let sy1 = (b[3].ceil() as i64).clamp(0, sh as i64) as usize;
                for sy in sy0..sy1 {
                    let cy = sy as f64 + 0.5;
                    for sx in sx0..sx1 {
                        let cx = sx as f64 + 0.5;
                        let t = if l2 > 0.0 {
                            (((cx - ax) * dx + (cy - ay) * dy) / l2).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let qx = cx - (ax + dx * t);
                        let qy = cy - (ay + dy * t);
                        if qx * qx + qy * qy <= half2 {
                            let idx = (sy * sw + sx) * 3;
                            buf[idx] = st.color[0];
                            buf[idx + 1] = st.color[1];
                            buf[idx + 2] = st.color[2];
                        }
                    }
                }
            }
            Prim::Fill(f) => {
                let poly: Vec<[f64; 2]> = f.poly.iter().map(|p| [p[0] * scale, p[1] * scale]).collect();
                reference_fill_poly(&mut buf, sw, sh, &poly, f.bbox, scale, f.color);
            }
            Prim::FillSet(s) => {
                for q in &s.quads {
                    let quad: Vec<[f64; 2]> = q.iter().map(|p| [p[0] * scale, p[1] * scale]).collect();
                    reference_fill_poly(&mut buf, sw, sh, &quad, s.bbox, scale, s.color);
                }
            }
        }
    }

    // box downsample n x n
    let mut out = vec![0u8; w * h * 3];
    let nn = (n * n) as f64;
    for py in 0..h {
        for px in 0..w {
            let mut sum0 = 0u32;
            let mut sum1 = 0u32;
            let mut sum2 = 0u32;
            for sy in 0..n {
                let row = ((py * n + sy) * sw + px * n) * 3;
                for sx in 0..n {
                    let idx = row + sx * 3;
                    sum0 += buf[idx] as u32;
                    sum1 += buf[idx + 1] as u32;
                    sum2 += buf[idx + 2] as u32;
                }
            }
            let o = (py * w + px) * 3;
            out[o] = (sum0 as f64 / nn).round() as u8;
            out[o + 1] = (sum1 as f64 / nn).round() as u8;
            out[o + 2] = (sum2 as f64 / nn).round() as u8;
        }
    }
    out
}

/// Channels exceeding a threshold, plus max / mean absolute channel diffs.
pub fn diff_stats(a: &[u8], b: &[u8]) -> (u32, f64, [u64; 4]) {
    assert_eq!(a.len(), b.len());
    let mut max = 0u32;
    let mut sum = 0u64;
    let mut counts = [0u64; 4]; // >2, >8, >16, >32
    for (&x, &y) in a.iter().zip(b.iter()) {
        let d = (x as i32 - y as i32).unsigned_abs();
        max = max.max(d);
        sum += d as u64;
        if d > 2 {
            counts[0] += 1;
        }
        if d > 8 {
            counts[1] += 1;
        }
        if d > 16 {
            counts[2] += 1;
        }
        if d > 32 {
            counts[3] += 1;
        }
    }
    (max, sum as f64 / a.len() as f64, counts)
}

/// Constants used by the benchmark/report (kept here so the numbers printed
/// by the CLI and the notes in docs/research/experiments-render.md agree).
pub const DASH_PATTERN_MM: (f64, f64) = (DASH_ON_MM, DASH_OFF_MM);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{build_display_list, View};
    use crate::plan::parse_plan;

    fn plan_one(kind_fields: &str) -> crate::plan::Plan {
        let json = format!(
            r##"{{"schema":"scarpa.plan/1","paper":{{"width_um":24000,"height_um":24000}},
            "layers":[{{"name":"0","color":"#000000","lineweight_mm":0.5,"linetype":"continuous","visible":true,"locked":false}}],
            "entities":[{{"id":"e1","layer":"0","state":"confirmed",{kind_fields}}}]}}"##
        );
        parse_plan(&json).unwrap()
    }

    #[test]
    #[ignore]
    fn debug_work_estimate() {
        use crate::synth::synth_plan;
        let view = View::from_size(400_000, 280_000, 2000, 1400);
        for n in [1000usize, 10_000, 100_000] {
            let plan = synth_plan(n, 400_000, 280_000, view.px_per_mm, 42);
            let dl = build_display_list(&plan, &view);
            let (mut sb, mut sb_wall, mut sb_prop, mut sb_diag, mut fpx, mut fset_px, mut edges, mut fset_edges) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0usize, 0usize);
            for p in &dl.prims {
                match p {
                    Prim::Stroke(s) => {
                        let b = s.bbox;
                        let area = (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0);
                        sb += area;
                        if s.color == [0x7C, 0x3A, 0xED] { sb_prop += area; }
                        else if s.ux.abs() > 0.999 || s.uy.abs() > 0.999 { sb_wall += area; } else { sb_diag += area; }
                    }
                    Prim::Fill(f) => {
                        let b = f.bbox;
                        fpx += (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0);
                        edges += f.poly.len();
                    }
                    Prim::FillSet(s) => {
                        let b = s.bbox;
                        fset_px += (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0);
                        fset_edges += s.quads.len() * 4;
                    }
                }
            }
            eprintln!("n={n}: strokes bbox px={sb:.0} (axis {sb_wall:.0} diag {sb_diag:.0} proposed dashes {sb_prop:.0})  Fill bbox px={fpx:.0} edges={edges}  FillSet bbox px={fset_px:.0} quads*4={fset_edges}");
        }
    }

    #[test]
    fn single_line_analytic_matches_reference() {
        // 48 x 48 px at 5 px/mm (4.8 mm paper, slightly cropped by the paper)
        for fields in [
            r#""kind":"line","a_um":[5000,2000],"b_um":[5000,9000]"#,
            r#""kind":"line","a_um":[2000,2000],"b_um":[9000,9000]"#,
            r#""kind":"line","a_um":[3000,3000],"b_um":[9000,5000]"#,
        ] {
            let plan = plan_one(fields);
            let view = View::from_size(plan.paper.width_um, plan.paper.height_um, 120, 120);
            let dl = build_display_list(&plan, &view);
            let opts = RasterOpts { method: Method::Analytic, threads: 1, ..RasterOpts::default() };
            let a = render(&dl.prims, 120, 120, &opts).rgb;
            let r = render_reference(&dl.prims, 120, 120, 32);
            let (max, mean, over) = diff_stats(&a, &r);
            eprintln!("{fields}\n  max={max} mean={mean} over={over:?} prims={}", dl.prims.len());
            assert!(max <= 8, "max diff {max}");
        }
    }
}
