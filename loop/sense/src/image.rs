//! Deterministic raster sensor for `scarpa.sensed/1` (v0).
//!
//! Pipeline (no LLM, no network, no OpenCV):
//! 1. decode PNG to 8-bit luma;
//! 2. Otsu threshold → bright paper mask → 4-connected bright components (all pieces above a
//!    size floor, so a closed border frame separating the outer paper ring from the interior
//!    does not shrink the sheet) → boundary convex hull → four corners (trim raster jitter,
//!    maximum-area quadrilateral) → validate quadrilateral;
//! 3. 3×3 homography (8×8 Gaussian elimination) from the detected quad to a rectified paper
//!    raster (default 1200 px wide, aspect preserved) and bilinear warp;
//! 4. ignore a 14 mm band around the paper edge (border frame / registration marks), binarise
//!    ink as luma < 0.5 × paper white level, close 3×3 pinholes, drop tiny ink components;
//! 5. Zhang–Suen thinning → skeleton graph (8-neighbour with staircase-triangle correction) →
//!    prune sideways spurs while keeping straight terminal continuations → trace chains →
//!    drop short pinhole "bubble" chains → merge chains that continue straight (within 25°)
//!    through a junction (e.g. a partition meeting a wall) → Ramer–Douglas–Peucker (0.9 mm);
//! 6. classify 2-point chains as lines, longer ones as polylines (closed when the traced chain
//!    was a cycle); compute `residual_um` = RMS distance of the component's original ink
//!    pixels to the fitted segment chain (so it includes the stroke half-width), and
//!    `confidence = clamp(1 - residual/2000 µm)` — a bounded heuristic scale, not a
//!    probability.
//!
//! Honesty notes:
//! * `calibration` is `"known"` only when the caller declared the paper size **and** the
//!   paper quad was detected; otherwise `"unclaimed"` with the basis in `paper.note`.
//! * the v0 sensor has no text/arc/circle recognition: arcs and circles come out as open or
//!   closed polylines, text is sensed as strokes (or missed if small).
//! * the paper must be roughly upright: the detected top-left image corner is mapped to the
//!   top-left paper corner; 90°/180° orientations are not resolved.
//! * `residual_um` is the RMS distance of original ink pixels to the fitted segment chain
//!   (stroke half-width included, so a crisp 0.9 mm stroke sheet measures roughly
//!   0.25–0.4 mm, not zero); `confidence` is the bounded `clamp(1 - residual/2000 µm)`
//!   heuristic, not a probability.

use std::collections::{BTreeMap, HashSet};

use crate::geom::{
    convex_hull, dist, homography_apply, homography_from_quads, homography_invert, point_line_distance,
    point_segment_distance, polygon_area, polyline_length, rdp, Pt,
};
use crate::schema::{Calibration, Entity, Paper, SensedDrawing, Source, SourceKind};
use crate::{fmt_um_as_mm, image_err, png_err, sha256_hex, SenseError};

/// Default rectified paper width in pixels.
pub const DEFAULT_MAX_RES: u32 = 1200;
pub const MIN_MAX_RES: u32 = 200;
pub const MAX_MAX_RES: u32 = 4000;
/// Paper frame assumed when the caller declares none (A3 landscape, 420×297 mm).
pub const DEFAULT_ASSUMED_PAPER_UM: (i64, i64) = (420_000, 297_000);
/// Width of the paper-edge band (mm) that is never sensed (border frame / registration marks).
pub const BORDER_IGNORE_MM: f64 = 14.0;
/// Ramer–Douglas–Peucker tolerance in paper millimetres.
pub const RDP_EPS_MM: f64 = 0.9;
/// Skeleton spurs shorter than this (mm) are pruning artefacts.
pub const SPUR_MM: f64 = 2.5;
/// Entities shorter than this (mm) are discarded.
pub const MIN_ENTITY_LEN_MM: f64 = 2.0;
/// Residual (µm) at which confidence reaches zero.
pub const NOMINAL_RESIDUAL_UM: f64 = 2000.0;

const MIN_COMPONENT_AREA_AT_1200: f64 = 40.0;
const MAX_PIXELS: usize = 100_000_000;
const MAX_SIDE: usize = 20_000;
/// Maximum normalised decoded frame the sensor will allocate (4 bytes × MAX_PIXELS:
/// worst-case RGBA-normalised 100 MP frame = 400 MB; luma output adds 100 MB).
const MAX_DECODED_FRAME_BYTES: usize = MAX_PIXELS * 4;
/// Chains at a junction merge when their outgoing directions are at least 155° apart
/// (`cos 25°`), i.e. within 25° of a straight continuation.
const MERGE_COS: f64 = 0.906_307_786_787_011_6; // cos(25°)
/// Direction probe distance along a skeleton chain (px): far enough that a 1–2 px junction
/// jog does not read as a bend, short enough for genuinely short branches.
const DIR_LOOK_PX: usize = 10;

/// Options for [`sense_png`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageOptions {
    /// Declared paper size in micrometres; `None` → calibration is `unclaimed`.
    pub paper_um: Option<(i64, i64)>,
    /// Rectified paper width in pixels (`None` → [`DEFAULT_MAX_RES`]).
    pub max_res: Option<u32>,
}

impl Default for ImageOptions {
    fn default() -> Self {
        Self { paper_um: None, max_res: None }
    }
}

/// 8-bit grayscale image.
struct Gray {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((77u32 * r as u32 + 150 * g as u32 + 29 * b as u32) >> 8) as u8
}

fn over_white(c: u8, a: u8) -> u8 {
    ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8
}

fn validate_dimensions(w: usize, h: usize) -> Result<(), SenseError> {
    if w < 16 || h < 16 {
        return Err(png_err(format!("image too small ({w}x{h} px); need at least 16x16")));
    }
    if w > MAX_SIDE || h > MAX_SIDE || w.saturating_mul(h) > MAX_PIXELS {
        return Err(png_err(format!(
            "image dimensions {w}x{h} exceed limits ({MAX_SIDE} px per side, 100 MP)"
        )));
    }
    Ok(())
}

fn decode_gray(bytes: &[u8]) -> Result<Gray, SenseError> {
    let mut dec = png::Decoder::new_with_limits(
        std::io::Cursor::new(bytes),
        png::Limits { bytes: MAX_DECODED_FRAME_BYTES },
    );
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec
        .read_info()
        .map_err(|e| png_err(format!("cannot decode PNG: {e}")))?;
    // Validate header dimensions before computing/allocating any frame-sized buffer.
    let (w, h) = {
        let header = reader.info();
        (header.width as usize, header.height as usize)
    };
    validate_dimensions(w, h)?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| png_err("PNG image is too large to decode"))?;
    if size > MAX_DECODED_FRAME_BYTES {
        return Err(png_err(format!(
            "decoded PNG frame {size} bytes exceeds limit ({MAX_DECODED_FRAME_BYTES} bytes)"
        )));
    }
    let mut buf = vec![0u8; size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| png_err(format!("cannot decode PNG frame: {e}")))?;
    if info.width as usize != w || info.height as usize != h {
        return Err(png_err(format!(
            "decoded PNG frame is {}x{} px but the header declared {w}x{h} px",
            info.width, info.height
        )));
    }
    if info.bit_depth != png::BitDepth::Eight {
        return Err(png_err(format!(
            "unsupported PNG bit depth after normalization: {:?}",
            info.bit_depth
        )));
    }
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1usize,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => {
            return Err(png_err(format!(
                "unsupported PNG color type after normalization: {other:?}"
            )))
        }
    };
    let stride = info.line_size;
    if stride < w * channels || buf.len() < stride * h {
        return Err(png_err("decoded PNG frame is shorter than expected"));
    }
    let mut px = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let o = y * stride + x * channels;
            px[y * w + x] = match channels {
                1 => buf[o],
                2 => over_white(buf[o], buf[o + 1]),
                3 => luma(buf[o], buf[o + 1], buf[o + 2]),
                _ => {
                    let a = buf[o + 3];
                    luma(over_white(buf[o], a), over_white(buf[o + 1], a), over_white(buf[o + 2], a))
                }
            };
        }
    }
    Ok(Gray { w, h, px })
}

