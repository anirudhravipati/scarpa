//! Calibration between image pixels and paper micrometres.
//!
//! Paper frame: origin bottom-left, +X right, +Y up, units µm. Image frame: +X right, +Y
//! down, pixel `(col, row)` centre at `(col + 0.5, row + 0.5)`.
//!
//! * `pixel`: uniform scale `px_per_mm` and `origin_px` = the pixel position of paper
//!   `(0, 0)`; image Y is flipped relative to paper Y.
//! * `paper_rect`: an axis-aligned rectilinear map from pixel rect `px` to paper rect
//!   `paper_um`. The pixel rect's top-left corner maps to the paper rect's top-left corner
//!   `(x0, y1)` (image top = paper top). Rotation and perspective are **not** modelled; the
//!   note says so.

use serde_json::Value;

use crate::geom::Pt;

#[derive(Clone, Debug)]
pub enum Calibration {
    Pixel {
        px_per_mm: f64,
        origin_px: [f64; 2],
    },
    PaperRect {
        px: [f64; 4],
        paper_um: [f64; 4],
    },
}

impl Calibration {
    /// Parse the `calibration` object. Missing/`null` returns the typed
    /// `calibration required` error.
    pub fn from_json(v: Option<&Value>) -> Result<Calibration, String> {
        let Some(v) = v else {
            return Err("calibration required: spec has no calibration object".to_string());
        };
        if v.is_null() {
            return Err("calibration required: spec calibration is null".to_string());
        }
        let obj = v
            .as_object()
            .ok_or_else(|| "calibration must be an object".to_string())?;
        let kind = obj
            .get("kind")
            .and_then(|k| k.as_str())
            .ok_or_else(|| {
                "calibration required: calibration.kind is missing (expected \"pixel\" or \"paper_rect\")"
                    .to_string()
            })?;
        match kind {
            "pixel" => {
                let ppm = num(obj.get("px_per_mm"), "calibration.px_per_mm")?;
                let origin = point(obj.get("origin_px"), "calibration.origin_px")?;
                if !(ppm.is_finite() && ppm > 0.0) {
                    return Err("calibration.px_per_mm must be a positive finite number".to_string());
                }
                if ppm < 1e-4 || ppm > 1e6 {
                    return Err(format!("calibration.px_per_mm {ppm} is outside the supported range"));
                }
                Ok(Calibration::Pixel {
                    px_per_mm: ppm,
                    origin_px: [origin.x, origin.y],
                })
            }
            "paper_rect" => {
                let px = rect(obj.get("px"), "calibration.px")?;
                let paper = rect(obj.get("paper_um"), "calibration.paper_um")?;
                if !(px[0] < px[2] && px[1] < px[3]) {
                    return Err("calibration.px must satisfy x0 < x1 and y0 < y1".to_string());
                }
                if !(paper[0] < paper[2] && paper[1] < paper[3]) {
                    return Err("calibration.paper_um must satisfy x0 < x1 and y0 < y1".to_string());
                }
                Ok(Calibration::PaperRect {
                    px,
                    paper_um: paper,
                })
            }
            other => Err(format!(
                "calibration.kind {other:?} is not supported (expected \"pixel\" or \"paper_rect\")"
            )),
        }
    }

    /// Pixel (image coords, +Y down) → paper µm (+Y up).
    pub fn px_to_paper(&self, p: Pt) -> Pt {
        match self {
            Calibration::Pixel {
                px_per_mm,
                origin_px,
            } => {
                let k = 1000.0 / px_per_mm;
                Pt::new((p.x - origin_px[0]) * k, (origin_px[1] - p.y) * k)
            }
            Calibration::PaperRect { px, paper_um } => {
                let sx = (paper_um[2] - paper_um[0]) / (px[2] - px[0]);
                let sy = (paper_um[3] - paper_um[1]) / (px[3] - px[1]);
                Pt::new(
                    paper_um[0] + (p.x - px[0]) * sx,
                    paper_um[3] - (p.y - px[1]) * sy,
                )
            }
        }
    }

    /// Paper µm → pixel (image coords, +Y down).
    pub fn paper_to_px(&self, p: Pt) -> Pt {
        match self {
            Calibration::Pixel {
                px_per_mm,
                origin_px,
            } => {
                let k = px_per_mm / 1000.0;
                Pt::new(origin_px[0] + p.x * k, origin_px[1] - p.y * k)
            }
            Calibration::PaperRect { px, paper_um } => {
                let sx = (paper_um[2] - paper_um[0]) / (px[2] - px[0]);
                let sy = (paper_um[3] - paper_um[1]) / (px[3] - px[1]);
                Pt::new(
                    px[0] + (p.x - paper_um[0]) / sx,
                    px[1] + (paper_um[3] - p.y) / sy,
                )
            }
        }
    }

    /// Nominal paper µm per pixel (mean of the two axis scales for `paper_rect`).
    pub fn nominal_um_per_px(&self) -> f64 {
        match self {
            Calibration::Pixel { px_per_mm, .. } => 1000.0 / px_per_mm,
            Calibration::PaperRect { px, paper_um } => {
                let sx = (paper_um[2] - paper_um[0]) / (px[2] - px[0]);
                let sy = (paper_um[3] - paper_um[1]) / (px[3] - px[1]);
                0.5 * (sx + sy)
            }
        }
    }

