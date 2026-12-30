//! `palette-counts` — exact port of the P10-04 palette interior pixel loop of
//! scripts/design-eval.py.
//!
//! Request:
//!   {"png": path,
//!    "viewport": [vx0, vy0, vx1, vy1] (device px ints),
//!    "exclusions": [[x0, y0, x1, y1], ...] (device-px rects; the Python
//!                  computes ex = [(floor((vp+x)*dpr)-1, floor((vp+y)*dpr)-1,
//!                  ceil((vp+x+w)*dpr)+1, ceil((vp+y+h)*dpr)+1) for each chrome
//!                  overlay (x, y, w, h) relative to the viewport]),
//!    "materials": [[id, r, g, b], ...]}
//! Response:
//!   {"counts": {id: n}}
//!
//! Python shape:
//!   crop = im.crop((vx0, vy0, vx1, vy1))
//!   draw = ImageDraw.Draw(crop)
//!   for (x0, y0, x1, y1) in exclusions:
//!       draw.rectangle([max(0, x0 - vx0), max(0, y0 - vy0),
//!                       min(crop_w - 1, x1 - 1 - vx0),
//!                       min(crop_h - 1, y1 - 1 - vy0)], fill=(255, 0, 255))
//!   counts = {m: 0 for m in mats}
//!   for (n, c) in crop.getcolors(1 << 24):
//!       for m, want in want_by_mat.items():
//!           if |c0-w0| <= 2 and |c1-w1| <= 2 and |c2-w2| <= 2: counts[m] += n
//!
//! Notes on exactness (Pillow 12.3.0):
//! - PIL crop pads pixels outside the image with (0, 0, 0); same here.
//! - An exclusion rectangle that is inverted after the crop-relative clamping
//!   (x1 < x0 or y1 < y0) makes Pillow's ImageDraw.rectangle raise ValueError;
//!   evalkit returns that as an error (non-zero exit), like Python would fail.
//! - A colour equal to the painted magenta (255, 0, 255), or within +/-2 of it,
//!   matches any material whose rgb is within +/-2 of it — the painted pixels
//!   are counted like any other crop pixel (getcolors sees the painted crop).
//! - Duplicate material ids: `want_by_mat` (a dict) keeps the last rgb and the
//!   key order of first insertion; `counts` has one key per id.

use serde_json::{json, Map, Value};

use crate::jsonutil::{as_rgb, opt_rects, req_rect, req_str};
use crate::pngimg::decode_rgb;