/// Otsu threshold plus the luma gap between the two class means.
fn otsu(g: &Gray) -> (u8, f64) {
    let mut hist = [0u64; 256];
    for &v in &g.px {
        hist[v as usize] += 1;
    }
    let total: u64 = g.px.len() as u64;
    let mut sum_all: f64 = 0.0;
    for (v, &c) in hist.iter().enumerate() {
        sum_all += v as f64 * c as f64;
    }
    let mut w_b: u64 = 0;
    let mut sum_b = 0.0f64;
    let mut best_var = -1.0f64;
    let mut best_t = 127usize;
    let mut best_gap = 0.0f64;
    for t in 0..256usize {
        w_b += hist[t];
        if w_b == 0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0 {
            break;
        }
        sum_b += t as f64 * hist[t] as f64;
        let m_b = sum_b / w_b as f64;
        let m_f = (sum_all - sum_b) / w_f as f64;
        let var = w_b as f64 * w_f as f64 * (m_b - m_f) * (m_b - m_f);
        if var > best_var {
            best_var = var;
            best_t = t;
            best_gap = m_f - m_b;
        }
    }
    if best_var < 0.0 {
        return (127, 0.0);
    }
    (best_t as u8, best_gap)
}

enum QuadOutcome {
    Found([Pt; 4]),
    NotFound(String),
}

fn argmax_index<T: Copy + PartialOrd>(items: impl Iterator<Item = (usize, T)>, init: T) -> usize {
    let mut best_i = 0usize;
    let mut best = init;
    for (i, v) in items {
        if v > best {
            best = v;
            best_i = i;
        }
    }
    best_i
}

fn select_quad(hull: &[Pt], img_w: usize, img_h: usize) -> Result<[Pt; 4], String> {
    if hull.len() < 4 {
        return Err(format!(
            "paper region convex hull has only {} corners (need 4)",
            hull.len()
        ));
    }
    let mut hull: Vec<Pt> = hull.to_vec();
    // 1. Trim raster jitter: drop the flattest vertex while it is within 2 px of its chord.
    const JITTER_PX: f64 = 2.0;
    while hull.len() > 4 {
        let n = hull.len();
        let mut min_i = 0usize;
        let mut min_h = f64::INFINITY;
        for i in 0..n {
            let prev = hull[(i + n - 1) % n];
            let next = hull[(i + 1) % n];
            let h = point_line_distance(hull[i], prev, next);
            if h < min_h {
                min_h = h;
                min_i = i;
            }
        }
        if min_h <= JITTER_PX {
            hull.remove(min_i);
        } else {
            break;
        }
    }
    // 2. Still more than four corners: keep the maximum-area quadrilateral.
    while hull.len() > 4 {
        let n = hull.len();
        if n <= 28 {
            let mut best_area = -1.0f64;
            let mut best_idx = [0usize; 4];
            for i in 0..n {
                for j in (i + 1)..n {
                    for k in (j + 1)..n {
                        for l in (k + 1)..n {
                            let q = [hull[i], hull[j], hull[k], hull[l]];
                            let a = polygon_area(&q);
                            if a > best_area {
                                best_area = a;
                                best_idx = [i, j, k, l];
                            }
                        }
                    }
                }
            }
            let chosen: Vec<Pt> = best_idx.iter().map(|&i| hull[i]).collect();
            hull = chosen;
            break;
        }
        // Too many vertices for brute force: drop the vertex with the smallest triangle.
        let mut min_i = 0usize;
        let mut min_a = f64::INFINITY;
        for i in 0..n {
            let prev = hull[(i + n - 1) % n];
            let next = hull[(i + 1) % n];
            let a = point_line_distance(hull[i], prev, next) * dist(prev, next);
            if a < min_a {
                min_a = a;
                min_i = i;
            }
        }
        hull.remove(min_i);
    }
    if hull.len() != 4 {
        return Err(format!("could not reduce paper hull to 4 corners (got {})", hull.len()));
    }
    // 3. Order as top-left, top-right, bottom-right, bottom-left (image coordinates, y down).
    let n = hull.len();
    let diag: Vec<f64> = hull.iter().map(|p| p.x + p.y).collect();
    let tl_i = argmax_index(diag.iter().enumerate().map(|(i, &v)| (i, -v)), f64::NEG_INFINITY);
    let prev = hull[(tl_i + n - 1) % n];
    let next = hull[(tl_i + 1) % n];
    let step: isize = if next.x > prev.x || (next.x == prev.x && next.y < prev.y) { 1 } else { -1 };
    let at = |k: isize| -> Pt { hull[(((tl_i as isize + k * step) % 4) + 4) as usize % 4] };
    let corners = [at(0), at(1), at(2), at(3)];

    // 4. Validate the quadrilateral.
    let area = polygon_area(&corners);
    let img_area = (img_w * img_h) as f64;
    if area < 0.03 * img_area {
        return Err(format!(
            "detected quad covers only {:.1}% of the image (need >= 3%)",
            100.0 * area / img_area
        ));
    }
    let mut min_edge = f64::INFINITY;
    for i in 0..4 {
        min_edge = min_edge.min(dist(corners[i], corners[(i + 1) % 4]));
    }
    if min_edge < 20.0 {
        return Err(format!("detected quad has a degenerate edge ({min_edge:.1} px)"));
    }
    let mut sign = 0.0f64;
    for i in 0..4 {
        let a = corners[i];
        let b = corners[(i + 1) % 4];
        let c = corners[(i + 2) % 4];
        let cr = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        if cr.abs() < 1e-6 {
            return Err("detected quad is degenerate".into());
        }
        let s = if cr > 0.0 { 1.0 } else { -1.0 };
        if sign == 0.0 {
            sign = s;
        } else if s != sign {
            return Err("detected quad is not convex".into());
        }
    }
    Ok(corners)
}

