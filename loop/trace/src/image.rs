//! Raster input: decode (PNG; JPEG/TIFF through the `image` crate), luma, ROI clamp,
//! Otsu/fixed ink threshold, ink pixel extraction.

use std::path::Path;

use serde_json::Value;

use crate::calib::{rect, fmt_num};
use crate::geom::Pt;
use crate::TraceError;

/// 8-bit luma raster. Row-major, `luma[row * width + col]`.
#[derive(Clone, Debug)]
pub struct GrayImage {
    pub width: usize,
    pub height: usize,
    pub luma: Vec<u8>,
}

impl GrayImage {
    pub fn pixel(&self, col: usize, row: usize) -> u8 {
        self.luma[row * self.width + col]
    }
}

/// Load an image and convert to 8-bit luma. PNG is the required format; JPEG and TIFF are
/// decoded through the `image` crate when available. Alpha is composited over white
/// (paper), then Rec.709 luma is rounded to 8 bits.
pub fn load_luma(path: &Path) -> Result<GrayImage, TraceError> {
    let reader = image::ImageReader::open(path)
        .map_err(|e| TraceError::Io(format!("cannot open image {}: {e}", path.display())))?;
    let reader = reader
        .with_guessed_format()
        .map_err(|e| TraceError::Io(format!("cannot read image {}: {e}", path.display())))?;
    match reader.format() {
        Some(image::ImageFormat::Png) | Some(image::ImageFormat::Jpeg) | Some(image::ImageFormat::Tiff) => {}
        Some(other) => {
            return Err(TraceError::Image(format!(
                "unsupported image format {other:?} for {} (PNG, JPEG and TIFF are accepted)",
                path.display()
            )))
        }
        None => {
            return Err(TraceError::Image(format!(
                "unrecognised image format for {} (PNG, JPEG and TIFF are accepted)",
                path.display()
            )))
        }
    }
    let img = reader
        .decode()
        .map_err(|e| TraceError::Image(format!("cannot decode {}: {e}", path.display())))?;
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w < 8 || h < 8 {
        return Err(TraceError::Image(format!(
            "image {} is too small: {w}x{h} (minimum 8x8 px)",
            path.display()
        )));
    }
    if w > 20_000 || h > 20_000 || w.saturating_mul(h) > 100_000_000 {
        return Err(TraceError::Image(format!(
            "image {} is too large: {w}x{h} (limit 20000 px per side, 100 MP)",
            path.display()
        )));
    }
    let rgba = img.to_rgba8();
    let mut luma = Vec::with_capacity(w * h);
    for px in rgba.pixels() {
        let [r, g, b, a] = px.0;
        let (rf, gf, bf) = if a == 255 {
            (r as f64, g as f64, b as f64)
        } else {
            let af = a as f64 / 255.0;
            let bg = 255.0 * (1.0 - af);
            (r as f64 * af + bg, g as f64 * af + bg, b as f64 * af + bg)
        };
        let y = (0.2126 * rf + 0.7152 * gf + 0.0722 * bf).round().clamp(0.0, 255.0) as u8;
        luma.push(y);
    }
    Ok(GrayImage {
        width: w,
        height: h,
        luma,
    })
}

