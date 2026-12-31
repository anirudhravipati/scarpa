//! Custom-painted 2D plan viewport using GPUI's low-level paint API (`Window::paint_path`,
//! `PathBuilder`, `Window::paint_quad` and shaped text), following the validated spike.
//!
//! Every frame draws from the exact exported plan model: layer colour/lineweight/linetype,
//! confirmed ink, PROPOSED purple dashed ghosts, bulged polylines, arcs, circles, ellipses,
//! sampled splines and single-line text; selection tint + outline + grips; hover; marquee;
//! snap markers; polar / tracking guides; draw ghosts; crosshair + pickbox.

use gpui::{
    Bounds, ContentMask, Font, FontWeight, Hsla, LineCap, LineJoin, Path, PathBuilder, PathStyle,
    Pixels, Point, SharedString, StrokeOptions, TextAlign, TextRun, Window, point, px, quad, size,
    transparent_black,
};

use crate::camera::{Camera, ScreenRect};
use crate::drafting::{Guide, PolarGuide, SnapKind, SnapResult};
use crate::model::{
    CURVE_TOL_MAX_MM, CURVE_TOL_MIN_MM, Entity, EntitySpace, EntityState, Layer, PlanModel, Pt,
    Shape, display_grips, entity_aabb, flatten_ellipse_tol, flatten_polyline_tol,
    flatten_spline_tol, text_bbox,
};
use crate::theme::{Theme, hex, hex_a, layer_display_color};

#[derive(Clone, Debug, PartialEq)]
pub struct PreviewStroke {
    pub pts: Vec<Pt>,
    pub closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarqueePaint {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub crossing: bool,
}

pub struct PaintInput<'a> {
    pub model: &'a PlanModel,
    /// Active space: Model tab paints model space; Sheet(i) paints the composed sheet page
    /// (viewports transforming model entities, then paper entities on top).
    pub active_space: EntitySpace,
    pub camera: Camera,
    pub theme: Theme,
    pub selection: &'a [String],
    pub hover: Option<&'a str>,
    pub pointer: Option<(f32, f32)>,
    pub show_grid: bool,
    pub lineweights: bool,
    pub isolate_proposed: bool,
    pub marquee: Option<MarqueePaint>,
    pub snap: Option<&'a SnapResult>,
    pub polar: Option<&'a PolarGuide>,
    pub tracking: &'a [Guide],
    pub preview: &'a [PreviewStroke],
    pub panning: bool,
}

fn sp(p: (f32, f32)) -> Point<Pixels> {
    point(px(p.0), px(p.1))
}

fn visible_world(v: &ScreenRect, cam: &Camera, pad_px: f32) -> (f64, f64, f64, f64) {
    let top_left = cam.screen_to_world(v.x - pad_px, v.y - pad_px, v);
    let bottom_right = cam.screen_to_world(v.x + v.w + pad_px, v.y + v.h + pad_px, v);
    (top_left.x, bottom_right.y, bottom_right.x, top_left.y)
}

fn bar(window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: Hsla) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    window.paint_quad(quad(
        Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
        px(0.),
        color,
        px(0.),
        transparent_black(),
        Default::default(),
    ));
}

fn rect_quad(window: &mut Window, x: f32, y: f32, w: f32, h: f32, fill: Hsla, border: f32, border_color: Hsla) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    window.paint_quad(quad(
        Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
        px(0.),
        fill,
        px(border),
        border_color,
        Default::default(),
    ));
}

pub fn dash_pattern(linetype: &str) -> Option<Vec<f32>> {
    match linetype.trim().to_ascii_lowercase().as_str() {
        "dashed" => Some(vec![8.0, 5.0]),
        "hidden" => Some(vec![4.0, 3.0]),
        "center" => Some(vec![14.0, 3.0, 3.0, 3.0]),
        "dotted" => Some(vec![1.5, 3.5]),
        _ => None,
    }
}

fn layer_of<'a>(model: &'a PlanModel, e: &Entity) -> Option<&'a Layer> {
    model.layer(&e.layer)
}

fn pen_px(layer: Option<&Layer>, lineweights: bool) -> f32 {
    if !lineweights {
        return 1.0;
    }
    let lw = layer.map(|l| l.lineweight_mm).unwrap_or(0.25).clamp(0.08, 2.0) as f32;
    (lw * 5.6).clamp(1.0, 7.0)
}