fn detect_paper_quad(g: &Gray) -> QuadOutcome {
    let (w, h) = (g.w, g.h);
    let (thr, gap) = otsu(g);
    if gap < 25.0 {
        return QuadOutcome::NotFound(format!(
            "low contrast between bright and dark regions (luma gap {gap:.0})"
        ));
    }
    let n = w * h;
    let mut bright = vec![false; n];
    let mut count = 0usize;
    for i in 0..n {
        if g.px[i] > thr {
            bright[i] = true;
            count += 1;
        }
    }
    let frac = count as f64 / n as f64;
    if !(0.05..=0.95).contains(&frac) {
        return QuadOutcome::NotFound(format!(
            "bright region covers {:.0}% of the image (need 5-95%)",
            frac * 100.0
        ));
    }
    // Label 4-connected bright components. The paper white can be split into several large
    // pieces by ink that spans the sheet (e.g. a closed border frame separates the outer
    // paper ring from the interior), so the hull is built from every bright component above
    // a size floor; small bright speckle on the dark background is excluded.
    let mut labels = vec![0u32; n];
    let mut sizes: Vec<usize> = vec![0]; // index 0 = dark background
    let mut stack: Vec<u32> = Vec::new();
    for start in 0..n {
        if !bright[start] || labels[start] != 0 {
            continue;
        }
        let label = sizes.len() as u32;
        labels[start] = label;
        stack.push(start as u32);
        let mut size = 0usize;
        while let Some(i) = stack.pop() {
            let idx = i as usize;
            size += 1;
            let x = idx % w;
            let y = idx / w;
            if x > 0 && bright[idx - 1] && labels[idx - 1] == 0 {
                labels[idx - 1] = label;
                stack.push((idx - 1) as u32);
            }
            if x + 1 < w && bright[idx + 1] && labels[idx + 1] == 0 {
                labels[idx + 1] = label;
                stack.push((idx + 1) as u32);
            }
            if y > 0 && bright[idx - w] && labels[idx - w] == 0 {
                labels[idx - w] = label;
                stack.push((idx - w) as u32);
            }
            if y + 1 < h && bright[idx + w] && labels[idx + w] == 0 {
                labels[idx + w] = label;
                stack.push((idx + w) as u32);
            }
        }
        sizes.push(size);
    }
    let max_size = sizes.iter().copied().max().unwrap_or(0);
    let area_frac = max_size as f64 / n as f64;
    if area_frac < 0.03 {
        return QuadOutcome::NotFound(format!(
            "largest bright region covers only {:.1}% of the image (need >= 3%)",
            area_frac * 100.0
        ));
    }
    let min_size = (((n as f64) * 0.003).ceil() as usize).max(64).min(max_size);
    let mut boundary: Vec<Pt> = Vec::new();
    for idx in 0..n {
        let l = labels[idx];
        if l == 0 || sizes[l as usize] < min_size {
            continue;
        }
        let x = idx % w;
        let y = idx / w;
        let is_boundary = x == 0
            || y == 0
            || x + 1 == w
            || y + 1 == h
            || labels[idx - 1] != l
            || labels[idx + 1] != l
            || labels[idx - w] != l
            || labels[idx + w] != l;
        if is_boundary {
            boundary.push(Pt::new(x as f64 + 0.5, y as f64 + 0.5));
        }
    }
    let hull = convex_hull(&boundary);
    match select_quad(&hull, w, h) {
        Ok(q) => QuadOutcome::Found(q),
        Err(reason) => QuadOutcome::NotFound(reason),
    }
}

fn sample_bilinear(img: &Gray, p: Pt) -> u8 {
    let fx = p.x - 0.5;
    let fy = p.y - 0.5;
    let x0 = fx.floor();
    let y0 = fy.floor();
    let tx = fx - x0;
    let ty = fy - y0;
    let xi = x0 as i64;
    let yi = y0 as i64;
    let get = |x: i64, y: i64| -> f64 {
        let xc = x.clamp(0, img.w as i64 - 1) as usize;
        let yc = y.clamp(0, img.h as i64 - 1) as usize;
        img.px[yc * img.w + xc] as f64
    };
    let v00 = get(xi, yi);
    let v10 = get(xi + 1, yi);
    let v01 = get(xi, yi + 1);
    let v11 = get(xi + 1, yi + 1);
    let top = v00 * (1.0 - tx) + v10 * tx;
    let bot = v01 * (1.0 - tx) + v11 * tx;
    (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u8
}

struct Rectified {
    w: usize,
    h: usize,
    px: Vec<u8>,
    quad_found: bool,
    not_found_reason: Option<String>,
}

fn rectify(gray: &Gray, paper_w_mm: f64, paper_h_mm: f64, rect_w: usize) -> Result<Rectified, SenseError> {
    let mut reason: Option<String> = None;
    let mut mapping: Option<(usize, [[f64; 3]; 3])> = None;
    match detect_paper_quad(gray) {
        QuadOutcome::Found(q) => {
            let rect_h = ((rect_w as f64) * (paper_h_mm / paper_w_mm)).round().max(16.0) as usize;
            let dst = [
                Pt::new(0.0, 0.0),
                Pt::new(rect_w as f64, 0.0),
                Pt::new(rect_w as f64, rect_h as f64),
                Pt::new(0.0, rect_h as f64),
            ];
            match homography_from_quads(q, dst) {
                Some(h) => mapping = Some((rect_h, h)),
                None => reason = Some("homography from the detected paper quad is singular".into()),
            }
        }
        QuadOutcome::NotFound(r) => reason = Some(r),
    }
    let (quad_found, rect_h, h) = match mapping {
        Some((rh, h)) => (true, rh, h),
        None => {
            let rh = ((rect_w as f64) * (gray.h as f64 / gray.w as f64)).round().max(16.0) as usize;
            let img = [
                Pt::new(0.0, 0.0),
                Pt::new(gray.w as f64, 0.0),
                Pt::new(gray.w as f64, gray.h as f64),
                Pt::new(0.0, gray.h as f64),
            ];
            let dst = [
                Pt::new(0.0, 0.0),
                Pt::new(rect_w as f64, 0.0),
                Pt::new(rect_w as f64, rh as f64),
                Pt::new(0.0, rh as f64),
            ];
            let h = homography_from_quads(img, dst)
                .ok_or_else(|| image_err("cannot map the image frame onto the rectified paper"))?;
            (false, rh, h)
        }
    };
    let h_inv = homography_invert(&h)
        .ok_or_else(|| image_err("rectification homography cannot be inverted"))?;
    let mut px = vec![0u8; rect_w * rect_h];
    for j in 0..rect_h {
        for i in 0..rect_w {
            let q = homography_apply(&h_inv, Pt::new(i as f64 + 0.5, j as f64 + 0.5))
                .ok_or_else(|| image_err("rectification homography maps a paper pixel to infinity"))?;
            px[j * rect_w + i] = sample_bilinear(gray, q);
        }
    }
    Ok(Rectified {
        w: rect_w,
        h: rect_h,
        px,
        quad_found,
        not_found_reason: if quad_found { None } else { reason },
    })
}

#[derive(Clone, Debug)]
struct Chain {
    pixels: Vec<(i32, i32)>,
    closed: bool,
}

/// Zhang–Suen thinning. Input pixels are unique rectified coordinates; output is the sorted
/// (row-major) skeleton pixel set.
fn zhang_suen(pixels: &[(usize, usize)]) -> Vec<(usize, usize)> {
    if pixels.len() < 2 {
        return Vec::new();
    }
    let x0 = pixels.iter().map(|p| p.0).min().unwrap();
    let x1 = pixels.iter().map(|p| p.0).max().unwrap();
    let y0 = pixels.iter().map(|p| p.1).min().unwrap();
    let y1 = pixels.iter().map(|p| p.1).max().unwrap();
    let bw = x1 - x0 + 3;
    let bh = y1 - y0 + 3;
    let mut g = vec![0u8; bw * bh];
    for &(x, y) in pixels {
        g[(y - y0 + 1) * bw + (x - x0 + 1)] = 1;
    }
    let mut changed = true;
    while changed {
        changed = false;
        for step in 0..2 {
            let mut del: Vec<usize> = Vec::new();
            for y in 1..(bh - 1) {
                for x in 1..(bw - 1) {
                    let i = y * bw + x;
                    if g[i] == 0 {
                        continue;
                    }
                    let p2 = g[i - bw];
                    let p3 = g[i - bw + 1];
                    let p4 = g[i + 1];
                    let p5 = g[i + bw + 1];
                    let p6 = g[i + bw];
                    let p7 = g[i + bw - 1];
                    let p8 = g[i - 1];
                    let p9 = g[i - bw - 1];
                    let b = p2 + p3 + p4 + p5 + p6 + p7 + p8 + p9;
                    if !(2..=6).contains(&b) {
                        continue;
                    }
                    let seq = [p2, p3, p4, p5, p6, p7, p8, p9, p2];
                    let mut a = 0u8;
                    for k in 0..8 {
                        if seq[k] == 0 && seq[k + 1] == 1 {
                            a += 1;
                        }
                    }
                    if a != 1 {
                        continue;
                    }
                    let (c1, c2) = if step == 0 {
                        (p2 * p4 * p6, p4 * p6 * p8)
                    } else {
                        (p2 * p4 * p8, p2 * p6 * p8)
                    };
                    if c1 == 0 && c2 == 0 {
                        del.push(i);
                    }
                }
            }
            if !del.is_empty() {
                changed = true;
                for i in del {
                    g[i] = 0;
                }
            }
        }
    }
    let mut out = Vec::new();
    for y in 1..(bh - 1) {
        for x in 1..(bw - 1) {
            if g[y * bw + x] == 1 {
                out.push((x - 1 + x0, y - 1 + y0));
            }
        }
    }
    out.sort_by_key(|&(x, y)| (y, x));
    out
}

/// Alive 8-neighbours of `p`, skipping diagonal shortcuts when an orthogonal common neighbour
/// is alive (removes staircase-triangle false junctions).
fn skel_neighbors(g: &[u8], w: usize, h: usize, p: (i32, i32)) -> Vec<(i32, i32)> {
    let mut out = Vec::with_capacity(4);
    let wi = w as i32;
    let hi = h as i32;
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = p.0 + dx;
            let ny = p.1 + dy;
            if nx < 0 || ny < 0 || nx >= wi || ny >= hi {
                continue;
            }
            if g[ny as usize * w + nx as usize] == 0 {
                continue;
            }
            if dx != 0 && dy != 0 {
                let o1 = g[p.1 as usize * w + nx as usize] != 0;
                let o2 = g[ny as usize * w + p.0 as usize] != 0;
                if o1 || o2 {
                    continue;
                }
            }
            out.push((nx, ny));
        }
    }
    out
}