/// Integer pixel rectangle `[x0, y0, x1, y1)` clamped to the image: columns
/// `x0..x1`, rows `y0..y1`. Continuous pixel coordinates span `[x0, x1] × [y0, y1]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Roi {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Roi {
    pub fn width(&self) -> usize {
        self.x1 - self.x0
    }
    pub fn height(&self) -> usize {
        self.y1 - self.y0
    }
    pub fn contains_px(&self, col: usize, row: usize) -> bool {
        col >= self.x0 && col < self.x1 && row >= self.y0 && row < self.y1
    }
    /// True when continuous pixel point `p` lies inside the ROI rectangle.
    pub fn contains_continuous(&self, p: Pt) -> bool {
        let x0 = self.x0 as f64;
        let y0 = self.y0 as f64;
        let x1 = self.x1 as f64;
        let y1 = self.y1 as f64;
        p.x >= x0 && p.x < x1 && p.y >= y0 && p.y < y1
    }

    /// Parse and clamp `image.roi_px` = `[x0, y0, x1, y1]` against an image of size
    /// `img_w × img_h`. Numbers are rounded to integer pixel edges, clamped to the image,
    /// and must leave at least a 2×2 px region.
    pub fn from_json(v: Option<&Value>, img_w: usize, img_h: usize) -> Result<Roi, String> {
        let r = rect(v, "image.roi_px")?;
        let x0f = r[0].round();
        let y0f = r[1].round();
        let x1f = r[2].round();
        let y1f = r[3].round();
        if !(x0f < x1f && y0f < y1f) {
            return Err(format!(
                "image.roi_px must satisfy x0 < x1 and y0 < y1 (got [{},{},{},{}])",
                fmt_num(r[0]), fmt_num(r[1]), fmt_num(r[2]), fmt_num(r[3])
            ));
        }
        let x0 = x0f.max(0.0).min(img_w as f64) as usize;
        let y0 = y0f.max(0.0).min(img_h as f64) as usize;
        let x1 = x1f.max(0.0).min(img_w as f64) as usize;
        let y1 = y1f.max(0.0).min(img_h as f64) as usize;
        if x1 < x0 + 2 || y1 < y0 + 2 {
            return Err(format!(
                "image.roi_px [{},{},{},{}] leaves less than 2x2 px inside the {}x{} image",
                fmt_num(r[0]), fmt_num(r[1]), fmt_num(r[2]), fmt_num(r[3]), img_w, img_h
            ));
        }
        Ok(Roi { x0, y0, x1, y1 })
    }
}

/// Result of ink thresholding in the ROI. `ink` holds pixel-centre coordinates
/// `(col + 0.5, row + 0.5)` in absolute image space, in row-major order.
#[derive(Clone, Debug)]
pub struct InkResult {
    pub ink: Vec<Pt>,
    pub threshold: u8,
    pub mode: &'static str,
    pub separation: Option<f64>,
    pub ink_fraction: f64,
}

/// Otsu threshold on the ROI luma histogram. Returns `(threshold, separation)` where
/// `separation = mean_bright - mean_dark` at that threshold. Returns `None` when the
/// histogram has fewer than two populated classes (flat ROI).
pub fn otsu_threshold(img: &GrayImage, roi: Roi) -> Option<(u8, f64)> {
    let mut hist = [0u64; 256];
    let mut total = 0u64;
    for row in roi.y0..roi.y1 {
        let base = row * img.width;
        for col in roi.x0..roi.x1 {
            hist[img.luma[base + col] as usize] += 1;
            total += 1;
        }
    }
    if total == 0 {
        return None;
    }
    let sum_all: f64 = (0..256).map(|i| i as f64 * hist[i] as f64).sum();
    let mut w0 = 0u64;
    let mut sum0 = 0.0f64;
    let mut best_var = -1.0f64;
    let mut best_t: Option<usize> = None;
    let mut best_sep = 0.0f64;
    for t in 0..256 {
        w0 += hist[t];
        sum0 += t as f64 * hist[t] as f64;
        let w1 = total - w0;
        if w0 == 0 || w1 == 0 {
            continue;
        }
        let m0 = sum0 / w0 as f64;
        let m1 = (sum_all - sum0) / w1 as f64;
        let var = w0 as f64 * w1 as f64 * (m0 - m1) * (m0 - m1);
        if var > best_var {
            best_var = var;
            best_t = Some(t);
            best_sep = m1 - m0;
        }
    }
    best_t.map(|t| (t as u8, best_sep))
}

