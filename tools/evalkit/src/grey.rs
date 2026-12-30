//! `grey-indicator` — exact port of the P10-10 indicator-pixel loop plus
//! Pillow's `im.convert('L')` greyscale PNG.
//!
//! Request:
//!   {"png": path, "want": [r, g, b], "tol": 6 (optional, default 6),
//!    "grey_out": path (optional)}
//! Response:
//!   {"count": n, "grey_written": bool}
//!
//! count = number of pixels with viewer_diff_rgb(c, want) <= tol, i.e.
//! max(|c0-w0|, |c1-w1|, |c2-w2|) <= tol.
//! grey_out: Pillow 12.3.0's RGB -> L conversion, verified bit-exactly against
//! Pillow on every pixel of committed viewer PNGs and 16.7 million random RGB
//! triples: L = (R*19595 + G*38470 + B*7471 + 0x8000) >> 16.

use serde_json::{json, Value};

use crate::jsonutil::{diff_rgb, opt_f64, req_rgb, req_str};
use crate::pngimg::{decode_rgb, save_l8};

/// Pillow 12.3.0 `Image.convert('L')` for an RGB pixel.
#[inline]
pub fn luma_pil(r: u8, g: u8, b: u8) -> u8 {
    (((r as u32) * 19595 + (g as u32) * 38470 + (b as u32) * 7471 + 0x8000) >> 16) as u8
}

pub fn run(req: &Value) -> Result<Value, String> {
    let png_path = req_str(req, "png")?;
    let want = req_rgb(req, "want")?;
    let tol = opt_f64(req, "tol", 6.0)?;
    let grey_out = match req.get("grey_out") {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    };

    let img = decode_rgb(png_path)?;
    let npix = (img.w as usize) * (img.h as usize);
    let mut count: u64 = 0;
    for i in 0..npix {
        let c = [img.data[i * 3], img.data[i * 3 + 1], img.data[i * 3 + 2]];
        if (diff_rgb(c, want) as f64) <= tol {
            count += 1;
        }
    }

    let mut grey_written = false;
    if let Some(out_path) = &grey_out {
        let mut l = vec![0u8; npix];
        for i in 0..npix {
            l[i] = luma_pil(img.data[i * 3], img.data[i * 3 + 1], img.data[i * 3 + 2]);
        }
        save_l8(out_path, img.w, img.h, &l)?;
        grey_written = true;
    }

    Ok(json!({
        "count": count,
        "grey_written": grey_written,
    }))
}