fn trace_chains(g: &[u8], w: usize, h: usize, pixels: &[(i32, i32)]) -> Vec<Chain> {
    let deg = |p: (i32, i32)| -> usize { skel_neighbors(g, w, h, p).len() };
    let ekey = |a: (i32, i32), b: (i32, i32)| -> ((i32, i32), (i32, i32)) {
        if a <= b {
            (a, b)
        } else {
            (b, a)
        }
    };
    let mut visited: HashSet<((i32, i32), (i32, i32))> = HashSet::new();
    let mut chains: Vec<Chain> = Vec::new();
    let cap = pixels.len() + 4;

    // 1. Chains starting at endpoints (degree 1) and junctions (degree >= 3).
    for &p in pixels {
        if g[p.1 as usize * w + p.0 as usize] == 0 {
            continue;
        }
        let dp = deg(p);
        if dp != 1 && dp < 3 {
            continue;
        }
        for q in skel_neighbors(g, w, h, p) {
            if visited.contains(&ekey(p, q)) {
                continue;
            }
            visited.insert(ekey(p, q));
            let mut chain = vec![p, q];
            let mut prev = p;
            let mut cur = q;
            loop {
                if cur == p {
                    break;
                }
                if deg(cur) != 2 {
                    break;
                }
                let ns = skel_neighbors(g, w, h, cur);
                if ns.len() != 2 {
                    break;
                }
                let next = if ns[0] == prev { ns[1] } else { ns[0] };
                if visited.contains(&ekey(cur, next)) {
                    break;
                }
                visited.insert(ekey(cur, next));
                chain.push(next);
                prev = cur;
                cur = next;
                if chain.len() > cap {
                    break;
                }
            }
            chains.push(Chain { pixels: chain, closed: false });
        }
    }

    // 2. Pure cycles: pixels of degree 2 with no traced incident edge.
    for &p in pixels {
        if g[p.1 as usize * w + p.0 as usize] == 0 {
            continue;
        }
        if deg(p) != 2 {
            continue;
        }
        let mut first: Option<(i32, i32)> = None;
        for q in skel_neighbors(g, w, h, p) {
            if !visited.contains(&ekey(p, q)) {
                first = Some(q);
                break;
            }
        }
        let Some(q0) = first else { continue };
        visited.insert(ekey(p, q0));
        let mut chain = vec![p];
        let mut prev = p;
        let mut cur = q0;
        loop {
            if cur == p {
                break;
            }
            chain.push(cur);
            let ns = skel_neighbors(g, w, h, cur);
            if ns.len() != 2 {
                break;
            }
            let next = if ns[0] == prev { ns[1] } else { ns[0] };
            if visited.contains(&ekey(cur, next)) {
                break;
            }
            visited.insert(ekey(cur, next));
            prev = cur;
            cur = next;
            if chain.len() > cap {
                break;
            }
        }
        if chain.len() >= 3 {
            chains.push(Chain { pixels: chain, closed: true });
        }
    }
    chains
}

fn chain_length_px(pixels: &[(i32, i32)]) -> f64 {
    pixels
        .windows(2)
        .map(|w| ((w[1].0 - w[0].0) as f64).hypot((w[1].1 - w[0].1) as f64))
        .sum()
}

fn end_dir_away(pixels: &[(i32, i32)], side: usize, look: usize) -> (f64, f64) {
    let n = pixels.len();
    if n < 2 {
        return (0.0, 0.0);
    }
    let (end, inward) = if side == 0 {
        (pixels[0], pixels[look.min(n - 1)])
    } else {
        (pixels[n - 1], pixels[n - 1 - look.min(n - 1)])
    };
    let dx = (inward.0 - end.0) as f64;
    let dy = (inward.1 - end.1) as f64;
    let len = dx.hypot(dy);
    if len <= 1e-9 {
        (0.0, 0.0)
    } else {
        (dx / len, dy / len)
    }
}

