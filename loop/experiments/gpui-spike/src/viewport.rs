//! Custom 2D plan painting through GPUI's low-level paint API (`Window::paint_path`,
//! `PathBuilder`, `Window::paint_quad`), inside a `canvas` element's paint callback.
//!
//! Display list -> GPU: every frame rebuilds `gpui::Path`s from world geometry (fine for a
//! dozen entities; the real shell keeps a retained, revision-keyed display list instead).

use gpui::{
    Bounds, Hsla, LineCap, LineJoin, Path, PathBuilder, PathStyle, Pixels, Point, StrokeOptions,
    Window, point, px, quad, size, transparent_black,
};

use crate::camera::{Camera, ScreenRect};
use crate::plan::{EntityState, Plan, PlanEntity, Pt, Shape};
use crate::theme::{Theme, hex, hex_a};

fn screen_rect(bounds: Bounds<Pixels>) -> ScreenRect {
    ScreenRect {
        x: bounds.origin.x.as_f32(),
        y: bounds.origin.y.as_f32(),
        w: bounds.size.width.as_f32(),
        h: bounds.size.height.as_f32(),
    }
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

fn paint_grid(window: &mut Window, v: &ScreenRect, cam: &Camera, theme: &Theme) {
    // Adaptive 1 m grid, coarsened by 5x until a cell is at least 9 px wide.
    let mut step = 1000.0_f64;
    while step * cam.px_per_mm < 9.0 {
        step *= 5.0;
    }
    let (x_min, y_min, x_max, y_max) = visible_world(v, cam, 0.0);
    let mut minor = PathBuilder::stroke(px(1.0));
    let mut major = PathBuilder::stroke(px(1.0));
    let mut has_minor = false;
    let mut has_major = false;

    let first_ix = (x_min / step).floor() as i64;
    let last_ix = (x_max / step).ceil() as i64;
    for i in first_ix..=last_ix {
        let wx = i as f64 * step;
        let (sx, _) = cam.world_to_screen(Pt::new(wx, 0.0), v);
        let is_major = i.rem_euclid(5) == 0;
        let b = if is_major { &mut major } else { &mut minor };
        b.move_to(point(px(sx), px(v.y)));
        b.line_to(point(px(sx), px(v.y + v.h)));
        if is_major { has_major = true } else { has_minor = true }
    }
    let first_iy = (y_min / step).floor() as i64;
    let last_iy = (y_max / step).ceil() as i64;
    for i in first_iy..=last_iy {
        let wy = i as f64 * step;
        let (_, sy) = cam.world_to_screen(Pt::new(0.0, wy), v);
        let is_major = i.rem_euclid(5) == 0;
        let b = if is_major { &mut major } else { &mut minor };
        b.move_to(point(px(v.x), px(sy)));
        b.line_to(point(px(v.x + v.w), px(sy)));
        if is_major { has_major = true } else { has_minor = true }
    }

    if has_minor && let Ok(path) = minor.build() {
        window.paint_path(path, hex_a(theme.canvas_grid, 0.70));
    }
    if has_major && let Ok(path) = major.build() {
        window.paint_path(path, hex(theme.canvas_grid_major));
    }
}

/// Build a filled polygon path in screen pixels (f64 projection, f32 output).
fn build_fill(pts: &[Pt], cam: &Camera, v: &ScreenRect) -> Option<Path> {
    if pts.len() < 3 {
        return None;
    }
    let mut b = PathBuilder::fill();
    for (i, w) in pts.iter().enumerate() {
        let s = sp(cam.world_to_screen(*w, v));
        if i == 0 {
            b.move_to(s);
        } else {
            b.line_to(s);
        }
    }
    b.close();
    b.build().ok()
}

/// Build a stroked path in screen pixels for any unfilled shape.
fn build_stroke(
    shape: &Shape,
    cam: &Camera,
    v: &ScreenRect,
    width_px: f32,
    dash: Option<[f32; 2]>,
) -> Option<Path> {
    let options = StrokeOptions {
        line_width: width_px,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        miter_limit: 4.0,
    };
    let mut b = PathBuilder::stroke(px(width_px)).with_style(PathStyle::Stroke(options));
    if let Some([on, off]) = dash {
        b = b.dash_array(&[px(on), px(off)]);
    }
    match shape {
        Shape::Fill { .. } => return None,
        Shape::Segment { a, b: end } => {
            b.move_to(sp(cam.world_to_screen(*a, v)));
            b.line_to(sp(cam.world_to_screen(*end, v)));
        }
        Shape::Polyline { pts, closed } => {
            if pts.is_empty() {
                return None;
            }
            for (i, w) in pts.iter().enumerate() {
                let s = sp(cam.world_to_screen(*w, v));
                if i == 0 {
                    b.move_to(s);
                } else {
                    b.line_to(s);
                }
            }
            if *closed {
                b.close();
            }
        }
        Shape::Circle { center, radius } => {
            let (cx, cy) = cam.world_to_screen(*center, v);
            let r = (*radius * cam.px_per_mm) as f32;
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
            let r = (*radius * cam.px_per_mm) as f32;
            // World is y-up, screen is y-down, so a positive (CCW) world sweep is the
            // SVG sweep-flag 0 direction.
            let large_arc = sweep_deg.abs() > 180.0;
            let sweep_flag = *sweep_deg < 0.0;
            b.move_to(sp(cam.world_to_screen(start, v)));
            b.arc_to(
                point(px(r), px(r)),
                px(0.),
                large_arc,
                sweep_flag,
                sp(cam.world_to_screen(end, v)),
            );
        }
    }
    b.build().ok()
}

fn grip_points(shape: &Shape) -> Vec<Pt> {
    match shape {
        Shape::Fill { .. } => Vec::new(),
        Shape::Segment { a, b } => vec![*a, *b],
        Shape::Polyline { pts, .. } => pts.clone(),
        Shape::Circle { center, radius } => {
            vec![*center, Pt::new(center.x + radius, center.y)]
        }
        Shape::Arc { center, radius, start_deg, sweep_deg } => {
            let a0 = start_deg.to_radians();
            let a1 = (start_deg + sweep_deg).to_radians();
            vec![
                *center,
                Pt::new(center.x + radius * a0.cos(), center.y + radius * a0.sin()),
                Pt::new(center.x + radius * a1.cos(), center.y + radius * a1.sin()),
            ]
        }
    }
}

fn entity_visible(e: &PlanEntity, vis: (f64, f64, f64, f64)) -> bool {
    let (min, max) = e.aabb();
    !(max.x < vis.0 || min.x > vis.2 || max.y < vis.1 || min.y > vis.3)
}

/// Paint the whole plan viewport for one frame.
#[allow(clippy::too_many_arguments)]
pub fn paint_plan(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    plan: &Plan,
    camera: &Camera,
    selection: Option<&str>,
    hover: Option<&str>,
    pointer: Option<Point<Pixels>>,
    show_grid: bool,
    panning: bool,
    theme: &Theme,
) {
    let v = screen_rect(bounds);

    // Canvas background (Tokyonight neutral #1a1b26).
    window.paint_quad(quad(
        bounds,
        px(0.),
        hex(theme.canvas),
        px(0.),
        transparent_black(),
        Default::default(),
    ));

    if show_grid {
        paint_grid(window, &v, camera, theme);
    }

    let vis = visible_world(&v, camera, 16.0);

    // Pass 1: fills (bottom of the painter order).
    for e in &plan.entities {
        if let Shape::Fill { pts } = &e.shape
            && entity_visible(e, vis)
            && let Some(path) = build_fill(pts, camera, &v)
        {
            window.paint_path(path, hex_a(theme.room_fill, 0.85));
        }
    }

    // Pass 2: strokes (issued ink / proposed purple dashed ghost / hover info / selection primary).
    for e in &plan.entities {
        if matches!(e.shape, Shape::Fill { .. }) || !entity_visible(e, vis) {
            continue;
        }
        let is_selected = selection == Some(e.id.as_str());
        let is_hovered = hover == Some(e.id.as_str()) && !is_selected;
        let proposed = e.state == EntityState::Proposed;
        let dash = if proposed { Some([6.0, 4.0]) } else { None };

        if is_selected {
            // Selection = primary halo + primary outline (not colour alone: grips are added below).
            if let Some(halo) = build_stroke(&e.shape, camera, &v, e.pen_px + 6.0, dash) {
                window.paint_path(halo, hex_a(theme.primary, 0.30));
            }
            if let Some(path) = build_stroke(&e.shape, camera, &v, e.pen_px + 0.8, dash) {
                window.paint_path(path, hex(theme.primary));
            }
        } else {
            let (color, width) = if is_hovered {
                (hex(theme.info), e.pen_px + 0.5)
            } else if proposed {
                (hex(theme.proposed), e.pen_px.max(1.2))
            } else {
                (hex_a(theme.ink, 0.92), e.pen_px)
            };
            if let Some(path) = build_stroke(&e.shape, camera, &v, width, dash) {
                window.paint_path(path, color);
            }
        }
    }

    // Pass 3: grips for the selected entity (square handles, primary fill + canvas rim).
    if let Some(sel) = selection
        && let Some(e) = plan.entity(sel)
    {
        for w in grip_points(&e.shape) {
            let (sx, sy) = camera.world_to_screen(w, &v);
            if v.contains(sx, sy) {
                window.paint_quad(quad(
                    Bounds::new(point(px(sx - 3.5), px(sy - 3.5)), size(px(7.0), px(7.0))),
                    px(0.),
                    hex(theme.primary),
                    px(1.0),
                    hex(theme.canvas),
                    Default::default(),
                ));
            }
        }
    }

    // Pass 4: cursor crosshair + pickbox, tied to the last pointer position.
    if let Some(p) = pointer {
        let (px_, py_) = (p.x.as_f32(), p.y.as_f32());
        if v.contains(px_, py_) && !panning {
            let gap = 7.0_f32;
            let ink = hex_a(theme.ink, 0.55);
            // Horizontal arms.
            bar(window, v.x, py_ - 0.5, px_ - gap - v.x, 1.0, ink);
            bar(window, px_ + gap, py_ - 0.5, v.x + v.w - (px_ + gap), 1.0, ink);
            // Vertical arms.
            bar(window, px_ - 0.5, v.y, 1.0, py_ - gap - v.y, ink);
            bar(window, px_ - 0.5, py_ + gap, 1.0, v.y + v.h - (py_ + gap), ink);
            // Pickbox: 10 px square outline; info hue when an entity is under it.
            let rim = if hover.is_some() { hex(theme.info) } else { hex(theme.primary) };
            window.paint_quad(quad(
                Bounds::new(point(px(px_ - 5.0), px(py_ - 5.0)), size(px(10.0), px(10.0))),
                px(0.),
                transparent_black(),
                px(1.0),
                rim,
                Default::default(),
            ));
        }
    }
}
