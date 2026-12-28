//! Chrome text metrics and the 2D UI vertex batch.
//!
//! `text.rect_px` in the layout JSON becomes the **measured rendered box** at
//! the capture DPR: real Segoe UI advance widths and glyph ink bounds from
//! fontdue, accumulated at device-pixel size (`font_px * dpr`), then converted
//! back to logical px. The same placed glyph bitmaps are packed into one R8
//! coverage atlas and drawn by the 2D pipeline — one measurement, one paint.

use bytemuck::{Pod, Zeroable};
use fontdue::{Font, FontSettings};
use serde_json::Value;
use std::collections::HashMap;

pub const ATLAS_W: u32 = 2048;
pub const ATLAS_H: u32 = 2048;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct UiVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub colour: [f32; 4],
}

pub struct Fonts {
    pub regular: Font,
    pub semibold: Font,
    pub bold: Font,
    pub note: String,
}

impl Fonts {
    pub fn load() -> Result<Fonts, String> {
        let dir = std::env::var("SCARPA_VIEWER_FONT_DIR").unwrap_or_else(|_| "C:\\Windows\\Fonts".to_string());
        let read = |name: &str| -> Result<Vec<u8>, String> {
            let p = format!("{dir}\\{name}");
            std::fs::read(&p).map_err(|e| format!("font unavailable: {p} ({e})"))
        };
        let reg = read("segoeui.ttf")?;
        let semi = read("seguisb.ttf").unwrap_or_else(|_| reg.clone());
        let bold = read("segoeuib.ttf").unwrap_or_else(|_| reg.clone());
        let settings = FontSettings { collection_index: 0, scale: 40.0, load_substitutions: true };
        let regular = Font::from_bytes(reg, settings).map_err(|e| format!("font parse segoeui.ttf: {e}"))?;
        let semibold = Font::from_bytes(semi, settings).map_err(|e| format!("font parse seguisb.ttf: {e}"))?;
        let bold = Font::from_bytes(bold, settings).map_err(|e| format!("font parse segoeuib.ttf: {e}"))?;
        Ok(Fonts {
            regular,
            semibold,
            bold,
            note: "fontdue 0.9.5 Segoe UI (segoeui.ttf 400 / seguisb.ttf 600 / segoeuib.ttf 700): measured advance widths and glyph ink boxes at capture DPR, converted to logical px (no kerning)".to_string(),
        })
    }