/// Drop skeleton "bubble" artefacts: short cycles attached at a single junction (self-loop
/// chains) and duplicate short chains running between the same two junction pixels. These
/// appear when a thin stroke has a pinhole (e.g. a bright speckle); without this step the
/// two sides of the hole can be traced as two overlapping strokes.
fn drop_bubble_chains(g: &[u8], w: usize, h: usize, chains: Vec<Chain>) -> Vec<Chain> {
    const BUBBLE_PX: f64 = 14.0;
    let deg = |p: (i32, i32)| -> usize { skel_neighbors(g, w, h, p).len() };
    let mut drop: Vec<bool> = vec![false; chains.len()];
    // 1. Self-loops: both endpoints at the same junction pixel.
    for (i, ch) in chains.iter().enumerate() {
        if ch.closed || ch.pixels.len() < 2 {
            continue;
        }
        let a = ch.pixels[0];
        let b = *ch.pixels.last().unwrap();
        if a == b && deg(a) >= 3 && chain_length_px(&ch.pixels) < BUBBLE_PX {
            drop[i] = true;
        }
    }
    // 2. Parallel chains between the same pair of junction pixels: keep the shortest.
    let mut by_pair: BTreeMap<((i32, i32), (i32, i32)), Vec<usize>> = BTreeMap::new();
    for (i, ch) in chains.iter().enumerate() {
        if drop[i] || ch.closed || ch.pixels.len() < 2 {
            continue;
        }
        let a = ch.pixels[0];
        let b = *ch.pixels.last().unwrap();
        if deg(a) >= 3 && deg(b) >= 3 {
            let key = if a <= b { (a, b) } else { (b, a) };
            by_pair.entry(key).or_default().push(i);
        }
    }
    for idxs in by_pair.values() {
        if idxs.len() < 2 {
            continue;
        }
        let mut best = idxs[0];
        let mut best_len = chain_length_px(&chains[best].pixels);
        for &i in &idxs[1..] {
            let l = chain_length_px(&chains[i].pixels);
            if l < best_len {
                best_len = l;
                best = i;
            }
        }
        if best_len < BUBBLE_PX {
            for &i in idxs {
                if i != best {
                    drop[i] = true;
                }
            }
        }
    }
    chains
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !drop[*i])
        .map(|(_, c)| c)
        .collect()
}

/// Merge pairs of chains that meet at a junction (skeleton degree >= 3) and continue in
/// nearly opposite directions (within 25° of straight). Returns the remaining chains.
fn merge_collinear_chains(g: &[u8], w: usize, h: usize, chains: Vec<Chain>) -> Vec<Chain> {
    let mut pool: Vec<Option<Chain>> = chains.into_iter().map(Some).collect();
    loop {
        let mut at_node: BTreeMap<(i32, i32), Vec<(usize, usize)>> = BTreeMap::new();
        for (ci, slot) in pool.iter().enumerate() {
            let Some(ch) = slot else { continue };
            if ch.closed || ch.pixels.len() < 2 {
                continue;
            }
            for side in [0usize, 1usize] {
                let p = if side == 0 { ch.pixels[0] } else { *ch.pixels.last().unwrap() };
                if skel_neighbors(g, w, h, p).len() >= 3 {
                    at_node.entry(p).or_default().push((ci, side));
                }
            }
        }
        let mut merge: Option<((usize, usize), (usize, usize))> = None;
        for ends in at_node.values() {
            let mut best: Option<(f64, (usize, usize), (usize, usize))> = None;
            for i in 0..ends.len() {
                for j in (i + 1)..ends.len() {
                    let (ca, sa) = ends[i];
                    let (cb, sb) = ends[j];
                    if ca == cb {
                        continue;
                    }
                    let da = end_dir_away(&pool[ca].as_ref().unwrap().pixels, sa, DIR_LOOK_PX);
                    let db = end_dir_away(&pool[cb].as_ref().unwrap().pixels, sb, DIR_LOOK_PX);
                    let dot = da.0 * db.0 + da.1 * db.1;
                    if dot < -MERGE_COS && best.map_or(true, |b| dot < b.0) {
                        best = Some((dot, (ca, sa), (cb, sb)));
                    }
                }
            }
            if let Some((_, a, b)) = best {
                merge = Some((a, b));
                break;
            }
        }
        let Some(((ca, sa), (cb, sb))) = merge else { break };
        let a = pool[ca].take().unwrap();
        let b = pool[cb].take().unwrap();
        let mut pa = a.pixels;
        if sa == 0 {
            pa.reverse(); // A now ends at the junction
        }
        let mut pb = b.pixels;
        if sb == 1 {
            pb.reverse(); // B now starts at the junction
        }
        if !pb.is_empty() {
            pa.extend_from_slice(&pb[1..]);
        }
        pool.push(Some(Chain { pixels: pa, closed: false }));
    }
    pool.into_iter().flatten().collect()
}

fn chain_key(pixels: &[(i32, i32)]) -> (i32, i32) {
    pixels.iter().copied().min_by_key(|&(x, y)| (y, x)).unwrap_or((0, 0))
}

#[derive(Clone, Debug)]
struct FitShape {
    points: Vec<Pt>,
    closed: bool,
}

impl FitShape {
    fn distance(&self, p: Pt) -> f64 {
        let mut best = f64::INFINITY;
        for w in self.points.windows(2) {
            best = best.min(point_segment_distance(p, w[0], w[1]));
        }
        if self.closed && self.points.len() >= 2 {
            best = best.min(point_segment_distance(p, self.points[self.points.len() - 1], self.points[0]));
        }
        best
    }
}

fn dedup_close(points: Vec<Pt>, min_dist: f64) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().map_or(true, |q| dist(*q, p) >= min_dist) {
            out.push(p);
        }
    }
    out
}