/// Zoom-aware flattening tolerance: chord sagitta ≤ 0.2 screen px, clamped to 0.002–0.05 mm.
pub fn display_tol(cam: &Camera) -> f64 {
    (0.2 / cam.px_per_mm).clamp(CURVE_TOL_MIN_MM, CURVE_TOL_MAX_MM)
}

#[allow(clippy::too_many_arguments)]
fn build_stroke(
    shape: &Shape,
    cam: &Camera,
    v: &ScreenRect,
    width_px: f32,
    dash: Option<&[f32]>,
) -> Option<Path> {
    let tol = display_tol(cam);
    let options = StrokeOptions {
        line_width: width_px,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        miter_limit: 4.0,
    };
    let mut b = PathBuilder::stroke(px(width_px)).with_style(PathStyle::Stroke(options));
    if let Some(pattern) = dash {
        if pattern.len() >= 2 {
            let px_pattern: Vec<Pixels> = pattern.iter().map(|x| px(*x)).collect();
            b = b.dash_array(&px_pattern);
        }
    }
    match shape {
        Shape::Text { .. } => return None,
        Shape::Line { a, b: end } => {
            b.move_to(sp(cam.world_to_screen(*a, v)));
            b.line_to(sp(cam.world_to_screen(*end, v)));
        }
        Shape::Polyline { pts, bulges_mdeg, closed } => {
            if pts.is_empty() {
                return None;
            }
            let has_bulge = bulges_mdeg.iter().any(|x| *x != 0);
            if has_bulge {
                let flat = flatten_polyline_tol(pts, bulges_mdeg, *closed, tol);
                for (i, w) in flat.iter().enumerate() {
                    let s = sp(cam.world_to_screen(*w, v));
                    if i == 0 { b.move_to(s); } else { b.line_to(s); }
                }
            } else {
                for (i, w) in pts.iter().enumerate() {
                    let s = sp(cam.world_to_screen(*w, v));
                    if i == 0 { b.move_to(s); } else { b.line_to(s); }
                }
                if *closed {
                    b.close();
                }
            }
        }
        Shape::Circle { center, radius } => {
            let (cx, cy) = cam.world_to_screen(*center, v);
            let r = ((*radius * cam.px_per_mm) as f32).max(0.25);
            let radii = point(px(r), px(r));
            b.move_to(point(px(cx + r), px(cy)));
            b.arc_to(radii, px(0.), false, false, point(px(cx - r), px(cy)));
            b.arc_to(radii, px(0.), false, false, point(px(cx + r), px(cy)));
            b.close();
        }
        Shape::Arc { center, radius, start_deg, sweep_deg } => {
            let a0 = start_deg.to_radians();
            let a1 = (start_deg + sweep_deg).to_radians();
            let start = Pt::new(center.x + radius * a0.cos(), center.y + radius * a0.sin());
            let end = Pt::new(center.x + radius * a1.cos(), center.y + radius * a1.sin());
            let r = ((*radius * cam.px_per_mm) as f32).max(0.25);
            let large_arc = sweep_deg.abs() > 180.0;
            // World is y-up, screen is y-down, so a positive (CCW) world sweep is SVG sweep-flag 0.
            let sweep_flag = *sweep_deg < 0.0;
            b.move_to(sp(cam.world_to_screen(start, v)));
            b.arc_to(point(px(r), px(r)), px(0.), large_arc, sweep_flag, sp(cam.world_to_screen(end, v)));
        }
        Shape::Ellipse { .. } | Shape::Spline { .. } => {
            // Zoom-aware adaptive flattening: sagitta ≤ 0.2 screen px (clamped 0.002–0.05 mm).
            let pts: Vec<Pt> = match shape {
                Shape::Ellipse { center, major, minor, rotation_deg, start_deg, sweep_deg } => {
                    flatten_ellipse_tol(*center, *major, *minor, *rotation_deg, *start_deg, *sweep_deg, tol)
                }
                Shape::Spline { control_points, degree, closed } => {
                    flatten_spline_tol(control_points, *degree, *closed, tol)
                }
                _ => Vec::new(),
            };
            for (i, w) in pts.iter().enumerate() {
                let s = sp(cam.world_to_screen(*w, v));
                if i == 0 { b.move_to(s); } else { b.line_to(s); }
            }
        }
    }
    b.build().ok()
}