pub fn run(req: &Value) -> Result<Value, String> {
    let png_path = req_str(req, "png")?;
    let viewport = req_rect(req, "viewport")?;
    let exclusions = opt_rects(req, "exclusions")?;

    let materials_val = req
        .get("materials")
        .ok_or_else(|| "missing required field 'materials'".to_string())?;
    let materials = materials_val
        .as_array()
        .ok_or_else(|| format!("field 'materials' must be an array, got {}", materials_val))?;

    // want_by_mat: Python dict keyed by material id -> last rgb wins, order of
    // first insertion preserved.
    let mut wants: Vec<(String, [u8; 3])> = Vec::new();
    for (i, m) in materials.iter().enumerate() {
        let entry = m
            .as_array()
            .ok_or_else(|| format!("materials[{}] must be [id, r, g, b], got {}", i, m))?;
        if entry.len() != 4 {
            return Err(format!(
                "materials[{}] must have 4 entries [id, r, g, b], got {}",
                i,
                entry.len()
            ));
        }
        let id = entry[0]
            .as_str()
            .ok_or_else(|| format!("materials[{}][0] must be a string id, got {}", i, entry[0]))?
            .to_string();
        let rgb_val = Value::Array(entry[1..4].to_vec());
        let rgb = as_rgb(&rgb_val, &format!("materials[{}] rgb", i))?;
        if let Some(pos) = wants.iter().position(|(existing, _)| *existing == id) {
            wants[pos].1 = rgb;
        } else {
            wants.push((id, rgb));
        }
    }

    let img = decode_rgb(png_path)?;
    let vx0 = viewport[0];
    let vy0 = viewport[1];
    let crop_w_i = viewport[2] as i128 - viewport[0] as i128;
    let crop_h_i = viewport[3] as i128 - viewport[1] as i128;
    if crop_w_i < 0 {
        return Err(format!(
            "viewport {:?}: Pillow Image.crop raises ValueError: Coordinate 'right' is less than 'left'",
            viewport
        ));
    }
    if crop_h_i < 0 {
        return Err(format!(
            "viewport {:?}: Pillow Image.crop raises ValueError: Coordinate 'lower' is less than 'upper'",
            viewport
        ));
    }
    let crop_w = crop_w_i as usize;
    let crop_h = crop_h_i as usize;
    // An empty crop is legal: Pillow's crop.getcolors() returns [] so every
    // count stays 0 (any exclusion rect on an empty crop still raises in
    // ImageDraw.rectangle below, as in Pillow).

    // PIL crop with black padding outside the image.
    let mut crop = vec![0u8; crop_w * crop_h * 3];
    let iw = img.w as i64;
    let ih = img.h as i64;
    for cy in 0..crop_h {
        let sy = vy0 + cy as i64;
        if sy < 0 || sy >= ih {
            continue; // stays (0, 0, 0)
        }
        for cx in 0..crop_w {
            let sx = vx0 + cx as i64;
            if sx < 0 || sx >= iw {
                continue; // stays (0, 0, 0)
            }
            let si = ((sy as usize) * (img.w as usize) + sx as usize) * 3;
            let di = (cy * crop_w + cx) * 3;
            crop[di..di + 3].copy_from_slice(&img.data[si..si + 3]);
        }
    }

    // Paint exclusions magenta with PIL ImageDraw.rectangle semantics on the crop.
    for r in &exclusions {
        let rx0 = 0i128.max(r[0] as i128 - vx0 as i128);
        let ry0 = 0i128.max(r[1] as i128 - vy0 as i128);
        let rx1 = (crop_w as i128 - 1).min(r[2] as i128 - 1 - vx0 as i128);
        let ry1 = (crop_h as i128 - 1).min(r[3] as i128 - 1 - vy0 as i128);
        if rx1 < rx0 {
            return Err(format!(
                "exclusion rect {:?}: Pillow ImageDraw.rectangle raises ValueError: x1 must be greater than or equal to x0 (after crop clamping: [{}, {}, {}, {}])",
                r, rx0, ry0, rx1, ry1
            ));
        }
        if ry1 < ry0 {
            return Err(format!(
                "exclusion rect {:?}: Pillow ImageDraw.rectangle raises ValueError: y1 must be greater than or equal to y0 (after crop clamping: [{}, {}, {}, {}])",
                r, rx0, ry0, rx1, ry1
            ));
        }
        for cy in ry0 as usize..=ry1 as usize {
            for cx in rx0 as usize..=rx1 as usize {
                let di = (cy * crop_w + cx) * 3;
                crop[di] = 255;
                crop[di + 1] = 0;
                crop[di + 2] = 255;
            }
        }
    }

    // Count crop pixels within +/-2 per channel of each material colour.
    let npix = crop_w * crop_h;
    let mut counts: Map<String, Value> = Map::new();
    for (id, want) in &wants {
        let wr = want[0] as i32;
        let wg = want[1] as i32;
        let wb = want[2] as i32;
        let mut n: u64 = 0;
        for i in 0..npix {
            let r = crop[i * 3] as i32;
            let g = crop[i * 3 + 1] as i32;
            let b = crop[i * 3 + 2] as i32;
            if (r - wr).abs() <= 2 && (g - wg).abs() <= 2 && (b - wb).abs() <= 2 {
                n += 1;
            }
        }
        counts.insert(id.clone(), json!(n));
    }

    Ok(json!({ "counts": counts }))
}