fn pt_um(p: Pt) -> [i64; 2] {
    [(p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64]
}

/// Convert a traced pixel chain to a simplified line/polyline in paper millimetres.
fn simplify_chain(
    pixels: &[(i32, i32)],
    closed: bool,
    px_w: f64,
    px_h: f64,
    paper_h_mm: f64,
) -> Option<(Entity, FitShape)> {
    if pixels.len() < 2 {
        return None;
    }
    let to_mm = |p: (i32, i32)| {
        Pt::new((p.0 as f64 + 0.5) / px_w, paper_h_mm - (p.1 as f64 + 0.5) / px_h)
    };
    let mut pts: Vec<Pt> = pixels.iter().map(|&p| to_mm(p)).collect();
    let mut is_closed = closed;
    if !is_closed && pts.len() >= 4 && pixels.first() == pixels.last() {
        pts.pop();
        is_closed = true;
    }
    if is_closed {
        if pts.len() < 3 {
            return None;
        }
        let len = polyline_length(&pts) + dist(pts[pts.len() - 1], pts[0]);
        if len < MIN_ENTITY_LEN_MM {
            return None;
        }
        // Split the loop at the point farthest from the start, simplify both halves, join.
        let mut k = 1usize;
        let mut best = -1.0f64;
        for (i, p) in pts.iter().enumerate().skip(1) {
            let d = dist(pts[0], *p);
            if d > best {
                best = d;
                k = i;
            }
        }
        let first = rdp(&pts[..=k], RDP_EPS_MM);
        let mut tail: Vec<Pt> = pts[k..].to_vec();
        tail.push(pts[0]);
        let second = rdp(&tail, RDP_EPS_MM);
        let mut simp = first;
        if second.len() > 2 {
            simp.extend_from_slice(&second[1..second.len() - 1]);
        }
        let simp = dedup_close(simp, 0.2);
        if simp.len() < 3 {
            return None;
        }
        let um_pts: Vec<[i64; 2]> = simp.iter().map(|p| pt_um(*p)).collect();
        if um_pts.windows(2).any(|w| w[0] == w[1]) {
            return None;
        }
        Some((Entity::polyline("0", um_pts, true), FitShape { points: simp, closed: true }))
    } else {
        let len = polyline_length(&pts);
        if len < MIN_ENTITY_LEN_MM {
            return None;
        }
        let simp = dedup_close(rdp(&pts, RDP_EPS_MM), 0.2);
        if simp.len() < 2 {
            return None;
        }
        if simp.len() == 2 {
            let e = Entity::line("0", pt_um(simp[0]), pt_um(simp[1]));
            Some((e, FitShape { points: simp, closed: false }))
        } else {
            let um_pts: Vec<[i64; 2]> = simp.iter().map(|p| pt_um(*p)).collect();
            Some((Entity::polyline("0", um_pts, false), FitShape { points: simp, closed: false }))
        }
    }
}

fn round_to(x: f64, decimals: u32) -> f64 {
    let m = 10f64.powi(decimals as i32);
    (x * m).round() / m
}

fn process_component(
    comp: &[(usize, usize)],
    rect_w: usize,
    rect_h: usize,
    px_w: f64,
    px_h: f64,
    px_per_mm: f64,
    paper_h_mm: f64,
) -> Vec<((i32, i32), Entity)> {
    let skel = zhang_suen(comp);
    if skel.len() < 2 {
        return Vec::new();
    }
    let mut grid = vec![0u8; rect_w * rect_h];
    for &(x, y) in &skel {
        grid[y * rect_w + x] = 1;
    }
    let mut skel_pixels: Vec<(i32, i32)> = skel.iter().map(|&(x, y)| (x as i32, y as i32)).collect();
    skel_pixels.sort_by_key(|&(x, y)| (y, x));

    // Prune short spurs at junctions, re-tracing after each round. A short terminal branch
    // is kept when it continues a long branch at the same junction nearly straight (e.g. the
    // last few millimetres of a stroke that has a noise notch just before its tip); sideways
    // noise spurs are removed.
    let spur_px = SPUR_MM * px_per_mm;
    let mut chains: Vec<Chain> = Vec::new();
    for _round in 0..50 {
        let cs = trace_chains(&grid, rect_w, rect_h, &skel_pixels);
        let deg = |p: (i32, i32)| -> usize { skel_neighbors(&grid, rect_w, rect_h, p).len() };
        struct ShortEnd {
            ci: usize,
            /// Chain side at the junction: 0 = first pixel, 1 = last pixel.
            side: usize,
            len: f64,
            junction: (i32, i32),
        }
        let is_short_terminal = |ch: &Chain| -> bool {
            if ch.closed || ch.pixels.len() < 2 {
                return false;
            }
            let a = ch.pixels[0];
            let b = *ch.pixels.last().unwrap();
            if a == b {
                return false;
            }
            let da = deg(a);
            let db = deg(b);
            chain_length_px(&ch.pixels) < spur_px
                && ((da == 1 && db >= 3) || (db == 1 && da >= 3))
        };
        let mut cands: Vec<ShortEnd> = Vec::new();
        for (ci, ch) in cs.iter().enumerate() {
            if !is_short_terminal(ch) {
                continue;
            }
            let a = ch.pixels[0];
            let b = *ch.pixels.last().unwrap();
            let (side, junction) = if deg(b) >= 3 { (1, b) } else { (0, a) };
            cands.push(ShortEnd { ci, side, len: chain_length_px(&ch.pixels), junction });
        }
        let mut supported = vec![false; cands.len()];
        for (i, c) in cands.iter().enumerate() {
            let dc = end_dir_away(&cs[c.ci].pixels, c.side, DIR_LOOK_PX);
            for (di, d) in cs.iter().enumerate() {
                if di == c.ci || is_short_terminal(d) || d.closed || d.pixels.len() < 2 {
                    continue;
                }
                let a = d.pixels[0];
                let b = *d.pixels.last().unwrap();
                let sd = if a == c.junction {
                    0
                } else if b == c.junction {
                    1
                } else {
                    continue;
                };
                let dd = end_dir_away(&d.pixels, sd, DIR_LOOK_PX);
                if dc.0 * dd.0 + dc.1 * dd.1 < -MERGE_COS {
                    supported[i] = true;
                    break;
                }
            }
        }
        // At most one supported short terminal branch survives per junction: the longest.
        let mut by_junction: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
        for (i, c) in cands.iter().enumerate() {
            if supported[i] {
                by_junction.entry(c.junction).or_default().push(i);
            }
        }
        let mut drop_cand = vec![false; cands.len()];
        for i in 0..cands.len() {
            if !supported[i] {
                drop_cand[i] = true;
            }
        }
        for idxs in by_junction.values() {
            let mut keep_i = idxs[0];
            for &i in &idxs[1..] {
                if cands[i].len > cands[keep_i].len {
                    keep_i = i;
                }
            }
            for &i in idxs {
                if i != keep_i {
                    drop_cand[i] = true;
                }
            }
        }
        let mut remove: HashSet<(i32, i32)> = HashSet::new();
        for (i, c) in cands.iter().enumerate() {
            if !drop_cand[i] {
                continue;
            }
            let px = &cs[c.ci].pixels;
            if c.side == 1 {
                for &p in &px[..px.len() - 1] {
                    remove.insert(p);
                }
            } else {
                for &p in &px[1..] {
                    remove.insert(p);
                }
            }
        }
        if remove.is_empty() {
            chains = cs;
            break;
        }
        for p in &remove {
            grid[p.1 as usize * rect_w + p.0 as usize] = 0;
        }
        skel_pixels.retain(|p| !remove.contains(p));
        chains = cs;
    }
    if chains.is_empty() {
        return Vec::new();
    }

    let chains = drop_bubble_chains(&grid, rect_w, rect_h, chains);
    let mut chains = merge_collinear_chains(&grid, rect_w, rect_h, chains);
    chains.sort_by_key(|c| chain_key(&c.pixels));

    let mut built: Vec<((i32, i32), Entity, FitShape)> = Vec::new();
    for ch in &chains {
        if let Some((mut entity, shape)) =
            simplify_chain(&ch.pixels, ch.closed, px_w, px_h, paper_h_mm)
        {
            entity.residual_um = 0.0;
            entity.confidence = 0.0;
            built.push((chain_key(&ch.pixels), entity, shape));
        }
    }
    if built.is_empty() {
        return Vec::new();
    }

    // Residual: RMS distance (µm) of the component's original ink pixels to the nearest
    // fitted entity of the component.
    let mut sums = vec![(0.0f64, 0usize); built.len()];
    for &(ix, iy) in comp {
        let p = Pt::new((ix as f64 + 0.5) / px_w, paper_h_mm - (iy as f64 + 0.5) / px_h);
        let mut best = f64::INFINITY;
        let mut bi = 0usize;
        for (i, (_, _, shape)) in built.iter().enumerate() {
            let d = shape.distance(p);
            if d < best {
                best = d;
                bi = i;
            }
        }
        sums[bi].0 += best * best;
        sums[bi].1 += 1;
    }
    built
        .into_iter()
        .enumerate()
        .map(|(i, (key, mut entity, _))| {
            let (sq, n) = sums[i];
            let raw_um = if n > 0 { (sq / n as f64).sqrt() * 1000.0 } else { 0.0 };
            let residual_um = round_to(raw_um, 1);
            let confidence = round_to((1.0 - residual_um / NOMINAL_RESIDUAL_UM).clamp(0.0, 1.0), 4);
            entity.residual_um = residual_um;
            entity.confidence = confidence;
            (key, entity)
        })
        .collect()
}

fn sense_ink(
    rect: &Rectified,
    paper_w_mm: f64,
    paper_h_mm: f64,
) -> Result<Vec<((i32, i32), Entity)>, SenseError> {
    let (w, h) = (rect.w, rect.h);
    let mx = (BORDER_IGNORE_MM / paper_w_mm * w as f64).round() as usize;
    let my = (BORDER_IGNORE_MM / paper_h_mm * h as f64).round() as usize;
    if mx * 2 + 8 >= w || my * 2 + 8 >= h {
        return Ok(Vec::new());
    }
    // Paper white level: 85th percentile of luma inside the usable area.
    let mut hist = [0u64; 256];
    let mut total = 0u64;
    for y in my..(h - my) {
        for x in mx..(w - mx) {
            hist[rect.px[y * w + x] as usize] += 1;
            total += 1;
        }
    }
    let target = (total as f64 * 0.85).ceil() as u64;
    let mut cum = 0u64;
    let mut paper_level = 0usize;
    for (v, &c) in hist.iter().enumerate() {
        cum += c;
        if cum >= target {
            paper_level = v;
            break;
        }
    }
    if paper_level < 80 {
        return Err(image_err(format!(
            "rectified paper is too dark to separate ink (luma p85 = {paper_level}); no bright paper found"
        )));
    }
    let thr = (((paper_level as f64) * 0.5).round() as u8).max(1);

    let mut ink = vec![false; w * h];
    for y in my..(h - my) {
        for x in mx..(w - mx) {
            if rect.px[y * w + x] < thr {
                ink[y * w + x] = true;
            }
        }
    }
    // Morphological closing with a 3×3 square: fills pinholes and 1–2 px notches in strokes
    // (e.g. from speckle) before thinning, without thickening the stroke itself.
    let (safe_x0, safe_y0, safe_x1, safe_y1) = (mx as i32, my as i32, (w - mx) as i32, (h - my) as i32);
    let mut dil = vec![false; w * h];
    for y in my..(h - my) {
        for x in mx..(w - mx) {
            if !ink[y * w + x] {
                continue;
            }
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < safe_x0 || ny < safe_y0 || nx >= safe_x1 || ny >= safe_y1 {
                        continue;
                    }
                    dil[ny as usize * w + nx as usize] = true;
                }
            }
        }
    }
    let mut ink_closed = vec![false; w * h];
    for y in my..(h - my) {
        for x in mx..(w - mx) {
            let mut all = true;
            'nb: for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < safe_x0 || ny < safe_y0 || nx >= safe_x1 || ny >= safe_y1 {
                        continue;
                    }
                    if !dil[ny as usize * w + nx as usize] {
                        all = false;
                        break 'nb;
                    }
                }
            }
            ink_closed[y * w + x] = all;
        }
    }
    let ink = ink_closed;
    let mut visited = vec![false; w * h];
    let mut comps: Vec<Vec<(usize, usize)>> = Vec::new();
    for y in my..(h - my) {
        for x in mx..(w - mx) {
            let idx = y * w + x;
            if !ink[idx] || visited[idx] {
                continue;
            }
            visited[idx] = true;
            let mut stack: Vec<(usize, usize)> = vec![(x, y)];
            let mut pixels: Vec<(usize, usize)> = Vec::new();
            while let Some((cx, cy)) = stack.pop() {
                pixels.push((cx, cy));
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = cx as i32 + dx;
                        let ny = cy as i32 + dy;
                        if nx < mx as i32
                            || ny < my as i32
                            || nx >= (w - mx) as i32
                            || ny >= (h - my) as i32
                        {
                            continue;
                        }
                        let nidx = ny as usize * w + nx as usize;
                        if ink[nidx] && !visited[nidx] {
                            visited[nidx] = true;
                            stack.push((nx as usize, ny as usize));
                        }
                    }
                }
            }
            pixels.sort_by_key(|&(x, y)| (y, x));
            comps.push(pixels);
        }
    }
    let min_area =
        ((MIN_COMPONENT_AREA_AT_1200 * (w as f64 / 1200.0).powi(2)).round() as usize).max(12);
    let px_w = w as f64 / paper_w_mm;
    let px_h = h as f64 / paper_h_mm;
    let px_per_mm = 0.5 * (px_w + px_h);

    let mut out: Vec<((i32, i32), Entity)> = Vec::new();
    for comp in comps.iter().filter(|c| c.len() >= min_area) {
        out.extend(process_component(comp, w, h, px_w, px_h, px_per_mm, paper_h_mm));
    }
    out.sort_by_key(|(key, _)| (key.1, key.0));
    Ok(out)
}