fn paint_grid(window: &mut Window, v: &ScreenRect, cam: &Camera, theme: &Theme) {
    let step = cam.adaptive_step(10.0);
    let (x_min, y_min, x_max, y_max) = visible_world(v, cam, 0.0);
    let mut minor = PathBuilder::stroke(px(1.0));
    let mut major = PathBuilder::stroke(px(1.0));
    let mut has_minor = false;
    let mut has_major = false;

    let first_ix = (x_min / step).floor() as i64;
    let last_ix = (x_max / step).ceil() as i64;
    if last_ix.saturating_sub(first_ix) < 400 {
        for i in first_ix..=last_ix {
            let wx = i as f64 * step;
            let (sx, _) = cam.world_to_screen(Pt::new(wx, 0.0), v);
            let is_major = i.rem_euclid(5) == 0;
            let b = if is_major { &mut major } else { &mut minor };
            b.move_to(point(px(sx), px(v.y)));
            b.line_to(point(px(sx), px(v.y + v.h)));
            if is_major { has_major = true } else { has_minor = true }
        }
    }
    let first_iy = (y_min / step).floor() as i64;
    let last_iy = (y_max / step).ceil() as i64;
    if last_iy.saturating_sub(first_iy) < 400 {
        for i in first_iy..=last_iy {
            let wy = i as f64 * step;
            let (num_x, _) = (i, 0);
            let _ = num_x;
            let sy = v.centre().1 as f32 - ((wy - cam.center.y) * cam.px_per_mm) as f32;
            let is_major = i.rem_euclid(5) == 0;
            let b = if is_major { &mut major } else { &mut minor };
            b.move_to(point(px(v.x), px(sy)));
            b.line_to(point(px(v.x + v.w), px(sy)));
            if is_major { has_major = true } else { has_minor = true }
        }
    }
    if has_minor {
        if let Ok(path) = minor.build() {
            window.paint_path(path, hex_a(theme.canvas_grid, if theme.is_dark() { 0.72 } else { 0.85 }));
        }
    }
    if has_major {
        if let Ok(path) = major.build() {
            window.paint_path(path, hex(theme.canvas_grid_major));
        }
    }
}

/// Paint the white paper sheet of the active page (size in mm) and return the updated flag.
fn paint_paper_sheet(window: &mut Window, v: &ScreenRect, cam: &Camera, theme: &Theme, w_mm: f64, h_mm: f64) -> bool {
    let (a, b) = (Pt::new(0.0, 0.0), Pt::new(w_mm, h_mm));
    let (x0, y0) = cam.world_to_screen(Pt::new(a.x, b.y), v);
    let (x1, y1) = cam.world_to_screen(Pt::new(b.x, a.y), v);
    let left = x0.min(x1);
    let top = y0.min(y1);
    let w = (x1 - x0).abs();
    let h = (y1 - y0).abs();
    if w < 2.0 || h < 2.0 {
        return false;
    }
    // Offset soft-ish depth: two translucent shadows, then the sheet with a 1 px keyline.
    let shade = if theme.is_dark() { 0x000000 } else { 0x4c4f69 };
    rect_quad(window, left + 7.0, top + 9.0, w, h, hex_a(shade, 0.16), 0.0, transparent_black());
    rect_quad(window, left + 4.0, top + 5.0, w, h, hex_a(shade, 0.16), 0.0, transparent_black());
    rect_quad(window, left, top, w, h, hex(theme.paper_sheet), 1.0, hex_a(theme.border, 0.9));
    true
}

fn paint_guides(window: &mut Window, v: &ScreenRect, cam: &Camera, theme: &Theme, polar: Option<&PolarGuide>, tracking: &[Guide]) {
    if let Some(pg) = polar {
        let (a, b) = pg.endpoints();
        let (sx0, sy0) = cam.world_to_screen(a, v);
        let (sx1, sy1) = cam.world_to_screen(b, v);
        if let Some(path) = {
            let mut pb = PathBuilder::stroke(px(1.0)).dash_array(&[px(5.0), px(4.0)]);
            pb.move_to(point(px(sx0), px(sy0)));
            pb.line_to(point(px(sx1), px(sy1)));
            pb.build().ok()
        } {
            window.paint_path(path, hex_a(theme.info, 0.75));
        }
    }
    for g in tracking {
        let (sx0, sy0) = cam.world_to_screen(g.start, v);
        let (sx1, sy1) = cam.world_to_screen(g.end, v);
        let vertical = (g.start.x - g.end.x).abs() < 1e-7;
        let horizontal = (g.start.y - g.end.y).abs() < 1e-7;
        let (ax, ay, bx, by) = if vertical {
            (sx0, v.y, sx0, v.y + v.h)
        } else if horizontal {
            (v.x, sy0, v.x + v.w, sy0)
        } else {
            (sx0, sy0, sx1, sy1)
        };
        if let Some(path) = {
            let mut pb = PathBuilder::stroke(px(1.1)).dash_array(&[px(1.5), px(3.5)]);
            pb.move_to(point(px(ax), px(ay)));
            pb.line_to(point(px(bx), px(by)));
            pb.build().ok()
        } {
            window.paint_path(path, hex_a(theme.accent, 0.9));
        }
    }
}

