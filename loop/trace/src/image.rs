//! Raster input: decode (PNG; JPEG/TIFF through the `image` crate), luma, ROI clamp,
//! Otsu/fixed ink threshold, ink pixel extraction.
//!
//! Decode limits are enforced **from the image header before any pixel buffer is
//! allocated** (see [`MAX_IMAGE_SIDE`], [`MAX_IMAGE_PIXELS`], [`MAX_DECODE_ALLOC_BYTES`]);
//! oversized frames are rejected with a typed `image:` error. All corrupt/truncated input
//! is reported as a typed error, never a panic.

use std::path::Path;

use serde_json::Value;

use crate::calib::{rect, fmt_num};
use crate::geom::Pt;
use crate::TraceError;

/// Maximum image side (width or height) in pixels accepted from the header.
pub const MAX_IMAGE_SIDE: u32 = 10_000;
/// Maximum image area in pixels accepted from the header (25 MP). A 25 MP RGBA frame is
/// 100 MB decoded plus 25 MB luma; worst-case working memory stays under ~200 MB.
pub const MAX_IMAGE_PIXELS: u64 = 25_000_000;
/// Decoder allocation limit handed to the `image` crate (`Limits::max_alloc`).
pub const MAX_DECODE_ALLOC_BYTES: u64 = 256 * 1024 * 1024;
/// Maximum size of the image file on disk accepted for decoding (64 MiB). Checked from the
/// file metadata before any parsing or decoding; a 25 MP 8-bit frame is a few MB compressed
/// (≤ 100 MB uncompressed), so 64 MiB covers realistic crops/sheets while bounding input bytes.
pub const MAX_IMAGE_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Minimum image side accepted.
pub const MIN_IMAGE_SIDE: u32 = 8;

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

fn reader_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_ALLOC_BYTES);
    limits
}

fn open_reader(path: &Path) -> Result<image::ImageReader<std::io::BufReader<std::fs::File>>, TraceError> {
    let reader = image::ImageReader::open(path)
        .map_err(|e| TraceError::Io(format!("cannot open image {}: {e}", path.display())))?;
    reader
        .with_guessed_format()
        .map_err(|e| TraceError::Io(format!("cannot read image {}: {e}", path.display())))
}

#[inline]
fn luma_rgb(r: u8, g: u8, b: u8) -> u8 {
    (0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64)
        .round()
        .clamp(0.0, 255.0) as u8
}

#[inline]
fn composite_over_white(c: u8, a: u8) -> f64 {
    if a == 255 {
        c as f64
    } else {
        let af = a as f64 / 255.0;
        c as f64 * af + 255.0 * (1.0 - af)
    }
}

/// Convert a decoded image to 8-bit luma: alpha composited over white (paper), Rec.709
/// luma rounded to 8 bits. Common 8-bit layouts are converted in place without an extra
/// full-size RGBA copy; 16-bit/other layouts go through `to_rgba8`.
fn dynamic_to_luma(img: image::DynamicImage) -> Vec<u8> {
    match img {
        image::DynamicImage::ImageLuma8(buf) => buf.into_raw(),
        image::DynamicImage::ImageLumaA8(buf) => buf
            .pixels()
            .map(|p| composite_over_white(p.0[0], p.0[1]).round().clamp(0.0, 255.0) as u8)
            .collect(),
        image::DynamicImage::ImageRgb8(buf) => buf
            .pixels()
            .map(|p| luma_rgb(p.0[0], p.0[1], p.0[2]))
            .collect(),
        image::DynamicImage::ImageRgba8(buf) => buf
            .pixels()
            .map(|p| {
                let (rf, gf, bf) = (
                    composite_over_white(p.0[0], p.0[3]),
                    composite_over_white(p.0[1], p.0[3]),
                    composite_over_white(p.0[2], p.0[3]),
                );
                (0.2126 * rf + 0.7152 * gf + 0.0722 * bf)
                    .round()
                    .clamp(0.0, 255.0) as u8
            })
            .collect(),
        other => {
            let rgba = other.to_rgba8();
            rgba.pixels()
                .map(|p| {
                    let [r, g, b, a] = p.0;
                    if a == 255 {
                        luma_rgb(r, g, b)
                    } else {
                        let (rf, gf, bf) = (composite_over_white(r, a), composite_over_white(g, a), composite_over_white(b, a));
                        (0.2126 * rf + 0.7152 * gf + 0.0722 * bf)
                            .round()
                            .clamp(0.0, 255.0) as u8
                    }
                })
                .collect()
        }
    }
}