/// Sense a PNG sheet into a `scarpa.sensed/1` drawing. `source_name` is recorded in
/// `source.name`; `source.sha256` is the SHA-256 of the PNG bytes.
pub fn sense_png(bytes: &[u8], source_name: &str, opts: &ImageOptions) -> Result<SensedDrawing, SenseError> {
    let paper_declared = opts.paper_um.is_some();
    let (paper_w_um, paper_h_um) = match opts.paper_um {
        Some((w, h)) => {
            if w <= 0 || h <= 0 || w > 100_000_000 || h > 100_000_000 {
                return Err(image_err(format!(
                    "paper size must be positive and at most 100000 mm per side, got {w}x{h} um"
                )));
            }
            (w, h)
        }
        None => DEFAULT_ASSUMED_PAPER_UM,
    };
    let paper_w_mm = paper_w_um as f64 / 1000.0;
    let paper_h_mm = paper_h_um as f64 / 1000.0;
    let rect_w_u32 = opts.max_res.unwrap_or(DEFAULT_MAX_RES);
    if !(MIN_MAX_RES..=MAX_MAX_RES).contains(&rect_w_u32) {
        return Err(SenseError::Usage(format!(
            "--max-res must be within {MIN_MAX_RES}..={MAX_MAX_RES} px, got {rect_w_u32}"
        )));
    }
    let rect_w = rect_w_u32 as usize;

    let gray = decode_gray(bytes)?;
    let rect = rectify(&gray, paper_w_mm, paper_h_mm, rect_w)?;

    let (calibration, note) = if rect.quad_found && paper_declared {
        (
            Calibration::Known,
            format!(
                "paper {}x{} mm declared by caller; paper quad detected and rectified to {}x{} px",
                fmt_um_as_mm(paper_w_um),
                fmt_um_as_mm(paper_h_um),
                rect.w,
                rect.h
            ),
        )
    } else if rect.quad_found {
        (
            Calibration::Unclaimed,
            format!(
                "no paper size declared; assumed {}x{} mm A3 frame; paper quad detected and rectified to {}x{} px but scale is unclaimed",
                fmt_um_as_mm(paper_w_um),
                fmt_um_as_mm(paper_h_um),
                rect.w,
                rect.h
            ),
        )
    } else if paper_declared {
        (
            Calibration::Unclaimed,
            format!(
                "paper {}x{} mm declared by caller but paper quad not detected ({}); full image frame used; calibration unclaimed",
                fmt_um_as_mm(paper_w_um),
                fmt_um_as_mm(paper_h_um),
                rect.not_found_reason.as_deref().unwrap_or("unknown reason")
            ),
        )
    } else {
        (
            Calibration::Unclaimed,
            format!(
                "no paper size declared (assumed {}x{} mm A3 frame); paper quad not detected ({}); full image frame used",
                fmt_um_as_mm(paper_w_um),
                fmt_um_as_mm(paper_h_um),
                rect.not_found_reason.as_deref().unwrap_or("unknown reason")
            ),
        )
    };

    let sensed = sense_ink(&rect, paper_w_mm, paper_h_mm)?;
    let entities: Vec<Entity> = sensed.into_iter().map(|(_, e)| e).collect();
    let paper = Paper::new(paper_w_um, paper_h_um, calibration, note);
    let source = Source {
        kind: SourceKind::Image,
        name: source_name.to_string(),
        sha256: sha256_hex(bytes),
    };
    Ok(SensedDrawing::new(source, paper, entities))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray_from(w: usize, h: usize, f: impl Fn(usize, usize) -> u8) -> Gray {
        let mut px = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                px[y * w + x] = f(x, y);
            }
        }
        Gray { w, h, px }
    }

    #[test]
    fn luma_and_alpha_compositing() {
        assert_eq!(luma(255, 255, 255), 255);
        assert_eq!(luma(0, 0, 0), 0);
        assert_eq!(over_white(0, 255), 0);
        assert_eq!(over_white(0, 0), 255);
    }

    #[test]
    fn otsu_splits_dark_and_bright() {
        let g = gray_from(40, 40, |x, _| if x >= 20 { 240 } else { 30 });
        let (t, gap) = otsu(&g);
        assert!(t >= 30 && t < 240, "threshold {t}");
        assert!(gap > 150.0);
    }

    #[test]
    fn detects_axis_aligned_quad() {
        // 200x150 dark canvas with a bright 120x80 rectangle at (40,30).
        let g = gray_from(200, 150, |x, y| {
            if (40..160).contains(&x) && (30..110).contains(&y) { 245 } else { 25 }
        });
        match detect_paper_quad(&g) {
            QuadOutcome::Found(q) => {
                let expected = [
                    Pt::new(40.5, 30.5),
                    Pt::new(159.5, 30.5),
                    Pt::new(159.5, 109.5),
                    Pt::new(40.5, 109.5),
                ];
                for i in 0..4 {
                    assert!(dist(q[i], expected[i]) < 1.0, "corner {i}: {:?}", q[i]);
                }
            }
            QuadOutcome::NotFound(r) => panic!("quad not found: {r}"),
        }
    }

    #[test]
    fn detects_rotated_quad_and_rejects_blank_images() {
        // Rotated bright square on dark background.
        let g = gray_from(240, 240, |x, y| {
            let dx = x as f64 - 120.0;
            let dy = y as f64 - 120.0;
            let c = std::f64::consts::FRAC_1_SQRT_2;
            let u = dx * c + dy * c;
            let v = -dx * c + dy * c;
            if u.abs() < 60.0 && v.abs() < 45.0 { 240 } else { 20 }
        });
        match detect_paper_quad(&g) {
            QuadOutcome::Found(q) => {
                assert!(polygon_area(&q) > 0.85 * 4.0 * 60.0 * 45.0);
            }
            QuadOutcome::NotFound(r) => panic!("quad not found: {r}"),
        }
        let white = gray_from(64, 64, |_, _| 255);
        assert!(matches!(detect_paper_quad(&white), QuadOutcome::NotFound(_)));
        let black = gray_from(64, 64, |_, _| 0);
        assert!(matches!(detect_paper_quad(&black), QuadOutcome::NotFound(_)));
    }

    #[test]
    fn zhang_suen_thins_a_rectangle_to_a_cycle() {
        // Solid 30x10 bar with a 2 px pad in the middle of a 60x60 canvas.
        let mut pixels = Vec::new();
        for y in 20..30 {
            for x in 10..40 {
                pixels.push((x, y));
            }
        }
        let skel = zhang_suen(&pixels);
        assert!(skel.len() >= 20 && skel.len() <= 80, "skeleton len {}", skel.len());
        // every skeleton pixel must be in the original bar
        for &(x, y) in &skel {
            assert!((10..40).contains(&x) && (20..30).contains(&y));
        }
    }

    #[test]
    fn skel_neighbors_skip_staircase_triangle() {
        // Pixels (1,1), (2,1), (2,2): the diagonal (1,1)-(2,2) is a shortcut.
        let w = 4;
        let h = 4;
        let mut g = vec![0u8; w * h];
        for &(x, y) in &[(1usize, 1usize), (2, 1), (2, 2)] {
            g[y * w + x] = 1;
        }
        let n = skel_neighbors(&g, w, h, (2, 1));
        assert_eq!(n.len(), 2);
        let n2 = skel_neighbors(&g, w, h, (1, 1));
        assert_eq!(n2, vec![(2, 1)]);
    }

    #[test]
    fn simplify_straight_chain_is_a_line() {
        let pixels: Vec<(i32, i32)> = (0..40).map(|x| (x, 10)).collect();
        let (e, shape) = simplify_chain(&pixels, false, 4.0, 4.0, 210.0).unwrap();
        assert_eq!(e.kind, crate::schema::EntityKind::Line);
        assert!(shape.points.len() == 2);
    }

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    fn mini_png_16x16() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, 16, 16);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let data = vec![200u8; 16 * 16 * 3];
            writer.write_image_data(&data).unwrap();
            writer.finish().unwrap();
        }
        out
    }

    fn decode_err(png: &[u8]) -> SenseError {
        match decode_gray(png) {
            Ok(_) => panic!("expected decode_gray to fail"),
            Err(e) => e,
        }
    }

    fn patch_png_ihdr_size(png: &mut [u8], w: u32, h: u32) {
        // Signature (8) + length (4) + "IHDR" (4) => IHDR data starts at 16; CRC at 29.
        assert_eq!(&png[12..16], b"IHDR");
        png[16..20].copy_from_slice(&w.to_be_bytes());
        png[20..24].copy_from_slice(&h.to_be_bytes());
        let crc = crc32(&png[12..29]);
        png[29..33].copy_from_slice(&crc.to_be_bytes());
    }

    #[test]
    fn rejects_oversized_png_header_before_frame_allocation() {
        let mut png = mini_png_16x16();
        patch_png_ihdr_size(&mut png, 30_000, 30_000);
        let started = std::time::Instant::now();
        let err = decode_err(&png);
        assert!(err.to_string().contains("exceed limits"), "{err}");
        assert!(started.elapsed().as_secs() < 2, "must reject before allocating the frame");

        let mut png2 = mini_png_16x16();
        patch_png_ihdr_size(&mut png2, 20_001, 16);
        let err2 = decode_err(&png2);
        assert!(err2.to_string().contains("exceed limits"), "{err2}");

        // 10001 x 10001 is under the per-side cap but over the 100 MP cap.
        let mut png3 = mini_png_16x16();
        patch_png_ihdr_size(&mut png3, 10_001, 10_001);
        let err3 = decode_err(&png3);
        assert!(err3.to_string().contains("exceed limits"), "{err3}");

        // Sanity: an unpatched 16x16 decodes.
        let g = decode_gray(&mini_png_16x16()).unwrap();
        assert_eq!((g.w, g.h), (16, 16));
    }

    #[test]
    fn simplify_closed_loop_is_a_closed_polyline() {
        // 20x20 px square loop.
        let mut pixels = Vec::new();
        for x in 10..30 {
            pixels.push((x, 10));
        }
        for y in 11..30 {
            pixels.push((29, y));
        }
        for x in (10..29).rev() {
            pixels.push((x, 29));
        }
        for y in (11..29).rev() {
            pixels.push((10, y));
        }
        let (e, _) = simplify_chain(&pixels, true, 4.0, 4.0, 210.0).unwrap();
        assert_eq!(e.closed, Some(true));
        assert_eq!(e.points_um.as_ref().unwrap().len(), 4);
    }
}
