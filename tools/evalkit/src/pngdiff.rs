//! `png-diff` — exact port of `viewer_png_diff(a_path, b_path, tol=2, exclude=None)`
//! and `diff_png_pure(a_path, b_path, out_diff)` from scripts/design-eval.py.
//!
//! Request:
//!   {"a": path, "b": path, "tol": 2 (optional, default 2),
//!    "exclude": [[x0, y0, x1, y1], ...] (optional, device px),
//!    "diff_out": path (optional)}
//! Response:
//!   {"size_mismatch": bool, "size_a": [w, h], "size_b": [w, h],
//!    "changed": n or -1, "total": w*h or -1, "pct": float,
//!    "boxes": [[left, upper, right, lower]] or []}
//!
//! Semantics (mirroring Pillow 12.3.0):
//!   a = Image.open(a).convert('RGB'); b = ...; if sizes differ: changed = -1,
//!   total = -1, pct = 100.0, boxes = [size_a, size_b].
//!   worst = max(|ar-br|, |ag-bg|, |ab-bb|); mask = 255 where worst > tol else 0.
//!   exclude rects are drawn on the mask with PIL
//!   ImageDraw.rectangle([max(0,int(x0)), max(0,int(y0)), min(w-1,int(x1)-1),
//!                        min(h-1,int(y1)-1)], fill=0)
//!   which fills the inclusive rect clipped to the image and raises ValueError
//!   when x1 < x0 or y1 < y0 after that clamping (Pillow 12.3.0 rejects an
//!   inverted rectangle). evalkit reports that case as an error (non-zero
//!   exit), exactly as the Python harness would fail.
//!   changed = number of 255 pixels in the painted mask;
//!   boxes = [mask.getbbox()] if any non-zero pixel else [].

use serde_json::{json, Value};

use crate::jsonutil::{opt_f64, opt_rects, req_str};
use crate::pngimg::{decode_rgb, save_l8};

pub fn run(req: &Value) -> Result<Value, String> {
    let a_path = req_str(req, "a")?;
    let b_path = req_str(req, "b")?;
    let tol = opt_f64(req, "tol", 2.0)?;
    let exclude = opt_rects(req, "exclude")?;
    let diff_out = match req.get("diff_out") {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    };

    let a = decode_rgb(a_path)?;
    let b = decode_rgb(b_path)?;
    if a.w != b.w || a.h != b.h {
        return Ok(json!({
            "size_mismatch": true,
            "size_a": [a.w, a.h],
            "size_b": [b.w, b.h],
            "changed": -1,
            "total": -1,
            "pct": 100.0,
            "boxes": [[a.w, a.h], [b.w, b.h]],
        }));
    }

    let w = a.w as usize;
    let h = a.h as usize;
    let total = w * h;
    let mut mask = vec![0u8; total];
    let mut changed: u64 = 0;
    let a_data = &a.data;
    let b_data = &b.data;
    for i in 0..total {
        let d0 = (a_data[i * 3] as i32 - b_data[i * 3] as i32).abs();
        let d1 = (a_data[i * 3 + 1] as i32 - b_data[i * 3 + 1] as i32).abs();
        let d2 = (a_data[i * 3 + 2] as i32 - b_data[i * 3 + 2] as i32).abs();
        let worst = d0.max(d1).max(d2);
        if (worst as f64) > tol {
            mask[i] = 255;
            changed += 1;
        }
    }

    // Exclude rects: PIL ImageDraw.rectangle with the clamped coordinates the
    // Python harness passes, fill=0.
    for r in &exclude {
        let lx0 = (r[0] as i128).max(0);
        let ly0 = (r[1] as i128).max(0);
        let lx1 = (w as i128 - 1).min(r[2] as i128 - 1);
        let ly1 = (h as i128 - 1).min(r[3] as i128 - 1);
        if lx1 < lx0 {
            return Err(format!(
                "exclude rect {:?}: Pillow ImageDraw.rectangle raises ValueError: x1 must be greater than or equal to x0 (after clamping: [{}, {}, {}, {}])",
                r, lx0, ly0, lx1, ly1
            ));
        }
        if ly1 < ly0 {
            return Err(format!(
                "exclude rect {:?}: Pillow ImageDraw.rectangle raises ValueError: y1 must be greater than or equal to y0 (after clamping: [{}, {}, {}, {}])",
                r, lx0, ly0, lx1, ly1
            ));
        }
        // Valid inclusive rect, both ends inside the image after clipping.
        let (x0, x1) = (lx0 as usize, lx1 as usize);
        let (y0, y1) = (ly0 as usize, ly1 as usize);
        for y in y0..=y1 {
            let row = &mut mask[y * w..(y + 1) * w];
            for slot in &mut row[x0..=x1] {
                if *slot != 0 {
                    *slot = 0;
                    changed -= 1;
                }
            }
        }
    }

    let boxes: Value = if changed > 0 {
        let mut left = w;
        let mut upper = h;
        let mut right = 0usize;
        let mut lower = 0usize;
        for y in 0..h {
            let row = &mask[y * w..(y + 1) * w];
            if let Some(first) = row.iter().position(|&v| v != 0) {
                let last = row.iter().rposition(|&v| v != 0).unwrap();
                if first < left {
                    left = first;
                }
                if last + 1 > right {
                    right = last + 1;
                }
                if y < upper {
                    upper = y;
                }
                if y + 1 > lower {
                    lower = y + 1;
                }
            }
        }
        json!([[left, upper, right, lower]])
    } else {
        json!([])
    };

    if changed > 0 {
        if let Some(out_path) = &diff_out {
            save_l8(out_path, a.w, a.h, &mask)?;
        }
    }

    let pct = 100.0 * (changed as f64) / (total as f64);
    Ok(json!({
        "size_mismatch": false,
        "size_a": [a.w, a.h],
        "size_b": [b.w, b.h],
        "changed": changed,
        "total": total,
        "pct": pct,
        "boxes": boxes,
    }))
}