/// Load an image and convert to 8-bit luma. PNG is the required format; JPEG and TIFF are
/// decoded through the `image` crate. The header dimensions are read first and checked
/// against [`MAX_IMAGE_SIDE`] / [`MAX_IMAGE_PIXELS`] **before** the decoder allocates any
/// pixel buffer; the decode itself runs with `image::Limits` (`max_image_width`,
/// `max_image_height`, `max_alloc`). Oversized, malformed or truncated inputs return a
/// typed `image:` error and never panic.
pub fn load_luma(path: &Path) -> Result<GrayImage, TraceError> {
    // File-byte cap first: rejects oversized inputs from metadata before any parsing/decoding.
    let meta = std::fs::metadata(path)
        .map_err(|e| TraceError::Io(format!("cannot open image {}: {e}", path.display())))?;
    if meta.len() > MAX_IMAGE_FILE_BYTES {
        return Err(TraceError::Image(format!(
            "image file {} is too large: {} bytes exceeds the {} byte ({} MiB) file limit; rejected before decoding",
            path.display(),
            meta.len(),
            MAX_IMAGE_FILE_BYTES,
            MAX_IMAGE_FILE_BYTES / (1024 * 1024)
        )));
    }
    let reader = open_reader(path)?;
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

    // Header-only dimension probe: constructs the format decoder and reads its dimensions
    // without allocating a pixel buffer. The probe leaves dimensions unbounded (only the
    // allocation cap applies) so that oversized frames are rejected below with our own
    // typed message naming the limit, still before any pixel buffer exists.
    let mut probe = reader;
    let mut probe_limits = image::Limits::default();
    probe_limits.max_image_width = None;
    probe_limits.max_image_height = None;
    probe_limits.max_alloc = Some(MAX_DECODE_ALLOC_BYTES);
    probe.limits(probe_limits);
    let (w_u32, h_u32) = probe.into_dimensions().map_err(|e| {
        TraceError::Image(format!(
            "cannot read image dimensions of {}: {e}",
            path.display()
        ))
    })?;
    if w_u32 < MIN_IMAGE_SIDE || h_u32 < MIN_IMAGE_SIDE {
        return Err(TraceError::Image(format!(
            "image {} is too small: {w_u32}x{h_u32} (minimum {MIN_IMAGE_SIDE}x{MIN_IMAGE_SIDE} px)",
            path.display()
        )));
    }
    if w_u32 > MAX_IMAGE_SIDE
        || h_u32 > MAX_IMAGE_SIDE
        || (w_u32 as u64) * (h_u32 as u64) > MAX_IMAGE_PIXELS
    {
        return Err(TraceError::Image(format!(
            "image {} is too large: {w_u32}x{h_u32} px exceeds the decode limit ({} px per side, {} MP = {} pixels); rejected from its header before decoding",
            path.display(),
            MAX_IMAGE_SIDE,
            MAX_IMAGE_PIXELS / 1_000_000,
            MAX_IMAGE_PIXELS
        )));
    }
    let (w, h) = (w_u32 as usize, h_u32 as usize);

    // Decode with the same strict limits (the probe consumed the reader; re-open).
    let mut reader = open_reader(path)?;
    reader.limits(reader_limits());
    let img = reader
        .decode()
        .map_err(|e| TraceError::Image(format!("cannot decode {}: {e}", path.display())))?;
    let (dw, dh) = (img.width() as usize, img.height() as usize);
    if (dw, dh) != (w, h) {
        return Err(TraceError::Image(format!(
            "image {} changed dimensions between header ({w}x{h}) and decode ({dw}x{dh})",
            path.display()
        )));
    }
    let luma = dynamic_to_luma(img);
    if luma.len() != w * h {
        return Err(TraceError::Image(format!(
            "image {} decoded to an unexpected luma buffer ({} bytes for {w}x{h})",
            path.display(),
            luma.len()
        )));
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

/// Typed ink-extraction failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InkFailure {
    /// No usable ink/paper threshold in the ROI (typed reason `ink_threshold_failed`).
    Threshold {
        /// Full explanatory message, prefixed `ink_threshold_failed: `.
        message: String,
    },
    /// More ink pixels than the configured budget (typed reason `too_many_ink_points`).
    /// Extraction stops storing pixels at the budget; `ink_points` is the full count.
    TooManyInk { ink_points: u64, limit: usize },
}

impl InkFailure {
    /// Typed result reason.
    pub fn reason(&self) -> &'static str {
        match self {
            InkFailure::Threshold { .. } => "ink_threshold_failed",
            InkFailure::TooManyInk { .. } => "too_many_ink_points",
        }
    }
    /// Explanatory message for result notes.
    pub fn message(&self) -> String {
        match self {
            InkFailure::Threshold { message } => message.clone(),
            InkFailure::TooManyInk { ink_points, limit } => format!(
                "too_many_ink_points: ROI has {ink_points} ink pixel(s), exceeding max_ink_points {limit}; shrink the ROI or raise options.max_ink_points (hard ceiling 1000000)"
            ),
        }
    }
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
/// `fixed = None` Otsu picks the dark class.
///
/// * No usable ink/paper contrast (flat or nearly flat ROI, separation < 16 levels) →
///   [`InkFailure::Threshold`].
/// * More than `max_ink_points` dark pixels → [`InkFailure::TooManyInk`]. The pixel list
///   stores at most `max_ink_points` entries (the full count is still reported), so memory
///   stays bounded even on a dense ROI; the scan itself is O(ROI pixels).
pub fn extract_ink(
    img: &GrayImage,
    roi: Roi,
    fixed: Option<u8>,
    max_ink_points: usize,
) -> Result<InkResult, InkFailure> {
    let (threshold, mode, separation) = match fixed {
        Some(t) => (t, "fixed", None),
        None => match otsu_threshold(img, roi) {
            Some((t, sep)) if sep >= 16.0 => (t, "otsu", Some(sep)),
            Some((t, sep)) => {
                return Err(InkFailure::Threshold {
                    message: format!(
                        "ink_threshold_failed: Otsu class separation {} < 16 luma levels in ROI (threshold {t}); no usable ink/paper contrast",
                        fmt_num(sep)
                    ),
                })
            }
            None => {
                return Err(InkFailure::Threshold {
                    message:
                        "ink_threshold_failed: ROI luma is flat; Otsu found no ink/paper threshold"
                            .to_string(),
                })
            }
        },
    };
    let mut ink = Vec::new();
    let mut dark = 0u64;
    let limit = max_ink_points as u64;
    let total = (roi.width() * roi.height()) as u64;
    for row in roi.y0..roi.y1 {
        let base = row * img.width;
        for col in roi.x0..roi.x1 {
            if img.luma[base + col] <= threshold {
                dark += 1;
                if dark <= limit {
                    ink.push(Pt::new(col as f64 + 0.5, row as f64 + 0.5));
                }
            }
        }
    }
    if dark > limit {
        return Err(InkFailure::TooManyInk {
            ink_points: dark,
            limit: max_ink_points,
        });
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
        let ink = extract_ink(&img, roi, None, 100).unwrap();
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
        let ink = extract_ink(&img, roi, None, 1000).unwrap();
        assert_eq!(ink.ink.len(), 60); // central + both edges selected (threshold >= 140)
    }

    #[test]
    fn flat_roi_is_threshold_failure() {
        let img = img_from(10, 10, |_, _| 250);
        let roi = Roi { x0: 0, y0: 0, x1: 10, y1: 10 };
        let err = extract_ink(&img, roi, None, 100).unwrap_err();
        assert_eq!(err.reason(), "ink_threshold_failed");
        assert!(err.message().starts_with("ink_threshold_failed"), "{}", err.message());
        // fixed threshold on a blank ROI simply finds no ink
        let ink = extract_ink(&img, roi, Some(128), 100).unwrap();
        assert!(ink.ink.is_empty());
    }

    #[test]
    fn ink_budget_is_enforced_with_typed_failure() {
        let img = img_from(20, 20, |c, _| if c < 5 { 20 } else { 250 }); // 100 dark pixels
        let roi = Roi { x0: 0, y0: 0, x1: 20, y1: 20 };
        // exactly at the budget: ok
        assert_eq!(extract_ink(&img, roi, None, 100).unwrap().ink.len(), 100);
        // one below: typed refusal reporting the full count
        let err = extract_ink(&img, roi, None, 99).unwrap_err();
        assert_eq!(err, InkFailure::TooManyInk { ink_points: 100, limit: 99 });
        assert_eq!(err.reason(), "too_many_ink_points");
        assert!(err.message().contains("max_ink_points 99"), "{}", err.message());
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

    // --- P1-3 image header / decode-limit tests ----------------------------------------

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= b as u32;
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    static TEST_NONCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    fn tmp_file(tag: &str, ext: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "scarpa-trace-image-{}-{}-{}",
            std::process::id(),
            tag,
            TEST_NONCE.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(format!("f.{ext}"));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    /// A structurally valid PNG (real IHDR/IDAT/IEND from an 8x8 canvas) whose IHDR
    /// dimensions are patched to `w x h` with the CRC fixed up. Only a few hundred bytes
    /// on disk, declaring an arbitrarily large frame.
    fn patched_dims_png(w: u32, h: u32) -> Vec<u8> {
        let mut bytes = crate::synth::Canvas::new(8, 8, 255).to_png();
        bytes[16..20].copy_from_slice(&w.to_be_bytes());
        bytes[20..24].copy_from_slice(&h.to_be_bytes());
        let crc = crc32(&bytes[12..29]);
        bytes[29..33].copy_from_slice(&crc.to_be_bytes());
        bytes
    }

    #[test]
    fn oversized_image_headers_are_rejected_before_decode() {
        // 20000x20000 RGB would be a 400 MP / 1.2 GB frame; the file here is < 1 KB.
        let p = tmp_file("huge-side", "png", &patched_dims_png(20_000, 20_000));
        let t0 = std::time::Instant::now();
        let err = load_luma(&p).unwrap_err();
        assert!(t0.elapsed().as_secs_f64() < 1.0, "rejection must be fast");
        let msg = err.to_string();
        assert!(msg.contains("too large") && msg.contains("20000x20000"), "{msg}");
        assert!(msg.contains("rejected from its header before decoding"), "{msg}");
        assert!(matches!(err, TraceError::Image(_)));
        let _ = std::fs::remove_dir_all(p.parent().unwrap());

        // Past the side limit (10001 px) even with a tiny height.
        let p = tmp_file("side", "png", &patched_dims_png(10_001, 8));
        let err = load_luma(&p).unwrap_err();
        assert!(err.to_string().contains("too large"), "{err}");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());

        // Within the side limit but over the pixel cap: 6000 x 5000 = 30 MP > 25 MP.
        let p = tmp_file("area", "png", &patched_dims_png(6_000, 5_000));
        let err = load_luma(&p).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("too large") && msg.contains("6000x5000"), "{msg}");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());

        // Exactly at the pixel cap (5000 x 5000 = 25 MP) passes the size check and fails
        // later in decode because the pixel data belongs to an 8x8 image — still a typed
        // image error, never a panic and never a 25 MP allocation from this tiny file.
        let p = tmp_file("cap", "png", &patched_dims_png(5_000, 5_000));
        let err = load_luma(&p).unwrap_err();
        assert!(err.to_string().contains("cannot decode"), "{err}");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());

        // Too small header.
        let p = tmp_file("small", "png", &patched_dims_png(4, 4));
        let err = load_luma(&p).unwrap_err();
        assert!(err.to_string().contains("too small"), "{err}");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn corrupt_and_truncated_images_never_panic() {
        // Garbage PNG bytes, truncated PNG, valid PNG header with bogus CRC, truncated JPEG
        // SOI marker, garbage TIFF header, empty file.
        let mut bad_crc = patched_dims_png(8, 8);
        bad_crc[20] ^= 0xFF; // flip an IHDR payload byte without fixing the CRC
        let mut no_idat = patched_dims_png(8, 8);
        no_idat.truncate(33); // signature + IHDR only, no IDAT/IEND
        let cases: Vec<(&str, &str, Vec<u8>)> = vec![
            ("garbage", "png", b"not an image at all".to_vec()),
            ("empty", "png", Vec::new()),
            ("badcrc", "png", bad_crc),
            ("noidat", "png", no_idat),
            ("truncated", "png", vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I']),
            ("jpeg-soi", "jpg", vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00]),
            ("tiff-bad", "tiff", vec![0x49, 0x49, 0x2A, 0x00, 0xFF, 0xFF, 0xFF, 0xFF]),
        ];
        for (tag, ext, bytes) in cases {
            let p = tmp_file(tag, ext, &bytes);
            let res = load_luma(&p);
            assert!(res.is_err(), "{tag}: corrupt input must be a typed error");
            let err = res.err().unwrap();
            assert!(
                matches!(err, TraceError::Image(_) | TraceError::Io(_)),
                "{tag}: {err:?}"
            );
            let _ = std::fs::remove_dir_all(p.parent().unwrap());
        }
    }

    #[test]
    fn oversized_file_bytes_are_rejected_before_parsing() {
        let p = tmp_file("bigfile", "png", b"placeholder");
        // Grow the file to one byte past the file cap without writing 64 MiB of data.
        let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_len(MAX_IMAGE_FILE_BYTES + 1).unwrap();
        drop(f);
        let t0 = std::time::Instant::now();
        let err = load_luma(&p).unwrap_err();
        assert!(t0.elapsed().as_secs_f64() < 1.0, "file-size rejection must be fast");
        let msg = err.to_string();
        assert!(msg.contains("image file") && msg.contains("too large"), "{msg}");
        assert!(msg.contains("67108865 bytes") && msg.contains("64 MiB"), "{msg}");
        assert!(msg.contains("rejected before decoding"), "{msg}");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
        // A missing path is a typed io error, not a panic.
        let err = load_luma(&std::env::temp_dir().join("scarpa-trace-definitely-missing.png")).unwrap_err();
        assert!(matches!(err, TraceError::Io(_)), "{err:?}");
        // A directory path is a typed error too.
        let dir = std::env::temp_dir();
        assert!(load_luma(&dir).is_err());
    }

    #[test]
    fn valid_png_roundtrip_via_loader_and_luma_conversion_matches() {
        // 8-bit gray, RGB and RGBA PNGs written through the synthetic canvas / image crate.
        let canvas = crate::synth::Canvas::new(16, 12, 200);
        let p = tmp_file("gray-ok", "png", &canvas.to_png());
        let g = load_luma(&p).unwrap();
        assert_eq!((g.width, g.height), (16, 12));
        assert!(g.luma.iter().all(|&v| v == 200));
        let _ = std::fs::remove_dir_all(p.parent().unwrap());

        // RGBA with half-transparent dark pixel: composited over white.
        let rgba = image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 0, 0, 128]));
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgba8(rgba)
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        let p = tmp_file("rgba-ok", "png", &buf);
        let g = load_luma(&p).unwrap();
        // 0*0.502 + 255*0.498 = 127.0 -> 127
        assert!(g.luma.iter().all(|&v| v == 127), "luma {:?}", &g.luma[..4]);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }
}
