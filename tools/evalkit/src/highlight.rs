//! `highlight-count` — exact port of the P10-05 highlight pixel section of
//! scripts/design-eval.py (the element mask over the S1 pixels and the
//! differing-pixel classification between S1 and S5).
//!
//! Request:
//!   {"a": s1_png, "b": s5_png,
//!    "want": [r, g, b], "edge_ink": [r, g, b],
//!    "viewport": [vx0, vy0, vx1, vy1] (device px ints),
//!    "excluded": [[x0, y0, x1, y1], ...] (device px, half-open
//!                x0 <= xx < x1 and y0 <= yy < y1; the Python's
//!                overlay_rects_phys(s1) + overlay_rects_phys(s5)),
//!    "excluded_rects": optional alias used when "excluded" is absent}
//! Response:
//!   {"mask_px", "differing", "inside_colour_mask_plus1", "outside_mask_plus2",
//!    "inside_share", "size_mismatch"}
//!
//! Python (verbatim shape):
//!   excluded_px(xx, yy): True when not (vx0 <= xx < vx1 and vy0 <= yy < vy1)
//!     or (x0 <= xx < x1 and y0 <= yy < y1) for any excluded rect.
//!   mask over s1 pixels where not excluded_px:
//!     hit = (c == want)
//!     if not hit and max|want-c| > 2 and denom = sum((want-edge_ink)^2) > 0:
//!       cov = sum((want-c)*(want-edge_ink)) / denom       (f64)
//!       hit if 0.15 <= cov <= 1.04 and for all k
//!         |c_k - (want_k*(1.0-cov) + edge_ink_k*cov)| <= 4
//!   for every pixel where not excluded_px and pa != pb (RGB tuple):
//!     differing += 1
//!     if near_mask(xx, yy, 1): inside += 1
//!     elif not near_mask(xx, yy, 2): outside += 1
//!   inside_share = 100.0 * inside / differing if differing else 0.0
//! If the two PNGs have different sizes the Python block is skipped and the
//! highlight record keeps its zero defaults; evalkit returns zeros with
//! "size_mismatch": true so the caller can do the same.

use serde_json::{json, Value};

use crate::jsonutil::{opt_rects, req_rect, req_rgb, req_str};
use crate::pngimg::decode_rgb;

#[inline]
fn excluded_at(xx: i64, yy: i64, rects: &[[i64; 4]]) -> bool {
    for r in rects {
        if r[0] <= xx && xx < r[2] && r[1] <= yy && yy < r[3] {
            return true;
        }
    }
    false
}

#[inline]
fn near_mask(mask: &[u8], w: usize, h: usize, xx: i64, yy: i64, radius: i64) -> bool {
    for dy in -radius..=radius {
        let ny = yy + dy;
        if ny < 0 || ny >= h as i64 {
            continue;
        }
        for dx in -radius..=radius {
            let nx = xx + dx;
            if nx < 0 || nx >= w as i64 {
                continue;
            }
            if mask[ny as usize * w + nx as usize] != 0 {
                return true;
            }
        }
    }
    false
}

pub fn run(req: &Value) -> Result<Value, String> {
    let a_path = req_str(req, "a")?;
    let b_path = req_str(req, "b")?;
    let want = req_rgb(req, "want")?;
    let edge_ink = req_rgb(req, "edge_ink")?;
    let viewport = req_rect(req, "viewport")?;
    let excluded: Vec<[i64; 4]> = if req.get("excluded").map(|v| !v.is_null()).unwrap_or(false) {
        opt_rects(req, "excluded")?
    } else {
        opt_rects(req, "excluded_rects")?
    };

    let a = decode_rgb(a_path)?;
    let b = decode_rgb(b_path)?;
    if a.w != b.w || a.h != b.h {
        return Ok(json!({
            "mask_px": 0,
            "differing": 0,
            "inside_colour_mask_plus1": 0,
            "outside_mask_plus2": 0,
            "inside_share": 0.0,
            "size_mismatch": true,
        }));
    }

    let w = a.w as usize;
    let h = a.h as usize;

    // Edge-blend constants (Python ints, exact in i64).
    let span: [i64; 3] = [
        want[0] as i64 - edge_ink[0] as i64,
        want[1] as i64 - edge_ink[1] as i64,
        want[2] as i64 - edge_ink[2] as i64,
    ];
    let denom: i64 = span[0] * span[0] + span[1] * span[1] + span[2] * span[2];

    let mut mask = vec![0u8; w * h];
    let mut mask_px: u64 = 0;

    let x_lo = viewport[0].max(0).min(w as i64) as usize;
    let x_hi = viewport[2].max(0).min(w as i64) as usize;
    let y_lo = viewport[1].max(0).min(h as i64) as usize;
    let y_hi = viewport[3].max(0).min(h as i64) as usize;

    // Mask loop: rows/cols outside the viewport are excluded_px == True, so
    // only the clipped viewport rectangle can contain mask pixels.
    for yy in y_lo..y_hi {
        for xx in x_lo..x_hi {
            if excluded_at(xx as i64, yy as i64, &excluded) {
                continue;
            }
            let c = a.px(xx as u32, yy as u32);
            let mut hit = c == want;
            if !hit {
                let d = crate::jsonutil::diff_rgb(c, want);
                if d > 2 && denom > 0 {
                    let num = (want[0] as i64 - c[0] as i64) * span[0]
                        + (want[1] as i64 - c[1] as i64) * span[1]
                        + (want[2] as i64 - c[2] as i64) * span[2];
                    let cov = num as f64 / denom as f64;
                    if (0.15..=1.04).contains(&cov) {
                        let mut ok = true;
                        for k in 0..3 {
                            let expect = (want[k] as f64) * (1.0 - cov) + (edge_ink[k] as f64) * cov;
                            if ((c[k] as f64) - expect).abs() > 4.0 {
                                ok = false;
                                break;
                            }
                        }
                        if ok {
                            hit = true;
                        }
                    }
                }
            }
            if hit {
                mask[yy * w + xx] = 1;
                mask_px += 1;
            }
        }
    }

    // Differing-pixel classification.
    let mut diff_count: u64 = 0;
    let mut inside: u64 = 0;
    let mut outside: u64 = 0;
    let a_data = &a.data;
    let b_data = &b.data;
    for yy in y_lo..y_hi {
        for xx in x_lo..x_hi {
            if excluded_at(xx as i64, yy as i64, &excluded) {
                continue;
            }
            let i = (yy * w + xx) * 3;
            if a_data[i] != b_data[i] || a_data[i + 1] != b_data[i + 1] || a_data[i + 2] != b_data[i + 2] {
                diff_count += 1;
                if near_mask(&mask, w, h, xx as i64, yy as i64, 1) {
                    inside += 1;
                } else if !near_mask(&mask, w, h, xx as i64, yy as i64, 2) {
                    outside += 1;
                }
            }
        }
    }

    let inside_share = if diff_count != 0 {
        100.0 * (inside as f64) / (diff_count as f64)
    } else {
        0.0
    };

    Ok(json!({
        "mask_px": mask_px,
        "differing": diff_count,
        "inside_colour_mask_plus1": inside,
        "outside_mask_plus2": outside,
        "inside_share": inside_share,
        "size_mismatch": false,
    }))
}