    /// Nominal pixels per paper µm (inverse of [`Calibration::nominal_um_per_px`]).
    pub fn nominal_px_per_um(&self) -> f64 {
        1.0 / self.nominal_um_per_px()
    }

    /// Paper-space length in µm → nominal pixel length.
    pub fn um_to_px(&self, um: f64) -> f64 {
        um * self.nominal_px_per_um()
    }

    /// Human-readable statement of the mapping assumption (goes into result notes).
    pub fn note(&self) -> String {
        match self {
            Calibration::Pixel {
                px_per_mm,
                origin_px,
            } => format!(
                "calibration pixel: uniform scale {} px/mm, origin_px [{}, {}] = paper (0,0) um, image Y flipped (paper +Y up); no rotation or perspective",
                fmt_num(*px_per_mm),
                fmt_num(origin_px[0]),
                fmt_num(origin_px[1])
            ),
            Calibration::PaperRect { px, paper_um } => format!(
                "calibration paper_rect: axis-aligned rectilinear map px [{},{},{},{}] <-> paper_um [{},{},{},{}], pixel rect top-left maps to paper top-left (x0,y1); rotation and perspective are not modelled",
                fmt_num(px[0]),
                fmt_num(px[1]),
                fmt_num(px[2]),
                fmt_num(px[3]),
                fmt_num(paper_um[0]),
                fmt_num(paper_um[1]),
                fmt_num(paper_um[2]),
                fmt_num(paper_um[3])
            ),
        }
    }
}

/// Compact deterministic number formatting for notes.
pub fn fmt_num(x: f64) -> String {
    let r = round6(x);
    if r == r.trunc() && r.abs() < 1e15 {
        format!("{}", r as i64)
    } else {
        let s = format!("{r:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

pub fn num(v: Option<&Value>, what: &str) -> Result<f64, String> {
    let v = v.ok_or_else(|| format!("missing {what}"))?;
    let x = v
        .as_f64()
        .ok_or_else(|| format!("{what} must be a number"))?;
    if !x.is_finite() {
        return Err(format!("{what} must be finite"));
    }
    Ok(x)
}

pub fn point(v: Option<&Value>, what: &str) -> Result<Pt, String> {
    let v = v.ok_or_else(|| format!("missing {what}"))?;
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{what} must be a [x, y] array"))?;
    if arr.len() != 2 {
        return Err(format!("{what} must have exactly 2 numbers"));
    }
    let x = num(Some(&arr[0]), &format!("{what}[0]"))?;
    let y = num(Some(&arr[1]), &format!("{what}[1]"))?;
    Ok(Pt::new(x, y))
}

pub fn rect(v: Option<&Value>, what: &str) -> Result<[f64; 4], String> {
    let v = v.ok_or_else(|| format!("missing {what}"))?;
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{what} must be a [x0, y0, x1, y1] array"))?;
    if arr.len() != 4 {
        return Err(format!("{what} must have exactly 4 numbers"));
    }
    let mut out = [0.0; 4];
    for i in 0..4 {
        out[i] = num(Some(&arr[i]), &format!("{what}[{i}]"))?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }

    #[test]
    fn pixel_roundtrip() {
        let c = Calibration::Pixel {
            px_per_mm: 4.0,
            origin_px: [10.0, 300.0],
        };
        let px = Pt::new(50.0, 100.0); // 10 mm right, 50 mm up
        let paper = c.px_to_paper(px);
        approx(paper.x, 10_000.0);
        approx(paper.y, 50_000.0);
        let back = c.paper_to_px(paper);
        approx(back.x, px.x);
        approx(back.y, px.y);
        approx(c.nominal_um_per_px(), 250.0);
    }

    #[test]
    fn paper_rect_roundtrip_and_orientation() {
        let c = Calibration::PaperRect {
            px: [0.0, 0.0, 420.0, 297.0],
            paper_um: [0.0, 0.0, 420_000.0, 297_000.0],
        };
        let top_left = c.px_to_paper(Pt::new(0.0, 0.0));
        approx(top_left.x, 0.0);
        approx(top_left.y, 297_000.0);
        let bottom_right = c.px_to_paper(Pt::new(420.0, 297.0));
        approx(bottom_right.x, 420_000.0);
        approx(bottom_right.y, 0.0);
        let p = c.paper_to_px(Pt::new(105_000.0, 148_500.0));
        approx(p.x, 105.0);
        approx(p.y, 148.5);
    }

    #[test]
    fn anisotropic_paper_rect_scales() {
        let c = Calibration::PaperRect {
            px: [0.0, 0.0, 100.0, 100.0],
            paper_um: [0.0, 0.0, 10_000.0, 40_000.0],
        };
        approx(c.nominal_um_per_px(), 250.0); // mean of 100 and 400
        let p = c.px_to_paper(Pt::new(50.0, 50.0));
        approx(p.x, 5_000.0);
        approx(p.y, 20_000.0);
    }

    #[test]
    fn missing_calibration_is_typed_refusal() {
        assert!(Calibration::from_json(None).unwrap_err().contains("calibration required"));
        let v = serde_json::json!({});
        assert!(Calibration::from_json(Some(&v)).unwrap_err().contains("calibration required"));
        let bad = serde_json::json!({"kind": "pixel", "px_per_mm": -1.0, "origin_px": [0, 0]});
        assert!(Calibration::from_json(Some(&bad)).is_err());
    }
}
