//! Deterministic overlay PNG: the reference ROI crop in grayscale with the fitted or
//! checked curve (green when within tolerance, red when not), residual whiskers from
//! curve samples to the nearest ink pixel, the ROI frame, the seed curve (dashed orange,
//! fit failures only) and a small bitmap-font legend.

use crate::geom::{dist, Pt, Sampled};
use crate::image::{GrayImage, Roi};

const GREEN: [u8; 3] = [34, 197, 94];
const RED: [u8; 3] = [239, 68, 68];
const ORANGE: [u8; 3] = [249, 115, 22];
const MAGENTA: [u8; 3] = [217, 70, 239];
const BLUE: [u8; 3] = [59, 130, 246];
const LEGEND_BG: [u8; 3] = [17, 24, 39];
const LEGEND_BORDER: [u8; 3] = [100, 116, 139];
const TEXT_MAIN: [u8; 3] = [248, 250, 252];
const TEXT_DIM: [u8; 3] = [148, 163, 184];

pub struct OverlayInput<'a> {
    pub img: &'a GrayImage,
    pub roi: Roi,
    /// Curve to draw (pixel-space flattening). `None` when no curve could be formed.
    pub curve_px: Option<&'a Sampled>,
    /// Seed curve (pixel space), drawn dashed orange when present.
    pub seed_px: Option<&'a Sampled>,
    /// Residual whiskers `(curve sample px, ink px)` in absolute pixel coordinates.
    pub whiskers: &'a [(Pt, Pt)],
    pub curve_good: bool,
    pub legend: &'a [String],
}

/// Render the overlay and encode it as an 8-bit RGB PNG. Deterministic. Returns a typed
/// error if PNG encoding fails (never panics on encoder errors).
pub fn render_png(input: &OverlayInput) -> Result<Vec<u8>, crate::TraceError> {
    let w = input.roi.width();
    let h = input.roi.height();
    let mut rgb = vec![0u8; w * h * 3];
    for row in 0..h {
        let src_base = (input.roi.y0 + row) * input.img.width + input.roi.x0;
        for col in 0..w {
            let y = input.img.luma[src_base + col];
            let o = (row * w + col) * 3;
            rgb[o] = y;
            rgb[o + 1] = y;
            rgb[o + 2] = y;
        }
    }
    let origin = Pt::new(input.roi.x0 as f64, input.roi.y0 as f64);

    // Seed curve first (dashed orange), so the fitted/checked curve stays on top.
    if let Some(seed) = input.seed_px {
        draw_sampled(&mut rgb, w, h, seed, origin, ORANGE, false, true);
    }
    // Residual whiskers.
    for (a, b) in input.whiskers {
        draw_segment(&mut rgb, w, h, a.sub(origin), b.sub(origin), MAGENTA, false);
    }
    // Curve.
    if let Some(curve) = input.curve_px {
        let color = if input.curve_good { GREEN } else { RED };
        draw_sampled(&mut rgb, w, h, curve, origin, color, true, false);
    }
    // ROI frame.
    draw_rect_frame(&mut rgb, w, h, BLUE);
    // Legend: a text box when the crop can accommodate it, otherwise a compact verdict
    // swatch (the verdict colour) so a small crop is not hidden by the legend.
    let accent = if input.curve_good { GREEN } else { RED };
    if w >= 110 && h >= 40 {
        draw_legend(&mut rgb, w, h, input.legend, accent);
    } else {
        fill_rect(&mut rgb, w, h, 2, 2, 8, 8, LEGEND_BG);
        fill_rect(&mut rgb, w, h, 3, 3, 6, 6, accent);
    }
    encode_png(&rgb, w, h)
}

fn put(rgb: &mut [u8], w: usize, h: usize, col: i64, row: i64, c: [u8; 3]) {
    if col < 0 || row < 0 || col >= w as i64 || row >= h as i64 {
        return;
    }
    let o = (row as usize * w + col as usize) * 3;
    rgb[o] = c[0];
    rgb[o + 1] = c[1];
    rgb[o + 2] = c[2];
}

fn draw_rect_frame(rgb: &mut [u8], w: usize, h: usize, c: [u8; 3]) {
    if w == 0 || h == 0 {
        return;
    }
    for col in 0..w {
        put(rgb, w, h, col as i64, 0, c);
        put(rgb, w, h, col as i64, h as i64 - 1, c);
    }
    for row in 0..h {
        put(rgb, w, h, 0, row as i64, c);
        put(rgb, w, h, w as i64 - 1, row as i64, c);
    }
}

