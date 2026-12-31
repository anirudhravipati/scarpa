//! Deterministic synthetic rasteriser for tests and manual experiments: draws curve
//! strokes with a given pixel width (anti-aliased or hard-edged) on a light canvas,
//! optional fixed-seed speckle, PNG encoding via `png`.
//!
//! Not part of the CLI contract; public so integration tests and demos can build fixtures
//! from the same geometry the tool fits.

use crate::calib::Calibration;
use crate::curve::Curve;
use crate::geom::{nearest_on_segment, Pt};

/// Grayscale canvas (`luma[row * width + col]`).
#[derive(Clone, Debug)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub luma: Vec<u8>,
}

impl Canvas {
    pub fn new(width: usize, height: usize, background: u8) -> Self {
        Self {
            width,
            height,
            luma: vec![background; width * height],
        }
    }

    /// Draw a polyline stroke (round joins/caps, `width_px` wide) with value `ink`.
    /// `anti_alias = false` gives hard edges (coverage ≥ 0.5), `true` blends linearly.
    pub fn stroke_polyline(
        &mut self,
        pts: &[Pt],
        closed: bool,
        width_px: f64,
        ink: u8,
        anti_alias: bool,
    ) {
        let n = pts.len();
        if n == 0 {
            return;
        }
        if n == 1 {
            let mut cov = vec![0.0f32; self.width * self.height];
            let half = width_px * 0.5;
            let cx = pts[0].x.floor() as i64;
            let cy = pts[0].y.floor() as i64;
            let r = half.ceil() as i64 + 1;
            for row in (cy - r)..=(cy + r) {
                for col in (cx - r)..=(cx + r) {
                    if col < 0 || row < 0 || col >= self.width as i64 || row >= self.height as i64 {
                        continue;
                    }
                    let d = (Pt::new(col as f64 + 0.5, row as f64 + 0.5)).sub(pts[0]).norm();
                    let c = if anti_alias {
                        (half + 0.5 - d).clamp(0.0, 1.0) as f32
                    } else if d <= half {
                        1.0
                    } else {
                        0.0
                    };
                    let idx = row as usize * self.width + col as usize;
                    cov[idx] = cov[idx].max(c);
                }
            }
            self.apply_coverage(&cov, ink);
            return;
        }
        let segs = if closed { n } else { n - 1 };
        let mut cov = vec![0.0f32; self.width * self.height];
        let half = width_px * 0.5;
        for i in 0..segs {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            let pad = half + 1.0;
            let x0 = ((a.x.min(b.x) - pad).floor() as i64).max(0);
            let y0 = ((a.y.min(b.y) - pad).floor() as i64).max(0);
            let x1 = ((a.x.max(b.x) + pad).ceil() as i64).min(self.width as i64 - 1);
            let y1 = ((a.y.max(b.y) + pad).ceil() as i64).min(self.height as i64 - 1);
            for row in y0..=y1 {
                for col in x0..=x1 {
                    let p = Pt::new(col as f64 + 0.5, row as f64 + 0.5);
                    let (_, d, _) = nearest_on_segment(p, a, b);
                    let c = if anti_alias {
                        (half + 0.5 - d).clamp(0.0, 1.0) as f32
                    } else if d <= half {
                        1.0
                    } else {
                        0.0
                    };
                    if c > 0.0 {
                        let idx = row as usize * self.width + col as usize;
                        if c > cov[idx] {
                            cov[idx] = c;
                        }
                    }
                }
            }
        }
        self.apply_coverage(&cov, ink);
    }

    fn apply_coverage(&mut self, cov: &[f32], ink: u8) {
        for (y, &c) in self.luma.iter_mut().zip(cov.iter()) {
            if c > 0.0 {
                let v = (*y as f64) * (1.0 - c as f64) + ink as f64 * c as f64;
                *y = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    /// Draw a paper-space curve through the calibration, flattening at `sagitta_um`.
    /// Returns the flattening refusal when the curve cannot meet `sagitta_um` within the
    /// chord budget (nothing is drawn in that case).
    pub fn stroke_curve(
        &mut self,
        curve: &Curve,
        calib: &Calibration,
        width_px: f64,
        ink: u8,
        anti_alias: bool,
        sagitta_um: f64,
    ) -> Result<(), crate::curve::FlattenError> {
        let s = curve.flatten(sagitta_um)?;
        let px: Vec<Pt> = s.pts.iter().map(|p| calib.paper_to_px(*p)).collect();
        let closed = s.closed;
        // For closed curves the flattened sample already repeats the start point at the
        // end (spline) or not (circle/ellipse); dropping a duplicate end keeps `closed`
        // consistent.
        let mut pts = px;
        if closed && pts.len() > 2 {
            let a = pts[0];
            let b = pts[pts.len() - 1];
            if (a.x - b.x).hypot(a.y - b.y) < 1e-9 {
                pts.pop();
            }
        }
        self.stroke_polyline(&pts, closed, width_px, ink, anti_alias);
        Ok(())
    }

    /// Deterministic speckle: each pixel is replaced by a pseudo-random grey with
    /// probability `(density / 255) * 0.03` (SplitMix64 stream, fixed seed).
    pub fn speckle(&mut self, density: u8) {
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || -> u64 {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let threshold = density as u64 * 118;
        for px in self.luma.iter_mut() {
            let r = next();
            if r % 100_000 < threshold {
                *px = (next() % 256) as u8;
            }
        }
    }

    /// Encode the canvas as an 8-bit grayscale PNG. Deterministic.
    pub fn to_png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
            enc.set_color(png::ColorType::Grayscale);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().expect("png header");
            writer.write_image_data(&self.luma).expect("png data");
        }
        out
    }
}

impl Curve {
    /// Convenience for tests: draw this curve on a canvas using `calib`. Panics only if the
    /// fixture cannot be flattened at 20 µm within the chord budget (test fixtures are
    /// small by construction); use [`Canvas::stroke_curve`] to handle the error instead.
    pub fn draw_on(
        &self,
        canvas: &mut Canvas,
        calib: &Calibration,
        width_px: f64,
        ink: u8,
        anti_alias: bool,
    ) {
        canvas
            .stroke_curve(self, calib, width_px, ink, anti_alias, 20.0)
            .expect("synthetic fixture flattens at 20 um");
    }
}
