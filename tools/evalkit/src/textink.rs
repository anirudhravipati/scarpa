//! `text-ink` — exact port of the `text_ink_problems` pixel counting in
//! scripts/design-eval.py (P10-01).
//!
//! Request:
//!   {"png": path,
//!    "items": [{"id": str, "x0": int, "y0": int, "x1": int, "y1": int,
//!               "bg": [r, g, b], "col": [r, g, b]}, ...]}
//! where the caller has already computed the crop box exactly as Python:
//!   x0 = max(0, floor(rect_px[0]*dpr) - 1); y0 = max(0, floor(rect_px[1]*dpr) - 1)
//!   x1 = min(W, ceil((rect_px[0]+rect_px[2])*dpr) + 1); y1 = min(H, ...)
//! and only includes text runs with non-blank text and rect w, h >= 0.5.
//! Response:
//!   {"ink": {id: n}}
//! For each item, ink = count of pixels in the box with
//!   max|px - bg| > 16 and max|px - col| > 16.
//! A box with x1 <= x0 or y1 <= y0 has ink 0 (Python skips the crop). Pixels of
//! a box that extends outside the image are black (0, 0, 0), matching Pillow's
//! Image.crop padding (the harness never passes such a box).

use serde_json::{json, Map, Value};

use crate::jsonutil::{diff_rgb, req_i64, req_rgb, req_str};
use crate::pngimg::decode_rgb;

pub fn run(req: &Value) -> Result<Value, String> {
    let png_path = req_str(req, "png")?;
    let items_val = req
        .get("items")
        .ok_or_else(|| "missing required field 'items'".to_string())?;
    let items = items_val
        .as_array()
        .ok_or_else(|| format!("field 'items' must be an array, got {}", items_val))?;

    let img = decode_rgb(png_path)?;
    let iw = img.w as i64;
    let ih = img.h as i64;

    let mut ink_map: Map<String, Value> = Map::new();
    for (idx, item) in items.iter().enumerate() {
        let id = item
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("items[{}]: missing string field 'id'", idx))?
            .to_string();
        let x0 = req_i64(item, "x0").map_err(|e| format!("items[{}] ({}): {}", idx, id, e))?;
        let y0 = req_i64(item, "y0").map_err(|e| format!("items[{}] ({}): {}", idx, id, e))?;
        let x1 = req_i64(item, "x1").map_err(|e| format!("items[{}] ({}): {}", idx, id, e))?;
        let y1 = req_i64(item, "y1").map_err(|e| format!("items[{}] ({}): {}", idx, id, e))?;
        let bg = req_rgb(item, "bg").map_err(|e| format!("items[{}] ({}): {}", idx, id, e))?;
        let col = req_rgb(item, "col").map_err(|e| format!("items[{}] ({}): {}", idx, id, e))?;

        let mut ink: u64 = 0;
        if x1 > x0 && y1 > y0 {
            for y in y0..y1 {
                for x in x0..x1 {
                    let px = if x >= 0 && x < iw && y >= 0 && y < ih {
                        img.px(x as u32, y as u32)
                    } else {
                        [0u8, 0, 0]
                    };
                    if diff_rgb(px, bg) > 16 && diff_rgb(px, col) > 16 {
                        ink += 1;
                    }
                }
            }
        }
        ink_map.insert(id, json!(ink));
    }

    Ok(json!({ "ink": ink_map }))
}