    fn font_for(&self, weight: u32) -> &Font {
        match weight {
            700 => &self.bold,
            600 => &self.semibold,
            _ => &self.regular,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PlacedGlyph {
    /// Device-pixel top-left of the glyph bitmap and its size.
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// Atlas source key: (weight index, px size bits, char).
    pub key: (u8, u32, char),
    pub colour: [u8; 4],
}

#[derive(Clone, Debug)]
pub struct TextLayout {
    pub id: String,
    pub text: String,
    pub rect: [f64; 4],
    pub font_px: f64,
    pub weight: u32,
    pub colour: [u8; 4],
    pub glyphs: Vec<PlacedGlyph>,
}

pub fn parse_hex_colour(s: &str) -> [u8; 4] {
    let t = s.trim_start_matches('#');
    if t.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (u8::from_str_radix(&t[0..2], 16), u8::from_str_radix(&t[2..4], 16), u8::from_str_radix(&t[4..6], 16)) {
            return [r, g, b, 255];
        }
    }
    [0, 0, 0, 255]
}

fn weight_index(weight: u32) -> u8 {
    match weight {
        700 => 2,
        600 => 1,
        _ => 0,
    }
}

/// Measure one text run and place its glyph quads at device-pixel positions.
/// `anchor_x_dev` and `em_y_logical` come from the Blood layout; alignment
/// rules follow that layout: `top.register` lines are right-aligned to the
/// top-strip right margin, the legend toggle label is centred on its hit
/// target, everything else is left-aligned.
fn measure_run(fonts: &Fonts, id: &str, text: &str, rect: [f64; 4], font_px: f64, weight: u32, colour: [u8; 4], dpr: f64, p16: f64, window_w: f64, hit_rects: &HashMap<String, [f64; 4]>) -> (TextLayout, f64, f64) {
    let font = fonts.font_for(weight);
    let px = (font_px * dpr) as f32;
    let hlm = font.horizontal_line_metrics(px);
    let ascent = hlm.map(|m| m.ascent as f64).unwrap_or(0.9 * px as f64);
    let chars: Vec<char> = text.chars().collect();
    // Total advance width (sum of real advances, no kerning).
    let mut advance_total = 0.0f64;
    let mut adv: Vec<(char, f32, f32)> = Vec::with_capacity(chars.len());
    for &c in &chars {
        let m = font.metrics(c, px);
        adv.push((c, m.advance_width, 0.0));
        advance_total += m.advance_width as f64;
    }
    let mut left_dev = rect[0] * dpr;
    if id.starts_with("top.register") && rect[0] > p16 + 0.5 {
        // right-aligned to the top-strip right margin (Blood: x = w - p16 - line_w)
        left_dev = (window_w - p16) * dpr - advance_total;
    } else if id == "legend.toggle" {
        if let Some(hr) = hit_rects.get("legend-toggle") {
            left_dev = (hr[0] + hr[2] * 0.5) * dpr - advance_total * 0.5;
        }
    }
    let baseline_dev = (rect[1] * dpr + ascent).round();
    let mut pen = left_dev;
    let mut glyphs: Vec<PlacedGlyph> = Vec::new();
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (c, _advw, _) in &adv {
        let m = font.metrics(*c, px);
        let gx = pen.round() as i32 + m.xmin;
        let gy = baseline_dev as i32 - (m.ymin + m.height as i32);
        if m.advance_width > 0.0 || *c == ' ' {
            // keep the pen moving on spaces; only ink-bearing glyphs are drawn
        }
        if m.width > 0 && m.height > 0 {
            glyphs.push(PlacedGlyph { x: gx, y: gy, w: m.width as u32, h: m.height as u32, key: (weight_index(weight), px.to_bits(), *c), colour });
            min_x = min_x.min(gx as f64);
            max_x = max_x.max((gx + m.width as i32) as f64);
            min_y = min_y.min(gy as f64);
            max_y = max_y.max((gy + m.height as i32) as f64);
        }
        pen += m.advance_width as f64;
    }
    let measured = if glyphs.is_empty() {
        [rect[0], rect[1], advance_total / dpr, 0.0]
    } else {
        [min_x / dpr, min_y / dpr, (max_x - min_x) / dpr, (max_y - min_y) / dpr]
    };
    (TextLayout { id: id.to_string(), text: text.to_string(), rect: measured, font_px, weight, colour, glyphs }, left_dev, advance_total)
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

pub struct MeasuredLayout {
    pub logical: [u32; 2],
    pub dpr: u32,
    pub viewport: [f64; 4],
    pub texts: Vec<TextLayout>,
    pub json: Value,
    pub ui_scale: f64,
}

/// Re-measure every text run of the Blood layout JSON with the real font and
/// return the layout document with measured `rect_px` (and the placed glyphs).
pub fn measure_layout(layout: &Value, fonts: &Fonts, dpr: u32, window: [u32; 2], ui_scale: f64) -> Result<MeasuredLayout, String> {
    let mut out = layout.clone();
    let regions = out.get("regions").and_then(|r| r.as_array()).cloned().unwrap_or_default();
    let mut viewport = [0.0f64; 4];
    let mut hit_rects: HashMap<String, [f64; 4]> = HashMap::new();
    for r in &regions {
        let id = r.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let rect = rect_of(r.get("rect_px"));
        if id == "viewport" {
            viewport = rect;
        }
    }
    if let Some(hits) = out.get("hit_targets").and_then(|v| v.as_array()) {
        for h in hits {
            let id = h.get("id").and_then(|v| v.as_str()).unwrap_or("");
            hit_rects.insert(id.to_string(), rect_of(h.get("rect_px")));
        }
    }
    let dprf = dpr as f64;
    let p16 = (16.0 * ui_scale / 8.0).round() * 8.0;
    let w = window[0] as f64;
    let texts_arr = out.get_mut("texts").and_then(|v| v.as_array_mut()).ok_or("layout JSON has no texts array")?;
    let mut texts: Vec<TextLayout> = Vec::with_capacity(texts_arr.len());
    for t in texts_arr.iter_mut() {
        let id = t.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let body = t.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let rect = rect_of(t.get("rect_px"));
        let font_px = t.get("font_px").and_then(|v| v.as_f64()).unwrap_or(12.0);
        let weight = t.get("weight").and_then(|v| v.as_u64()).unwrap_or(400) as u32;
        let colour = parse_hex_colour(t.get("colour").and_then(|v| v.as_str()).unwrap_or("#000000"));
        let (tl, _, _) = measure_run(fonts, &id, &body, rect, font_px, weight, colour, dprf, p16, w, &hit_rects);
        if let Some(obj) = t.as_object_mut() {
            obj.insert(
                "rect_px".to_string(),
                serde_json::json!([round3(tl.rect[0]), round3(tl.rect[1]), round3(tl.rect[2]), round3(tl.rect[3])]),
            );
        }
        texts.push(tl);
    }
    if let Some(obj) = out.as_object_mut() {
        obj.insert("text_metrics".to_string(), Value::String(fonts.note.clone()));
    }
    Ok(MeasuredLayout { logical: window, dpr, viewport, texts, json: out, ui_scale })
}

fn rect_of(v: Option<&Value>) -> [f64; 4] {
    match v.and_then(|x| x.as_array()) {
        Some(a) if a.len() == 4 => [
            a[0].as_f64().unwrap_or(0.0),
            a[1].as_f64().unwrap_or(0.0),
            a[2].as_f64().unwrap_or(0.0),
            a[3].as_f64().unwrap_or(0.0),
        ],
        _ => [0.0; 4],
    }
}

/// Glyph coverage atlas: one 2048x2048 R8 texture (texel 0,0 white), shelf
/// packed in deterministic run order.
pub struct GlyphAtlas {
    pub pixels: Vec<u8>,
    pub rects: HashMap<(u8, u32, char), (u32, u32, u32, u32)>,
}

impl GlyphAtlas {
    pub fn build(fonts: &Fonts, texts: &[TextLayout]) -> Result<GlyphAtlas, String> {
        let mut pixels = vec![0u8; (ATLAS_W * ATLAS_H) as usize];
        pixels[0] = 255; // white texel at (0,0) for solid fills
        let mut rects: HashMap<(u8, u32, char), (u32, u32, u32, u32)> = HashMap::new();
        let mut x = 1u32;
        let mut y = 0u32;
        let mut shelf_h = 0u32;
        for t in texts {
            for g in &t.glyphs {
                if rects.contains_key(&g.key) {
                    continue;
                }
                let wi = g.key.0;
                let px = f32::from_bits(g.key.1);
                let ch = g.key.2;
                let font = match wi {
                    2 => &fonts.bold,
                    1 => &fonts.semibold,
                    _ => &fonts.regular,
                };
                let (m, bitmap) = font.rasterize(ch, px);
                let w = m.width as u32;
                let h = m.height as u32;
                if w == 0 || h == 0 {
                    rects.insert(g.key, (0, 0, 0, 0));
                    continue;
                }
                if x + w + 1 > ATLAS_W {
                    x = 1;
                    y += shelf_h + 1;
                    shelf_h = 0;
                }
                if y + h + 1 > ATLAS_H {
                    return Err("glyph atlas overflow".to_string());
                }
                for row in 0..h {
                    let dst = ((y + row) * ATLAS_W + x) as usize;
                    let src = (row * w) as usize;
                    pixels[dst..dst + w as usize].copy_from_slice(&bitmap[src..src + w as usize]);
                }
                rects.insert(g.key, (x, y, w, h));
                x += w + 1;
                shelf_h = shelf_h.max(h);
            }
        }
        Ok(GlyphAtlas { pixels, rects })
    }

    pub fn uv(&self, r: (u32, u32, u32, u32)) -> [f32; 4] {
        let aw = ATLAS_W as f32;
        let ah = ATLAS_H as f32;
        [r.0 as f32 / aw, r.1 as f32 / ah, (r.0 + r.2) as f32 / aw, (r.1 + r.3) as f32 / ah]
    }
}

/// 2D UI vertex batch in physical pixels (top-left origin).
#[derive(Default)]
pub struct UiBatch {
    pub verts: Vec<UiVertex>,
}

impl UiBatch {
    pub fn quad(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], colour: [f32; 4]) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let p = [
            UiVertex { pos: [x, y], uv: [uv[0], uv[1]], colour },
            UiVertex { pos: [x + w, y], uv: [uv[2], uv[1]], colour },
            UiVertex { pos: [x + w, y + h], uv: [uv[2], uv[3]], colour },
            UiVertex { pos: [x, y + h], uv: [uv[0], uv[3]], colour },
        ];
        self.verts.extend_from_slice(&[p[0], p[1], p[2], p[0], p[2], p[3]]);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, colour: [f32; 4]) {
        let white = [0.5 / ATLAS_W as f32, 0.5 / ATLAS_H as f32, 0.5 / ATLAS_W as f32, 0.5 / ATLAS_H as f32];
        self.quad(x, y, w, h, white, colour);
    }

    /// 1-device-pixel (times `thick`) axis-aligned border inside [x,y,w,h].
    pub fn border(&mut self, x: f32, y: f32, w: f32, h: f32, thick: f32, colour: [f32; 4]) {
        let t = thick;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.rect(x, y, w, t, colour);
        self.rect(x, y + h - t, w, t, colour);
        self.rect(x, y + t, t, (h - 2.0 * t).max(0.0), colour);
        self.rect(x + w - t, y + t, t, (h - 2.0 * t).max(0.0), colour);
    }

    /// Vector line segment as a rotated thin quad (device px).
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, colour: [f32; 4]) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.0001 {
            return;
        }
        let nx = -dy / len * width * 0.5;
        let ny = dx / len * width * 0.5;
        let white = [0.5 / ATLAS_W as f32, 0.5 / ATLAS_H as f32];
        let uv = [white[0], white[1], white[0], white[1]];
        let p = [
            UiVertex { pos: [x0 + nx, y0 + ny], uv: [uv[0], uv[1]], colour },
            UiVertex { pos: [x1 + nx, y1 + ny], uv: [uv[0], uv[1]], colour },
            UiVertex { pos: [x1 - nx, y1 - ny], uv: [uv[0], uv[1]], colour },
            UiVertex { pos: [x0 - nx, y0 - ny], uv: [uv[0], uv[1]], colour },
        ];
        self.verts.extend_from_slice(&[p[0], p[1], p[2], p[0], p[2], p[3]]);
    }

    pub fn glyphs(&mut self, atlas: &GlyphAtlas, texts: &[TextLayout]) {
        for t in texts {
            let c = [t.colour[0] as f32 / 255.0, t.colour[1] as f32 / 255.0, t.colour[2] as f32 / 255.0, 1.0];
            for g in &t.glyphs {
                if let Some(r) = atlas.rects.get(&g.key) {
                    if r.2 == 0 || r.3 == 0 {
                        continue;
                    }
                    self.quad(g.x as f32, g.y as f32, r.2 as f32, r.3 as f32, atlas.uv(*r), c);
                }
            }
        }
    }
}

pub fn hex_f32(colour: [u8; 4], alpha: f32) -> [f32; 4] {
    [colour[0] as f32 / 255.0, colour[1] as f32 / 255.0, colour[2] as f32 / 255.0, alpha]
}

