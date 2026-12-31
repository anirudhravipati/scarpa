//! Small drafting helpers shared by the studies: glazing bands, door swings,
//! arrows and grid bubbles. Everything is authored in paper millimetres.

use crate::sheet::{polar, Sheet};

/// Horizontal ribbon window / glazing band filling a wall gap a..b at y = yc.
pub fn window_h(s: &mut Sheet, a: f64, b: f64, yc: f64) {
    window_h_at(s, a, b, yc, 0.55);
}

/// Horizontal glazing band with an explicit half-offset from the wall centre.
pub fn window_h_at(s: &mut Sheet, a: f64, b: f64, yc: f64, half: f64) {
    s.line("openings", (a, yc - half), (b, yc - half));
    s.line("openings", (a, yc + half), (b, yc + half));
    let n = ((b - a) / 9.0).round() as i32;
    for i in 1..n {
        let x = a + (b - a) * i as f64 / n as f64;
        s.line("openings", (x, yc - half), (x, yc + half));
    }
}

/// Vertical ribbon window / glazing band filling a wall gap a..b at x = xc.
pub fn window_v(s: &mut Sheet, a: f64, b: f64, xc: f64) {
    window_v_at(s, a, b, xc, 0.55);
}

pub fn window_v_at(s: &mut Sheet, a: f64, b: f64, xc: f64, half: f64) {
    s.line("openings", (xc - half, a), (xc - half, b));
    s.line("openings", (xc + half, a), (xc + half, b));
    let n = ((b - a) / 9.0).round() as i32;
    for i in 1..n {
        let y = a + (b - a) * i as f64 / n as f64;
        s.line("openings", (xc - half, y), (xc + half, y));
    }
}

/// Single door in a horizontal wall gap x1..x2 at y = yc. The leaf is hinged
/// at (x1, yc) and swings to the +Y side when `up`, else to the -Y side.
pub fn door_h(s: &mut Sheet, x1: f64, x2: f64, yc: f64, up: bool) {
    let w = x2 - x1;
    let side = if up { 1.0 } else { -1.0 };
    s.line("openings", (x1, yc), (x1, yc + side * w));
    let (start, sweep) = if up { (0.0, 90.0) } else { (-90.0, 90.0) };
    s.arc("openings", (x1, yc), w, start, sweep);
}

/// Single door in a vertical wall gap y1..y2 at x = xc. The leaf is hinged
/// at (xc, y1) and swings to the +X side when `east`, else to the -X side.
pub fn door_v(s: &mut Sheet, y1: f64, y2: f64, xc: f64, east: bool) {
    let w = y2 - y1;
    let side = if east { 1.0 } else { -1.0 };
    s.line("openings", (xc, y1), (xc + side * w, y1));
    let start = if east { 0.0 } else { 90.0 };
    s.arc("openings", (xc, y1), w, start, 90.0);
}

/// Double door in a horizontal wall gap x1..x2 at y = yc.
pub fn double_door_h(s: &mut Sheet, x1: f64, x2: f64, yc: f64, up: bool) {
    let half = (x2 - x1) / 2.0;
    let side = if up { 1.0 } else { -1.0 };
    // left leaf hinged at x1
    s.line("openings", (x1, yc), (x1, yc + side * half));
    let (start_l, sweep_l) = if up { (0.0, 90.0) } else { (-90.0, 90.0) };
    s.arc("openings", (x1, yc), half, start_l, sweep_l);
    // right leaf hinged at x2, closed leaf points west (180 deg)
    s.line("openings", (x2, yc), (x2, yc + side * half));
    let (start_r, sweep_r) = if up { (90.0, 90.0) } else { (180.0, 90.0) };
    s.arc("openings", (x2, yc), half, start_r, sweep_r);
}

/// Straight arrow from `from` to `to` with a two-stroke head at `to`.
pub fn arrow(s: &mut Sheet, layer: &str, from: (f64, f64), to: (f64, f64), head: f64) {
    s.line(layer, from, to);
    let ang = (to.1 - from.1).atan2(to.0 - from.0).to_degrees();
    for sign in [-1.0_f64, 1.0] {
        let p = polar(to, head, ang + 180.0 + sign * 24.0);
        s.line(layer, to, p);
    }
}

/// Circular grid bubble with a centred label, drawn on the `grid` layer.
pub fn bubble(s: &mut Sheet, center: (f64, f64), r: f64, label: &str, text_h: f64) {
    s.circle("grid", center, r);
    s.text_c("grid", center, text_h, label);
}

/// Circle with an inner ring and a centre dot: column, tree, basin or well.
pub fn ringed_circle(s: &mut Sheet, layer: &str, center: (f64, f64), r: f64, r_inner: f64) {
    s.circle(layer, center, r);
    if r_inner > 0.0 {
        s.circle(layer, center, r_inner);
    }
}

/// Short radial ticks around a circle (clock marks on a basin or tree).
pub fn radial_ticks(
    s: &mut Sheet,
    layer: &str,
    center: (f64, f64),
    r1: f64,
    r2: f64,
    start_deg: f64,
    count: i32,
) {
    for i in 0..count {
        let a = start_deg + 360.0 * i as f64 / count as f64;
        s.line(layer, polar(center, r1, a), polar(center, r2, a));
    }
}