fn paint_marquee(window: &mut Window, theme: &Theme, m: &MarqueePaint) {
    let left = m.a.0.min(m.b.0);
    let top = m.a.1.min(m.b.1);
    let w = (m.b.0 - m.a.0).abs();
    let h = (m.b.1 - m.a.1).abs();
    if w < 0.5 && h < 0.5 {
        return;
    }
    let color = if m.crossing { theme.marquee_crossing } else { theme.marquee_window };
    rect_quad(window, left, top, w, h, hex_a(color, 0.14), 0.0, transparent_black());
    let mut pb = if m.crossing {
        PathBuilder::stroke(px(1.3)).dash_array(&[px(6.0), px(4.0)])
    } else {
        PathBuilder::stroke(px(1.3))
    };
    pb.move_to(point(px(left), px(top)));
    pb.line_to(point(px(left + w), px(top)));
    pb.line_to(point(px(left + w), px(top + h)));
    pb.line_to(point(px(left), px(top + h)));
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, hex(color));
    }
}

fn paint_snap_marker(window: &mut Window, v: &ScreenRect, cam: &Camera, theme: &Theme, snap: &SnapResult) {
    let (cx, cy) = cam.world_to_screen(snap.point, v);
    let color = hex(theme.warning);
    let w = 1.7;
    let mut pb = PathBuilder::stroke(px(w));
    match snap.kind {
        SnapKind::Endpoint => {
            pb.move_to(point(px(cx - 6.0), px(cy - 6.0)));
            pb.line_to(point(px(cx + 6.0), px(cy - 6.0)));
            pb.line_to(point(px(cx + 6.0), px(cy + 6.0)));
            pb.line_to(point(px(cx - 6.0), px(cy + 6.0)));
            pb.close();
        }
        SnapKind::Midpoint => {
            pb.move_to(point(px(cx), px(cy - 7.0)));
            pb.line_to(point(px(cx + 6.5), px(cy + 5.5)));
            pb.line_to(point(px(cx - 6.5), px(cy + 5.5)));
            pb.close();
        }
        SnapKind::Center => {
            let r = 6.5_f32;
            let mut first = true;
            for i in 0..=24 {
                let t = i as f32 / 24.0 * std::f32::consts::TAU;
                let p = point(px(cx + r * t.cos()), px(cy + r * t.sin()));
                if first { pb.move_to(p); first = false; } else { pb.line_to(p); }
            }
            pb.close();
        }
        SnapKind::Intersection => {
            pb.move_to(point(px(cx - 6.5), px(cy - 6.5)));
            pb.line_to(point(px(cx + 6.5), px(cy + 6.5)));
            pb.move_to(point(px(cx - 6.5), px(cy + 6.5)));
            pb.line_to(point(px(cx + 6.5), px(cy - 6.5)));
        }
        SnapKind::Perpendicular => {
            pb.move_to(point(px(cx - 6.0), px(cy + 6.0)));
            pb.line_to(point(px(cx - 6.0), px(cy - 6.0)));
            pb.line_to(point(px(cx + 6.0), px(cy - 6.0)));
            pb.move_to(point(px(cx - 6.0), px(cy)));
            pb.line_to(point(px(cx), px(cy)));
            pb.line_to(point(px(cx), px(cy - 6.0)));
        }
        SnapKind::Nearest => {
            pb.move_to(point(px(cx - 6.5), px(cy - 6.5)));
            pb.line_to(point(px(cx + 6.5), px(cy + 6.5)));
            pb.line_to(point(px(cx - 6.5), px(cy + 6.5)));
            pb.line_to(point(px(cx + 6.5), px(cy - 6.5)));
            pb.close();
        }
    }
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_text(
    window: &mut Window,
    cx: &mut gpui::App,
    v: &ScreenRect,
    cam: &Camera,
    position: Pt,
    height: f64,
    rotation_deg: f64,
    text: &str,
    color: Hsla,
) {
    if text.is_empty() {
        return;
    }
    let font_px = (height * cam.px_per_mm * 1.25) as f32;
    if font_px < 2.2 || font_px > 600.0 {
        return;
    }
    let (sx, sy) = cam.world_to_screen(position, v);
    let font = Font {
        family: "IBM Plex Sans".into(),
        weight: FontWeight::NORMAL,
        ..Default::default()
    };
    let paint_one = |window: &mut Window, cx: &mut gpui::App, s: &str, x: f32, y: f32| {
        if s.is_empty() {
            return;
        }
        let run = TextRun {
            len: s.len(),
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(SharedString::from(s.to_string()), px(font_px), &[run], None);
        let _ = line.paint(point(px(x), px(y)), px(font_px * 1.1), TextAlign::Left, None, window, cx);
    };
    let rot = ((rotation_deg % 360.0) + 360.0) % 360.0;
    if (rot - 90.0).abs() < 1.0 || (rot - 270.0).abs() < 1.0 {
        // Vertical-ish grid labels: stack glyphs along the baseline direction (display approximation).
        let chars: Vec<char> = text.chars().collect();
        let step = font_px * 0.86;
        let up = (rot - 90.0).abs() < 1.0;
        for (i, ch) in chars.iter().enumerate() {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            let x = sx - font_px * 0.45;
            let y = if up {
                sy - font_px * 0.85 - (i as f32) * step
            } else {
                sy - font_px * 0.85 + (i as f32) * step
            };
            paint_one(window, cx, s, x, y);
        }
        return;
    }
    // SVG text places the baseline at `position`; offset the shaped-line top-left upward.
    paint_one(window, cx, text, sx, sy - font_px * 0.82);
}

fn paint_crosshair(
    window: &mut Window,
    v: &ScreenRect,
    theme: &Theme,
    pointer: (f32, f32),
    hot: bool,
    idle_rim: u32,
    hot_rim: u32,
) {
    let (px_, py_) = pointer;
    if !v.contains(px_, py_) {
        return;
    }
    let gap = 8.0_f32;
    let ink = hex_a(theme.ink, 0.55);
    bar(window, v.x, py_ - 0.5, px_ - gap - v.x, 1.0, ink);
    bar(window, px_ + gap, py_ - 0.5, v.x + v.w - (px_ + gap), 1.0, ink);
    bar(window, px_ - 0.5, v.y, 1.0, py_ - gap - v.y, ink);
    bar(window, px_ - 0.5, py_ + gap, 1.0, v.y + v.h - (py_ + gap), ink);
    let rim = hex(if hot { hot_rim } else { idle_rim });
    window.paint_quad(quad(
        Bounds::new(point(px(px_ - 5.0), px(py_ - 5.0)), size(px(10.0), px(10.0))),
        px(0.),
        transparent_black(),
        px(1.0),
        rim,
        Default::default(),
    ));
}

/// Paint the whole plan viewport for one frame.
pub fn paint_plan(window: &mut Window, bounds: Bounds<Pixels>, input: &PaintInput, cx: &mut gpui::App) {
    let v = ScreenRect::from_bounds(bounds);
    let theme = &input.theme;
    let cam = &input.camera;
    let model = input.model;
    let sheet = match input.active_space {
        EntitySpace::Model => None,
        EntitySpace::Sheet(i) => model.sheets.get(i),
    };
    let on_paper = sheet.is_some();

    // Canvas field: dark/theme canvas for model space, chrome surround for a white sheet page.
    window.paint_quad(quad(bounds, px(0.), hex(if on_paper { theme.chrome } else { theme.canvas }), px(0.), transparent_black(), Default::default()));

    if let Some(sh) = sheet {
        paint_paper_sheet(window, &v, cam, theme, sh.paper_w_mm, sh.paper_h_mm);
    } else if input.show_grid {
        paint_grid(window, &v, cam, theme);
    }

    let vis = visible_world(&v, cam, 24.0);
    let vis_ok = |e: &Entity| -> bool {
        let (mn, mx) = entity_aabb(e);
        !(mx.x < vis.0 || mn.x > vis.2 || mx.y < vis.1 || mn.y > vis.3)
    };
    let selected = |id: &str| input.selection.iter().any(|s| s == id);
    let iso = input.isolate_proposed;
    // On a white paper sheet the dark theme's sky-blue primary is only 2.3:1; use the
    // dedicated dark paper selection/hover inks (both ≥3:1 on paper) in both themes.
    // On the model canvas, light-theme selection uses the contrast-corrected focus violet
    // (dark focus == primary, so dark model rendering is unchanged).
    let sel_rgb = if on_paper { theme.paper_select } else { theme.focus };
    let hover_rgb = if on_paper || !theme.is_dark() { theme.paper_hover } else { theme.info };
    let sel_color = hex(sel_rgb);
    let hover_color = hex(hover_rgb);

    let draw_entity = |window: &mut Window,
                       cx: &mut gpui::App,
                       e: &Entity,
                       mode: DrawMode,
                       iso: bool| {
        let layer = layer_of(model, e);
        let proposed = e.state == EntityState::Proposed;
        let base_w = pen_px(layer, input.lineweights).max(1.0);
        // Dash lengths are CSS/device-independent pixels; scale widths for heavy native pens.
        let linetype = layer.map(|l| l.linetype.as_str()).unwrap_or("continuous");
        let dash_vec: Option<Vec<f32>> = if proposed {
            Some(vec![6.0, 4.0])
        } else {
            dash_pattern(linetype)
        };
        let dash: Option<&[f32]> = dash_vec.as_deref();

        let mut color: Hsla = match mode {
            DrawMode::Selected => sel_color,
            DrawMode::Hover => hover_color,
            DrawMode::Normal => {
                if proposed {
                    hex(if on_paper { theme.proposed_paper } else { theme.proposed_ink })
                } else {
                    layer_display_color(layer.map(|l| l.color).unwrap_or(theme.drawing_ink), theme, on_paper)
                }
            }
        };
        if iso && !proposed && matches!(mode, DrawMode::Normal | DrawMode::Hover) {
            color.a = 0.16;
        }
        let width = match mode {
            DrawMode::Selected => base_w + 0.8,
            DrawMode::Hover => base_w + 0.6,
            DrawMode::Normal => if proposed { base_w.max(1.25) } else { base_w },
        };

        if let Shape::Text { position, height, rotation_deg, text } = &e.shape {
            if iso && !proposed && mode == DrawMode::Normal {
                color.a = 0.22;
            }
            paint_text(window, cx, &v, cam, *position, *height, *rotation_deg, text, color);
            if mode == DrawMode::Selected {
                // Selected text keeps its colour change plus an underline outline rule.
                let (a, b) = text_bbox(*position, *height, text);
                let (x0, y0) = cam.world_to_screen(Pt::new(a.x, b.y), &v);
                let (x1, _) = cam.world_to_screen(Pt::new(b.x, b.y), &v);
                if x1 > x0 {
                    bar(window, x0, y0 + 1.5, x1 - x0, 1.5, sel_color);
                }
            }
            return;
        }
        if mode == DrawMode::Selected {
            if let Some(halo) = build_stroke(&e.shape, cam, &v, base_w + 6.0, dash) {
                window.paint_path(halo, hex_a(sel_rgb, 0.28));
            }
        }
        if let Some(path) = build_stroke(&e.shape, cam, &v, width, dash) {
            window.paint_path(path, color);
        }
    };

    // Paint a set of entities in active-space coordinates: normal/hovered pass, selected
    // entities on top (halo + outline + grips, never colour alone), then grips. Hidden-layer
    // entities are skipped and dense splines/polylines cap their handles (display_grips).
    let paint_set = |window: &mut Window, cx: &mut gpui::App, ents: &[Entity], grips_under: u32| {
        for e in ents {
            if !layer_of(model, e).map(|l| l.visible).unwrap_or(true) || !vis_ok(e) || selected(&e.id) {
                continue;
            }
            let mode = if input.hover == Some(e.id.as_str()) { DrawMode::Hover } else { DrawMode::Normal };
            draw_entity(window, cx, e, mode, iso);
        }
        for e in ents {
            if !layer_of(model, e).map(|l| l.visible).unwrap_or(true) || !vis_ok(e) || !selected(&e.id) {
                continue;
            }
            draw_entity(window, cx, e, DrawMode::Selected, iso);
        }
        for e in ents {
            if selected(&e.id) && layer_of(model, e).map(|l| l.visible).unwrap_or(true) {
                for w in display_grips(e) {
                    let (sx, sy) = cam.world_to_screen(w, &v);
                    if v.contains(sx, sy) {
                        window.paint_quad(quad(
                            Bounds::new(point(px(sx - 3.5), px(sy - 3.5)), size(px(7.0), px(7.0))),
                            px(0.),
                            sel_color,
                            px(1.0),
                            hex(grips_under),
                            Default::default(),
                        ));
                    }
                }
            }
        }
    };

    if let Some(sh) = sheet {
        // Sheet composition: viewports first (model entities transformed into paper space and
        // clipped to each viewport's paper rectangle; no viewport frames are plotted), then the
        // sheet's paper entities on top.
        for vp in &sh.viewports {
            let (rmin, rmax) = vp.paper_rect();
            let (sx0, sy0) = cam.world_to_screen(Pt::new(rmin.x, rmax.y), &v);
            let (sx1, sy1) = cam.world_to_screen(Pt::new(rmax.x, rmin.y), &v);
            let left = sx0.min(sx1);
            let right = sx0.max(sx1);
            let top = sy0.min(sy1);
            let bottom = sy0.max(sy1);
            if right - left < 0.5 || bottom - top < 0.5 {
                continue;
            }
            let mut transformed: Vec<Entity> = Vec::new();
            for e in &model.entities {
                if !layer_of(model, e).map(|l| l.visible).unwrap_or(true) {
                    continue;
                }
                let te = vp.transform_entity(e);
                let (mn, mx) = entity_aabb(&te);
                if mx.x < rmin.x || mn.x > rmax.x || mx.y < rmin.y || mn.y > rmax.y {
                    continue;
                }
                transformed.push(te);
            }
            let mask = ContentMask {
                bounds: Bounds::new(point(px(left), px(top)), size(px(right - left), px(bottom - top))),
            };
            window.with_content_mask(Some(mask), |window| {
                paint_set(window, cx, &transformed, theme.paper_sheet);
            });
        }
        paint_set(window, cx, &sh.entities, theme.paper_sheet);
    } else {
        paint_set(window, cx, &model.entities, theme.canvas);
    }

    // Guides.
    paint_guides(window, &v, cam, theme, input.polar, input.tracking);

    // Ghost previews while a tool is in progress.
    if !input.preview.is_empty() {
        let mut b = PathBuilder::stroke(px(1.5));
        for stroke in input.preview {
            if stroke.pts.len() < 2 {
                continue;
            }
            for (i, w) in stroke.pts.iter().enumerate() {
                let s = sp(cam.world_to_screen(*w, &v));
                if i == 0 { b.move_to(s); } else { b.line_to(s); }
            }
            if stroke.closed {
                b.close();
            }
        }
        if let Ok(path) = b.build() {
            window.paint_path(path, hex_a(theme.info, 0.92));
        }
    }

    // Marquee.
    if let Some(m) = &input.marquee {
        paint_marquee(window, theme, m);
    }

    // Snap marker.
    if let Some(s) = input.snap {
        paint_snap_marker(window, &v, cam, theme, s);
    }

    // Crosshair + pickbox.
    if let Some(p) = input.pointer {
        if !input.panning {
            let hot = input.hover.is_some() || input.snap.is_some();
            paint_crosshair(window, &v, theme, p, hot, sel_rgb, hover_rgb);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DrawMode {
    Normal,
    Hover,
    Selected,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linetype_patterns_are_defined_for_supported_types() {
        assert!(dash_pattern("continuous").is_none());
        assert_eq!(dash_pattern("dashed"), Some(vec![8.0, 5.0]));
        assert_eq!(dash_pattern("CENTER").unwrap().len(), 4);
        assert_eq!(dash_pattern("hidden"), Some(vec![4.0, 3.0]));
        assert!(dash_pattern("dotted").is_some());
    }

    #[test]
    fn pen_weights_follow_lineweight_toggle() {
        let l = Layer { name: "w".into(), color: 0x1b222a, lineweight_mm: 0.5, linetype: "continuous".into(), visible: true, locked: false };
        assert_eq!(pen_px(Some(&l), false), 1.0);
        assert!((pen_px(Some(&l), true) - 2.8).abs() < 1e-5);
        assert_eq!(pen_px(None, true), 1.4);
    }
}