/// Liang–Barsky clip of segment `a–b` to the rectangle `[0, w] × [0, h]`.
fn clip_segment(a: Pt, b: Pt, w: f64, h: f64) -> Option<(Pt, Pt)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    let p = [-dx, dx, -dy, dy];
    let q = [a.x, w - a.x, a.y, h - a.y];
    for i in 0..4 {
        if p[i] == 0.0 {
            if q[i] < 0.0 {
                return None;
            }
        } else {
            let r = q[i] / p[i];
            if p[i] < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some((
        Pt::new(a.x + t0 * dx, a.y + t0 * dy),
        Pt::new(a.x + t1 * dx, a.y + t1 * dy),
    ))
}

#[allow(clippy::too_many_arguments)]
fn draw_segment(rgb: &mut [u8], w: usize, h: usize, a: Pt, b: Pt, color: [u8; 3], thick: bool) {
    if w == 0 || h == 0 {
        return;
    }
    let Some((p0, p1)) = clip_segment(a, b, w as f64, h as f64) else {
        return;
    };
    // Continuous pixel coordinates → integer pixel indices (pixel centre at col + 0.5).
    let mut x0 = p0.x.floor() as i64;
    let mut y0 = p0.y.floor() as i64;
    let x1 = p1.x.floor() as i64;
    let y1 = p1.y.floor() as i64;
    x0 = x0.clamp(0, w as i64 - 1);
    y0 = y0.clamp(0, h as i64 - 1);
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let mut x = x0;
    let mut y = y0;
    let mut guard = 0;
    loop {
        put(rgb, w, h, x, y, color);
        if thick {
            put(rgb, w, h, x + 1, y, color);
        }
        if (x == x1 && y == y1) || guard > (w + h) as i64 * 4 {
            break;
        }
        guard += 1;
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Draw a flattened curve (dashed optional) clipped to the overlay.
fn draw_sampled(
    rgb: &mut [u8],
    w: usize,
    h: usize,
    s: &Sampled,
    origin: Pt,
    color: [u8; 3],
    thick: bool,
    dashed: bool,
) {
    let n = s.pts.len();
    if n == 0 {
        return;
    }
    let segs = s.segment_count();
    let mut dash_on = true;
    let mut dash_left = 5.0f64;
    for i in 0..segs {
        let (a, b) = s.segment(i);
        let a = a.sub(origin);
        let b = b.sub(origin);
        if !dashed {
            draw_segment(rgb, w, h, a, b, color, thick);
            continue;
        }
        // Dash along the segment in overlay pixels.
        let len = dist(a, b);
        if len <= 0.0 {
            continue;
        }
        let mut pos = 0.0;
        while pos < len {
            let step = dash_left.min(len - pos);
            let u0 = pos / len;
            let u1 = (pos + step) / len;
            if dash_on {
                let p0 = Pt::new(a.x + u0 * (b.x - a.x), a.y + u0 * (b.y - a.y));
                let p1 = Pt::new(a.x + u1 * (b.x - a.x), a.y + u1 * (b.y - a.y));
                draw_segment(rgb, w, h, p0, p1, color, thick);
            }
            pos += step;
            dash_left -= step;
            if dash_left <= 1e-9 {
                dash_on = !dash_on;
                dash_left = if dash_on { 5.0 } else { 4.0 };
            }
        }
    }
}

fn glyph(ch: char) -> [u8; 7] {
    let c = ch.to_ascii_uppercase();
    match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '_' => [0, 0, 0, 0, 0, 0, 0x1F],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        ':' => [0, 0x0C, 0x0C, 0, 0x0C, 0x0C, 0],
        '=' => [0, 0, 0x1F, 0, 0x1F, 0, 0],
        '%' => [0x19, 0x1A, 0x02, 0x04, 0x08, 0x0B, 0x13],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '+' => [0, 0x04, 0x04, 0x1F, 0x04, 0x04, 0],
        ',' => [0, 0, 0, 0, 0x0C, 0x04, 0x08],
        _ => [0; 7],
    }
}

fn draw_text(rgb: &mut [u8], w: usize, h: usize, x0: i64, y0: i64, text: &str, color: [u8; 3]) {
    let mut cx = x0;
    for ch in text.chars() {
        let g = glyph(ch);
        for (r, bits) in g.iter().enumerate() {
            for c in 0..5 {
                if bits & (1 << (4 - c)) != 0 {
                    put(rgb, w, h, cx + c, y0 + r as i64, color);
                }
            }
        }
        cx += 6;
    }
}

fn fill_rect(rgb: &mut [u8], w: usize, h: usize, x0: i64, y0: i64, rw: i64, rh: i64, c: [u8; 3]) {
    for row in y0..y0 + rh {
        for col in x0..x0 + rw {
            put(rgb, w, h, col, row, c);
        }
    }
}

fn draw_legend(rgb: &mut [u8], w: usize, h: usize, lines: &[String], accent: [u8; 3]) {
    if lines.is_empty() {
        return;
    }
    let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as i64;
    let box_w = max_chars * 6 + 7;
    let box_h = lines.len() as i64 * 9 + 7;
    let x0 = 4i64;
    let y0 = 4i64;
    fill_rect(rgb, w, h, x0, y0, box_w, box_h, LEGEND_BG);
    // 1 px border
    for col in x0..x0 + box_w {
        put(rgb, w, h, col, y0, LEGEND_BORDER);
        put(rgb, w, h, col, y0 + box_h - 1, LEGEND_BORDER);
    }
    for row in y0..y0 + box_h {
        put(rgb, w, h, x0, row, LEGEND_BORDER);
        put(rgb, w, h, x0 + box_w - 1, row, LEGEND_BORDER);
    }
    for (i, line) in lines.iter().enumerate() {
        let color = if i == 0 { accent } else if i == 1 { TEXT_MAIN } else { TEXT_DIM };
        draw_text(rgb, w, h, x0 + 4, y0 + 4 + i as i64 * 9, line, color);
    }
}

fn encode_png(rgb: &[u8], w: usize, h: usize) -> Result<Vec<u8>, crate::TraceError> {
    if w == 0 || h == 0 || w > u32::MAX as usize || h > u32::MAX as usize || rgb.len() != w * h * 3 {
        return Err(crate::TraceError::Io(format!(
            "cannot encode overlay PNG: invalid buffer ({}x{}, {} bytes)",
            w,
            h,
            rgb.len()
        )));
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc
            .write_header()
            .map_err(|e| crate::TraceError::Io(format!("cannot encode overlay PNG header: {e}")))?;
        writer
            .write_image_data(rgb)
            .map_err(|e| crate::TraceError::Io(format!("cannot encode overlay PNG data: {e}")))?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_segment_handles_inside_outside_and_crossing() {
        let a = clip_segment(Pt::new(2.0, 2.0), Pt::new(8.0, 8.0), 10.0, 10.0).unwrap();
        assert_eq!(a.0, Pt::new(2.0, 2.0));
        assert!(clip_segment(Pt::new(-5.0, 2.0), Pt::new(-1.0, 8.0), 10.0, 10.0).is_none());
        let c = clip_segment(Pt::new(-5.0, 5.0), Pt::new(15.0, 5.0), 10.0, 10.0).unwrap();
        assert_eq!(c.0, Pt::new(0.0, 5.0));
        assert_eq!(c.1, Pt::new(10.0, 5.0));
    }

    #[test]
    fn overlay_is_a_valid_deterministic_png_with_expected_size() {
        let img = GrayImage {
            width: 40,
            height: 30,
            luma: vec![240; 1200],
        };
        let roi = Roi { x0: 5, y0: 5, x1: 30, y1: 22 };
        let curve = Sampled::from_polyline(
            vec![Pt::new(8.0, 8.0), Pt::new(28.0, 20.0)],
            false,
        );
        let whiskers = vec![(Pt::new(12.0, 10.0), Pt::new(12.0, 14.0))];
        let legend = vec!["CHECK LINE OK".to_string(), "RMS 0.10PX".to_string()];
        let input = OverlayInput {
            img: &img,
            roi,
            curve_px: Some(&curve),
            seed_px: None,
            whiskers: &whiskers,
            curve_good: true,
            legend: &legend,
        };
        let a = render_png(&input).expect("overlay encodes");
        let b = render_png(&input).expect("overlay encodes");
        assert_eq!(a, b);
        assert_eq!(&a[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        // IHDR width/height at bytes 16..24 (big endian)
        let w = u32::from_be_bytes([a[16], a[17], a[18], a[19]]);
        let h = u32::from_be_bytes([a[20], a[21], a[22], a[23]]);
        assert_eq!((w, h), (25, 17));
        // On this small crop there is no room for the text legend: the overlay keeps the
        // curve visible and only draws a small verdict swatch at the top-left corner.
        let decoded = image::load_from_memory(&a).unwrap().to_rgb8();
        let mut swatch = 0;
        for row in 2..10u32 {
            for col in 2..10u32 {
                let p = decoded.get_pixel(col, row).0;
                if p == [GREEN[0], GREEN[1], GREEN[2]] {
                    swatch += 1;
                }
            }
        }
        assert!(swatch >= 36, "verdict swatch present: {swatch} green pixels");
        // the curve row around y = 5..12 in overlay coords stays visible (not all legend bg)
        let mut legend_bg = 0;
        for row in 0..17u32 {
            for col in 0..25u32 {
                let p = decoded.get_pixel(col, row).0;
                if p == [LEGEND_BG[0], LEGEND_BG[1], LEGEND_BG[2]] {
                    legend_bg += 1;
                }
            }
        }
        assert!(legend_bg <= 100, "no full-size legend on a 25x17 crop ({legend_bg} bg pixels)");
    }
}