/// Threshold ink in the ROI. With `fixed = Some(t)` pixels with luma ≤ t are ink; with
/// `fixed = None` Otsu picks the dark class. Returns `Err(reason)` when no usable
/// ink/paper contrast exists (flat or nearly flat ROI, or separation < 16 levels).
pub fn extract_ink(img: &GrayImage, roi: Roi, fixed: Option<u8>) -> Result<InkResult, String> {
    let (threshold, mode, separation) = match fixed {
        Some(t) => (t, "fixed", None),
        None => match otsu_threshold(img, roi) {
            Some((t, sep)) if sep >= 16.0 => (t, "otsu", Some(sep)),
            Some((t, sep)) => {
                return Err(format!(
                    "ink_threshold_failed: Otsu class separation {} < 16 luma levels in ROI (threshold {t}); no usable ink/paper contrast",
                    fmt_num(sep)
                ))
            }
            None => {
                return Err(
                    "ink_threshold_failed: ROI luma is flat; Otsu found no ink/paper threshold"
                        .to_string(),
                )
            }
        },
    };
    let mut ink = Vec::new();
    let mut dark = 0u64;
    let total = (roi.width() * roi.height()) as u64;
    for row in roi.y0..roi.y1 {
        let base = row * img.width;
        for col in roi.x0..roi.x1 {
            if img.luma[base + col] <= threshold {
                ink.push(Pt::new(col as f64 + 0.5, row as f64 + 0.5));
                dark += 1;
            }
        }
    }
    Ok(InkResult {
        ink,
        threshold,
        mode,
        separation,
        ink_fraction: dark as f64 / total as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img_from(w: usize, h: usize, f: impl Fn(usize, usize) -> u8) -> GrayImage {
        let mut luma = Vec::with_capacity(w * h);
        for row in 0..h {
            for col in 0..w {
                luma.push(f(col, row));
            }
        }
        GrayImage { width: w, height: h, luma }
    }

    #[test]
    fn otsu_separates_bimodal_and_extracts_pixel_centres() {
        // 10x10: columns 4..6 are dark ink in rows 2..8
        let img = img_from(10, 10, |c, r| if (4..6).contains(&c) && (2..8).contains(&r) { 20 } else { 250 });
        let roi = Roi { x0: 0, y0: 0, x1: 10, y1: 10 };
        let ink = extract_ink(&img, roi, None).unwrap();
        assert_eq!(ink.mode, "otsu");
        assert_eq!(ink.ink.len(), 12);
        assert_eq!(ink.ink[0], Pt::new(4.5, 2.5));
        assert!(ink.threshold >= 20 && ink.threshold < 250);
        assert!(ink.separation.unwrap() > 200.0);
    }

    #[test]
    fn otsu_handles_antialiased_grey_levels() {
        let img = img_from(20, 20, |c, _| match c {
            8 => 40,
            7 | 9 => 140,
            _ => 255,
        });
        let roi = Roi { x0: 0, y0: 0, x1: 20, y1: 20 };
        let ink = extract_ink(&img, roi, None).unwrap();
        assert_eq!(ink.ink.len(), 60); // central + both edges selected (threshold >= 140)
    }

    #[test]
    fn flat_roi_is_threshold_failure() {
        let img = img_from(10, 10, |_, _| 250);
        let roi = Roi { x0: 0, y0: 0, x1: 10, y1: 10 };
        let err = extract_ink(&img, roi, None).unwrap_err();
        assert!(err.starts_with("ink_threshold_failed"), "{err}");
        // fixed threshold on a blank ROI simply finds no ink
        let ink = extract_ink(&img, roi, Some(128)).unwrap();
        assert!(ink.ink.is_empty());
    }

    #[test]
    fn roi_clamps_to_image_and_rejects_tiny_or_empty() {
        let v = serde_json::json!([-10, -10, 50, 60]);
        let roi = Roi::from_json(Some(&v), 40, 50).unwrap();
        assert_eq!(roi, Roi { x0: 0, y0: 0, x1: 40, y1: 50 });
        let v = serde_json::json!([100, 100, 200, 200]);
        assert!(Roi::from_json(Some(&v), 40, 50).is_err());
        let v = serde_json::json!([5, 5, 6, 30]);
        assert!(Roi::from_json(Some(&v), 40, 50).is_err());
        let v = serde_json::json!([10, 10, 5, 30]);
        assert!(Roi::from_json(Some(&v), 40, 50).is_err());
    }
}
