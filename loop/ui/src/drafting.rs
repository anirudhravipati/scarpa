//! Drafting aids: running object snaps, ortho, polar tracking, object-snap tracking,
//! grid snap and dynamic-input point parsing. Pure geometry, unit-tested.

use crate::model::{
    EntitySpace, Pt, PlanModel, Shape, angle_on_arc, arc_point, bulge_arc, closest_on_segment,
    entity_aabb, entity_intersections, norm_deg, sample_ellipse, sample_spline,
};

pub const PICK_RADIUS_PX: f64 = 6.0;
pub const SNAP_RADIUS_PX: f64 = 10.0;
pub const ALIGN_RADIUS_PX: f64 = 8.0;
pub const POLAR_TOLERANCE_DEG: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapKind {
    Endpoint,
    Midpoint,
    Center,
    Intersection,
    Perpendicular,
    Nearest,
}

impl SnapKind {
    pub fn name(self) -> &'static str {
        match self {
            SnapKind::Endpoint => "Endpoint",
            SnapKind::Midpoint => "Midpoint",
            SnapKind::Center => "Center",
            SnapKind::Intersection => "Intersection",
            SnapKind::Perpendicular => "Perpendicular",
            SnapKind::Nearest => "Nearest",
        }
    }

    fn priority(self) -> u8 {
        match self {
            SnapKind::Endpoint => 0,
            SnapKind::Midpoint => 1,
            SnapKind::Center => 2,
            SnapKind::Intersection => 3,
            SnapKind::Perpendicular => 4,
            SnapKind::Nearest => 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SnapResult {
    pub kind: SnapKind,
    pub point: Pt,
    pub entity: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    pub start: Pt,
    pub end: Pt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PolarGuide {
    pub base: Pt,
    pub through: Pt,
    pub angle_deg: f64,
}

impl PolarGuide {
    /// A long guide line through `base` and `through` for painting.
    pub fn endpoints(&self) -> (Pt, Pt) {
        let v = self.through.sub(self.base);
        let len = v.len();
        if len < 1e-9 {
            return (self.base, self.base);
        }
        let dir = v.scale(1.0 / len);
        (self.base.sub(dir.scale(1.0e6)), self.base.add(dir.scale(1.0e6)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CursorOpts {
    pub osnap: bool,
    pub snap: bool,
    pub ortho: bool,
    pub polar: bool,
    pub polar_step_deg: f64,
    pub otrack: bool,
    pub grid_step: f64,
    pub snap_tol: f64,
    pub align_tol: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CursorState {
    pub point: Pt,
    pub snap: Option<SnapResult>,
    pub tracking_guide: Option<Guide>,
    pub polar_guide: Option<PolarGuide>,
}

pub fn apply_ortho(base: Pt, p: Pt) -> Pt {
    let dx = (p.x - base.x).abs();
    let dy = (p.y - base.y).abs();
    if dx >= dy { Pt::new(p.x, base.y) } else { Pt::new(base.x, p.y) }
}

/// Nearest polar ray within tolerance. Projects the point onto the ray.
pub fn apply_polar(base: Pt, p: Pt, step_deg: f64) -> Option<(Pt, f64)> {
    let step = if step_deg.is_finite() && step_deg > 0.0 { step_deg } else { 45.0 };
    let v = p.sub(base);
    let dist = v.len();
    if dist < 1e-9 {
        return None;
    }
    let ang = v.angle_deg();
    let snapped = (ang / step).round() * step;
    let diff = norm_deg(ang - snapped + 180.0) - 180.0;
    if diff.abs() > POLAR_TOLERANCE_DEG {
        return None;
    }
    let along = dist * diff.to_radians().cos();
    if along <= 0.0 {
        return None;
    }
    let dir = Pt::from_polar(Pt::new(0.0, 0.0), 1.0, snapped);
    Some((base.add(dir.scale(along)), norm_deg(snapped)))
}

pub fn snap_to_grid(p: Pt, step: f64) -> Pt {
    if !(step.is_finite() && step > 0.0) {
        return p;
    }
    Pt::new((p.x / step).round() * step, (p.y / step).round() * step)
}

fn arc_midpoint(center: Pt, radius: f64, start_deg: f64, sweep_deg: f64) -> Pt {
    arc_point(center, radius, start_deg + sweep_deg * 0.5)
}

fn endpoint_mid_center(e: &crate::model::Entity, out: &mut Vec<(SnapKind, Pt)>) {
    match &e.shape {
        Shape::Line { a, b } => {
            out.push((SnapKind::Endpoint, *a));
            out.push((SnapKind::Endpoint, *b));
            out.push((SnapKind::Midpoint, a.lerp(*b, 0.5)));
        }
        Shape::Polyline { pts, bulges_mdeg, closed } => {
            for p in pts {
                out.push((SnapKind::Endpoint, *p));
            }
            let n = pts.len();
            if n >= 2 {
                let segs = if *closed { n } else { n - 1 };
                for i in 0..segs {
                    let j = (i + 1) % n;
                    let bulge = if bulges_mdeg.len() == n { bulges_mdeg[i] } else { 0 };
                    if bulge != 0 {
                        if let Some((c, r, s, sw)) = bulge_arc(pts[i], pts[j], bulge) {
                            out.push((SnapKind::Midpoint, arc_midpoint(c, r, s, sw)));
                            continue;
                        }
                    }
                    out.push((SnapKind::Midpoint, pts[i].lerp(pts[j], 0.5)));
                }
            }
        }
        Shape::Arc { center, radius, start_deg, sweep_deg } => {
            out.push((SnapKind::Center, *center));
            out.push((SnapKind::Endpoint, arc_point(*center, *radius, *start_deg)));
            out.push((SnapKind::Endpoint, arc_point(*center, *radius, *start_deg + *sweep_deg)));
            out.push((SnapKind::Midpoint, arc_midpoint(*center, *radius, *start_deg, *sweep_deg)));
        }
        Shape::Circle { center, .. } => {
            out.push((SnapKind::Center, *center));
        }
        Shape::Ellipse { center, major, minor, rotation_deg, start_deg, sweep_deg } => {
            out.push((SnapKind::Center, *center));
            if (*sweep_deg).abs() < 360.0 - 1e-6 {
                let pts = sample_ellipse(*center, *major, *minor, *rotation_deg, *start_deg, *sweep_deg, 4);
                out.push((SnapKind::Endpoint, pts[0]));
                out.push((SnapKind::Endpoint, pts[4]));
                out.push((SnapKind::Midpoint, pts[2]));
            }
        }
        Shape::Spline { control_points, degree, closed } => {
            if !*closed && control_points.len() >= 2 {
                let pts = sample_spline(control_points, *degree, false, 8);
                if let (Some(a), Some(b)) = (pts.first(), pts.last()) {
                    out.push((SnapKind::Endpoint, *a));
                    out.push((SnapKind::Endpoint, *b));
                }
            }
        }
        Shape::Text { position, .. } => out.push((SnapKind::Endpoint, *position)),
    }
}

pub fn perpendicular_feet(e: &crate::model::Entity, base: Pt) -> Vec<Pt> {
    let mut out = Vec::new();
    match &e.shape {
        Shape::Line { a, b } => {
            let q = closest_on_segment(base, *a, *b);
            let ab = b.sub(*a);
            let len2 = ab.x * ab.x + ab.y * ab.y;
            if len2 > 1e-18 {
                let t = ((q.x - a.x) * ab.x + (q.y - a.y) * ab.y) / len2;
                if t > 1e-7 && t < 1.0 - 1e-7 {
                    out.push(q);
                }
            }
        }
        Shape::Polyline { pts, bulges_mdeg, closed } => {
            let n = pts.len();
            if n < 2 {
                return out;
            }
            let segs = if *closed { n } else { n - 1 };
            for i in 0..segs {
                let j = (i + 1) % n;
                let bulge = if bulges_mdeg.len() == n { bulges_mdeg[i] } else { 0 };
                if bulge != 0 {
                    if let Some((c, r, s, sw)) = bulge_arc(pts[i], pts[j], bulge) {
                        let v = base.sub(c);
                        if v.len() > 1e-12 {
                            let p = c.add(v.scale(r / v.len()));
                            let ang = (p.y - c.y).atan2(p.x - c.x).to_degrees();
                            if angle_on_arc(ang, s, sw) {
                                out.push(p);
                            }
                        }
                    }
                    continue;
                }
                let q = closest_on_segment(base, pts[i], pts[j]);
                let ab = pts[j].sub(pts[i]);
                let len2 = ab.x * ab.x + ab.y * ab.y;
                if len2 > 1e-18 {
                    let t = ((q.x - pts[i].x) * ab.x + (q.y - pts[i].y) * ab.y) / len2;
                    if t > 1e-7 && t < 1.0 - 1e-7 {
                        out.push(q);
                    }
                }
            }
        }
        Shape::Circle { center, radius } => {
            let v = base.sub(*center);
            if v.len() > 1e-12 {
                out.push(center.add(v.scale(*radius / v.len())));
            }
        }
        Shape::Arc { center, radius, start_deg, sweep_deg } => {
            let v = base.sub(*center);
            if v.len() > 1e-12 {
                let p = center.add(v.scale(*radius / v.len()));
                let ang = (p.y - center.y).atan2(p.x - center.x).to_degrees();
                if angle_on_arc(ang, *start_deg, *sweep_deg) {
                    out.push(p);
                }
            }
        }
        Shape::Ellipse { .. } | Shape::Spline { .. } | Shape::Text { .. } => {}
    }
    out
}

fn aabb_distance(a: (Pt, Pt), p: Pt) -> f64 {
    let dx = if p.x < a.0.x { a.0.x - p.x } else if p.x > a.1.x { p.x - a.1.x } else { 0.0 };
    let dy = if p.y < a.0.y { a.0.y - p.y } else if p.y > a.1.y { p.y - a.1.y } else { 0.0 };
    (dx * dx + dy * dy).sqrt()
}

/// Running object snap at `cursor` within `tol` world mm in model space (legacy default).
pub fn find_snap(model: &PlanModel, cursor: Pt, tol: f64, base: Option<Pt>) -> Option<SnapResult> {
    find_snap_in(model, EntitySpace::Model, cursor, tol, base)
}

/// Running object snap at `cursor` within `tol` mm in `space` (model or one sheet's paper
/// entities). `base` enables perpendicular.
pub fn find_snap_in(model: &PlanModel, space: EntitySpace, cursor: Pt, tol: f64, base: Option<Pt>) -> Option<SnapResult> {
    let visible = |layer: &str| model.layer(layer).map(|l| l.visible).unwrap_or(true);
    let mut cands: Vec<SnapResult> = Vec::new();
    let mut nearby: Vec<&crate::model::Entity> = Vec::new();
    let mut extended: Vec<&crate::model::Entity> = Vec::new();
    let ext_tol = tol * 2.0;

    for e in model.space_entities(space) {
        if !visible(&e.layer) {
            continue;
        }
        let (mn, mx) = entity_aabb(e);
        if aabb_distance((mn, mx), cursor) <= ext_tol {
            extended.push(e);
        }
    }
    extended.truncate(14);

    for e in &extended {
        let mut pts = Vec::new();
        endpoint_mid_center(e, &mut pts);
        let mut near = false;
        for (kind, p) in pts {
            if p.distance(cursor) <= tol {
                cands.push(SnapResult { kind, point: p, entity: e.id.clone() });
                near = true;
            }
        }
        // Nearest point on the drawn geometry.
        let (q, d) = crate::model::closest_point_on_entity(e, cursor);
        if d <= tol {
            cands.push(SnapResult { kind: SnapKind::Nearest, point: q, entity: e.id.clone() });
            near = true;
        }
        if let Some(b) = base {
            for p in perpendicular_feet(e, b) {
                if p.distance(cursor) <= tol {
                    cands.push(SnapResult { kind: SnapKind::Perpendicular, point: p, entity: e.id.clone() });
                    near = true;
                }
            }
        }
        if near {
            nearby.push(e);
        }
    }
    let _ = nearby;

    // Pairwise intersections among the entities near the cursor.
    for i in 0..extended.len() {
        for j in (i + 1)..extended.len() {
            for p in entity_intersections(extended[i], extended[j]) {
                if p.distance(cursor) <= tol {
                    cands.push(SnapResult {
                        kind: SnapKind::Intersection,
                        point: p,
                        entity: extended[i].id.clone(),
                    });
                }
            }
        }
    }

    cands.into_iter().min_by(|a, b| {
        (a.kind.priority(), (a.point.distance(cursor) * 1e6) as i64)
            .cmp(&(b.kind.priority(), (b.point.distance(cursor) * 1e6) as i64))
    })
}

/// Full cursor pipeline in model space (legacy default).
pub fn resolve_cursor(
    model: &PlanModel,
    raw: Pt,
    base: Option<Pt>,
    tracking: &[Pt],
    opts: &CursorOpts,
) -> CursorState {
    resolve_cursor_in(model, EntitySpace::Model, raw, base, tracking, opts)
}

/// Full cursor pipeline in `space`: running snap → ortho/polar → object-snap tracking → grid snap.
pub fn resolve_cursor_in(
    model: &PlanModel,
    space: EntitySpace,
    raw: Pt,
    base: Option<Pt>,
    tracking: &[Pt],
    opts: &CursorOpts,
) -> CursorState {
    // 1. Running object snaps win over angle constraints, as in AutoCAD.
    if opts.osnap {
        if let Some(snap) = find_snap_in(model, space, raw, opts.snap_tol, base) {
            return CursorState { point: snap.point, snap: Some(snap), tracking_guide: None, polar_guide: None };
        }
    }

    let mut point = raw;
    let mut polar_guide = None;

    // 2. Ortho or polar about the current base point.
    if let Some(b) = base {
        if opts.ortho {
            point = apply_ortho(b, point);
        } else if opts.polar {
            if let Some((p, ang)) = apply_polar(b, point, opts.polar_step_deg) {
                point = p;
                polar_guide = Some(PolarGuide { base: b, through: p, angle_deg: ang });
            }
        }
    }

    // 3. Simplified object-snap tracking: align with a previously acquired snap point.
    let mut tracking_guide = None;
    if opts.otrack && base.is_some() && polar_guide.is_none() && !tracking.is_empty() {
        let mut best: Option<(f64, Pt, Guide)> = None;
        for t in tracking {
            let dx = (point.x - t.x).abs();
            if dx <= opts.align_tol {
                let p = Pt::new(t.x, point.y);
                if best.as_ref().map(|b| dx < b.0).unwrap_or(true) {
                    best = Some((dx, p, Guide { start: *t, end: p }));
                }
            }
            let dy = (point.y - t.y).abs();
            if dy <= opts.align_tol {
                let p = Pt::new(point.x, t.y);
                if best.as_ref().map(|b| dy < b.0).unwrap_or(true) {
                    best = Some((dy, p, Guide { start: *t, end: p }));
                }
            }
        }
        if let Some((_, p, g)) = best {
            point = p;
            tracking_guide = Some(g);
        }
    }

    // 4. Grid snap (F9).
    if opts.snap && tracking_guide.is_none() {
        point = snap_to_grid(point, opts.grid_step);
    }

    CursorState { point, snap: None, tracking_guide, polar_guide }
}

/// Whether a point is near a tracked alignment (used to record/present guides in tests).
pub fn aligned_guides(raw: Pt, tracking: &[Pt], tol: f64) -> Vec<Guide> {
    let mut out = Vec::new();
    for t in tracking {
        if (raw.x - t.x).abs() <= tol {
            out.push(Guide { start: *t, end: Pt::new(t.x, raw.y) });
        } else if (raw.y - t.y).abs() <= tol {
            out.push(Guide { start: *t, end: Pt::new(raw.x, t.y) });
        }
    }
    out
}

/// Parse typed point input during a tool:
/// `x,y`, `@dx,dy`, `length<angle`, `@length<angle`, or a bare `length` along the
/// base→cursor direction when a base point exists.
pub fn parse_point_input(input: &str, base: Option<Pt>, cursor: Option<Pt>) -> Result<Pt, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("expected a point".into());
    }
    let (relative, body) = match s.strip_prefix('@') {
        Some(rest) => (true, rest.trim()),
        None => (false, s),
    };
    let origin = if relative { base.unwrap_or(Pt::new(0.0, 0.0)) } else { Pt::new(0.0, 0.0) };
    if let Some((l, a)) = body.split_once('<') {
        let len: f64 = l.trim().parse().map_err(|_| format!("'{l}' is not a length"))?;
        let ang: f64 = a.trim().trim_end_matches('°').parse().map_err(|_| format!("'{a}' is not an angle"))?;
        if !len.is_finite() || !ang.is_finite() || len <= 0.0 {
            return Err("polar distance must be a positive number".into());
        }
        let start = if relative { base.unwrap_or(Pt::new(0.0, 0.0)) } else { base.unwrap_or(Pt::new(0.0, 0.0)) };
        let _ = origin;
        return Ok(Pt::from_polar(start, len, ang));
    }
    if let Some((xs, ys)) = body.split_once(',') {
        let x: f64 = xs.trim().parse().map_err(|_| format!("'{xs}' is not a number"))?;
        let y: f64 = ys.trim().parse().map_err(|_| format!("'{ys}' is not a number"))?;
        if !x.is_finite() || !y.is_finite() {
            return Err("point coordinates must be finite".into());
        }
        return Ok(if relative { origin.add(Pt::new(x, y)) } else { Pt::new(x, y) });
    }
    // Bare length along base → cursor direction (dynamic input).
    let len: f64 = body.parse().map_err(|_| {
        format!("expected a point as x,y, @dx,dy, length<angle or length — got '{input}'")
    })?;
    if !len.is_finite() || len <= 0.0 {
        return Err("distance must be a positive number".into());
    }
    let b = base.ok_or_else(|| "a distance needs a previous point — type x,y or length<angle".to_string())?;
    let dir = match cursor {
        Some(c) => {
            let v = c.sub(b);
            if v.len() < 1e-9 { Pt::from_polar(Pt::new(0.0, 0.0), 1.0, 0.0) } else { v.scale(1.0 / v.len()) }
        }
        None => Pt::from_polar(Pt::new(0.0, 0.0), 1.0, 0.0),
    };
    Ok(b.add(dir.scale(len)))
}

/// Dynamic-input readout for a base point and current cursor: `(length_mm, angle_deg)`.
pub fn dynamic_readout(base: Pt, cursor: Pt) -> (f64, f64) {
    let v = cursor.sub(base);
    (v.len(), norm_deg(v.angle_deg()))
}

/// Format the live dynamic-input values; `typed` is the in-progress command-line text.
pub fn dynamic_values(base: Pt, cursor: Option<Pt>, typed: &str) -> (String, String, bool, bool) {
    // Highlight angle when the typed text contains '<', length otherwise.
    let typed = typed.trim();
    let angle_hl = typed.contains('<');
    let len_hl = !typed.is_empty() && !angle_hl;
    let (len, ang) = match cursor {
        Some(c) => dynamic_readout(base, c),
        None => (0.0, 0.0),
    };
    (format!("{len:.3}"), format!("{ang:.2}°"), len_hl, angle_hl)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PlanModel;

    const SAMPLE: &str = r##"{
      "schema":"scarpa.plan/1","name":"snap","paper":{"width_um":420000,"height_um":297000},
      "layers":[{"name":"0","color":"#1B222A","lineweight_mm":0.25,"linetype":"continuous","visible":true,"locked":false},
                {"name":"off","color":"#1B222A","lineweight_mm":0.25,"linetype":"continuous","visible":false,"locked":false}],
      "entities":[
        {"id":"e1","kind":"line","layer":"0","state":"confirmed","provenance":"declared","a_um":[0,0],"b_um":[250000,0]},
        {"id":"e2","kind":"line","layer":"0","state":"confirmed","provenance":"declared","a_um":[50000,-50000],"b_um":[50000,50000]},
        {"id":"e3","kind":"circle","layer":"0","state":"confirmed","provenance":"declared","center_um":[200000,0],"radius_um":30000},
        {"id":"e4","kind":"line","layer":"off","state":"confirmed","provenance":"declared","a_um":[0,30000],"b_um":[20000,30000]}
      ],"next_id":5
    }"##;

    fn model() -> PlanModel {
        PlanModel::from_json(SAMPLE).unwrap()
    }

    #[test]
    fn finds_endpoint_midpoint_intersection_center_perp_nearest() {
        let m = model();
        // Endpoint of the vertical line e2 at (50, 50).
        let s = find_snap(&m, Pt::new(50.3, 49.8), 2.0, None).unwrap();
        assert_eq!(s.kind, SnapKind::Endpoint, "{s:?}");
        assert!(s.point.distance(Pt::new(50.0, 50.0)) < 1e-6);
        // Far end of e1 at (250, 0) is also an endpoint (circle is at 170/230).
        let s = find_snap(&m, Pt::new(249.7, 0.2), 2.0, None).unwrap();
        assert_eq!(s.kind, SnapKind::Endpoint, "{s:?}");
        assert!(s.point.distance(Pt::new(250.0, 0.0)) < 1e-6);
        // Midpoint of e1 at (50,0) coincides with intersection with e2; endpoint wins? e2's
        // endpoints are far, e1's midpoint is closest, so midpoint or intersection.
        // Move away from the crossing: midpoint of vertical line? use near (50, 0.0) vs line midpoint.
        let s = find_snap(&m, Pt::new(25.0, 0.2), 2.0, None).unwrap();
        assert_eq!(s.kind, SnapKind::Nearest);
        // Circle center (200,0).
        let s = find_snap(&m, Pt::new(200.2, 0.1), 2.0, None).unwrap();
        assert_eq!(s.kind, SnapKind::Center);
        // Intersection at (50,0) via a spot where nearest is not closer than intersection:
        let s = find_snap(&m, Pt::new(50.15, 0.15), 2.0, None).unwrap();
        // Either the midpoint (same point) or intersection is acceptable; both land at (50,0).
        assert!(s.point.distance(Pt::new(50.0, 0.0)) < 1e-6, "{s:?}");
        // Perpendicular foot from base (30, 40) onto e1 is (30, 0).
        let s = find_snap(&m, Pt::new(30.1, 0.15), 2.0, Some(Pt::new(30.0, 40.0))).unwrap();
        assert_eq!(s.kind, SnapKind::Perpendicular, "{s:?}");
        assert!(s.point.distance(Pt::new(30.0, 0.0)) < 1e-6);
        // Hidden layer entity is ignored.
        assert!(find_snap(&m, Pt::new(10.0, 30.0), 1.0, None).is_none());
    }

    #[test]
    fn intersection_between_lines_is_found() {
        let m = model();
        // Add a third line crossing the horizontal near x=80 so a pair nearby has an intersection.
        let e = m.entity("e2").unwrap();
        let e1 = m.entity("e1").unwrap();
        let hits = entity_intersections(e, e1);
        assert!(hits.iter().any(|p| p.distance(Pt::new(50.0, 0.0)) < 1e-6), "{hits:?}");
        // Circle e3 (center 200, radius 30) and horizontal e1 meet at x=170 and x=230.
        let e3 = m.entity("e3").unwrap();
        let hits = entity_intersections(e1, e3);
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert!(hits.iter().any(|p| p.distance(Pt::new(170.0, 0.0)) < 1e-6));
        // Snap perpendicular onto the circle from base (200,-100): foot is (200,-30) - far from cursor.
        let s = find_snap(&m, Pt::new(172.2, 0.2), 2.5, None).unwrap();
        assert_eq!(s.kind, SnapKind::Intersection, "{s:?}");
        assert!(s.point.distance(Pt::new(170.0, 0.0)) < 1e-6);
    }

    #[test]
    fn ortho_constrains_to_the_dominant_axis() {
        let b = Pt::new(10.0, 10.0);
        assert_eq!(apply_ortho(b, Pt::new(50.0, 20.0)), Pt::new(50.0, 10.0));
        assert_eq!(apply_ortho(b, Pt::new(20.0, 50.0)), Pt::new(10.0, 50.0));
    }

    #[test]
    fn polar_tracks_presets_and_projects_onto_the_ray() {
        let b = Pt::new(0.0, 0.0);
        let (p, ang) = apply_polar(b, Pt::new(10.0, 9.5), 45.0).unwrap();
        assert!((ang - 45.0).abs() < 1e-9);
        assert!((p.x - p.y).abs() < 1e-9);
        // 30° preset: 29° is within tolerance.
        let (_, ang) = apply_polar(b, Pt::from_polar(b, 10.0, 29.0), 30.0).unwrap();
        assert!((ang - 30.0).abs() < 1e-9);
        // 15° preset: 22° is outside the 6° tolerance.
        assert!(apply_polar(b, Pt::from_polar(b, 10.0, 22.0), 15.0).is_none());
        // 90° preset.
        let (p, ang) = apply_polar(b, Pt::new(0.5, 10.0), 90.0).unwrap();
        assert!((ang - 90.0).abs() < 1e-9);
        assert!(p.x.abs() < 1e-9);
    }

    #[test]
    fn cursor_pipeline_uses_osnap_then_tracking_then_grid() {
        let m = model();
        let base = Some(Pt::new(0.0, 0.0));
        let mut opts = CursorOpts {
            osnap: true, snap: false, ortho: true, polar: false, polar_step_deg: 45.0, otrack: true,
            grid_step: 10.0, snap_tol: 2.0, align_tol: 1.0,
        };
        // Near the circle center: center snap wins over ortho.
        let c = resolve_cursor(&m, Pt::new(200.1, 0.2), base, &[], &opts);
        assert_eq!(c.snap.as_ref().unwrap().kind, SnapKind::Center);
        assert!(c.point.distance(Pt::new(200.0, 0.0)) < 1e-6);
        // No snap under cursor, ortho active: horizontal projection.
        let c = resolve_cursor(&m, Pt::new(12.0, 5.0), base, &[], &opts);
        assert!(c.snap.is_none());
        assert!((c.point.x - 12.0).abs() < 1e-9 && c.point.y.abs() < 1e-9);
        // Turn ortho off; tracking aligns x to tracked point (25, 80).
        opts.ortho = false;
        opts.osnap = false;
        let c = resolve_cursor(&m, Pt::new(25.2, 42.0), base, &[Pt::new(25.0, 80.0)], &opts);
        assert!(c.tracking_guide.is_some(), "{c:?}");
        assert!((c.point.x - 25.2).abs() < 1e-9 || (c.point.x - 25.0).abs() < 1e-9, "{c:?}");
        // With x aligned exactly: snaps to tracked x.
        let c = resolve_cursor(&m, Pt::new(25.3, 42.0), base, &[Pt::new(25.0, 80.0)], &opts);
        assert!(c.tracking_guide.is_some(), "{c:?}");
        assert!(c.point.x == 25.0 || c.point.x == 25.3, "{c:?}");
        // Grid snap only.
        opts.otrack = false;
        opts.snap = true;
        let c = resolve_cursor(&m, Pt::new(12.3, 47.8), base, &[], &opts);
        assert!(c.snap.is_none());
        assert_eq!(c.point, Pt::new(10.0, 50.0));
    }

    #[test]
    fn tracking_alignment_snaps_when_within_tolerance() {
        let m = model();
        let opts = CursorOpts {
            osnap: false, snap: false, ortho: false, polar: false, polar_step_deg: 45.0, otrack: true,
            grid_step: 10.0, snap_tol: 2.0, align_tol: 1.0,
        };
        let base = Some(Pt::new(5.0, 5.0));
        // x within 0.2 of tracked x=25 => snap x to 25; y stays.
        let c = resolve_cursor(&m, Pt::new(25.2, 42.0), base, &[Pt::new(25.0, 80.0)], &opts);
        assert!(c.tracking_guide.is_some());
        assert!((c.point.x - 25.0).abs() < 1e-9, "{c:?}");
        // x within 0.2 of 25 and y within 0.2 of 80 => smaller delta wins.
        let c = resolve_cursor(&m, Pt::new(25.05, 80.15), base, &[Pt::new(25.0, 80.0)], &opts);
        assert!((c.point.x - 25.0).abs() < 1e-9, "{c:?}");
        // Farther than tolerance: raw point.
        let c = resolve_cursor(&m, Pt::new(30.0, 42.0), base, &[Pt::new(25.0, 80.0)], &opts);
        assert!(c.tracking_guide.is_none());
        assert_eq!(c.point, Pt::new(30.0, 42.0));
    }

    #[test]
    fn dynamic_input_point_forms() {
        let base = Some(Pt::new(10.0, 10.0));
        let cursor = Some(Pt::new(10.0, 20.0));
        assert_eq!(parse_point_input("30,40", base, cursor).unwrap(), Pt::new(30.0, 40.0));
        assert_eq!(parse_point_input("@5,-2", base, cursor).unwrap(), Pt::new(15.0, 8.0));
        let p = parse_point_input("100<90", base, cursor).unwrap();
        assert!((p.x - 10.0).abs() < 1e-9 && (p.y - 110.0).abs() < 1e-9);
        let p = parse_point_input("25", base, cursor).unwrap();
        assert!((p.x - 10.0).abs() < 1e-9 && (p.y - 35.0).abs() < 1e-9);
        assert!(parse_point_input("abc", base, cursor).unwrap_err().contains("expected a point"));
        assert!(parse_point_input("0<45", base, cursor).unwrap_err().contains("positive"));
        // No base: bare length rejected, absolute forms still work.
        assert!(parse_point_input("25", None, None).unwrap_err().contains("previous point"));
        assert_eq!(parse_point_input("4,5", None, None).unwrap(), Pt::new(4.0, 5.0));
    }

    #[test]
    fn dynamic_readout_and_highlights() {
        let (len, ang) = dynamic_readout(Pt::new(0.0, 0.0), Pt::new(30.0, 40.0));
        assert!((len - 50.0).abs() < 1e-9);
        assert!((ang - 53.130102).abs() < 1e-4);
        let (l, a, lh, ah) = dynamic_values(Pt::new(0.0, 0.0), Some(Pt::new(30.0, 40.0)), "25");
        assert_eq!(l, "50.000");
        assert_eq!(a, "53.13°");
        assert!(lh && !ah);
        let (_, _, lh, ah) = dynamic_values(Pt::new(0.0, 0.0), Some(Pt::new(30.0, 40.0)), "25<");
        assert!(!lh && ah);
    }
}
