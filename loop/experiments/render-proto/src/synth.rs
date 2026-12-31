//! Deterministic synthetic plans: a hand-laid A3 demo sheet and seeded
//! large synthetic plans for benchmarking.

use crate::display::arc_chords_for;
use crate::plan::{Entity, Layer, Paper, Plan};

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed)
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.f64()
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }
}

fn layer(name: &str, color: &str, lineweight_mm: f64, linetype: &str) -> Layer {
    Layer {
        name: name.to_string(),
        color: color.to_string(),
        lineweight_mm,
        linetype: linetype.to_string(),
        visible: true,
        locked: false,
    }
}

fn base_entity(id: &str, kind: &str, layer: &str, state: &str) -> Entity {
    Entity {
        id: id.to_string(),
        kind: kind.to_string(),
        layer: layer.to_string(),
        state: state.to_string(),
        provenance: "declared".to_string(),
        sensed_id: String::new(),
        residual_um: 0.0,
        confidence: 1.0,
        ..Default::default()
    }
}

fn um(v_mm: f64) -> i64 {
    (v_mm * 1000.0).round() as i64
}

fn pt_um(p_mm: [f64; 2]) -> [i64; 2] {
    [um(p_mm[0]), um(p_mm[1])]
}

fn line(id: &str, layer: &str, state: &str, a_mm: [f64; 2], b_mm: [f64; 2]) -> Entity {
    let mut e = base_entity(id, "line", layer, state);
    e.a_um = pt_um(a_mm);
    e.b_um = pt_um(b_mm);
    e
}

fn polyline(id: &str, layer: &str, state: &str, pts_mm: &[[f64; 2]], closed: bool) -> Entity {
    let mut e = base_entity(id, "polyline", layer, state);
    e.points_um = pts_mm.iter().map(|p| pt_um(*p)).collect();
    e.closed = closed;
    e
}

fn closed_rect(id: &str, layer: &str, state: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> Entity {
    polyline(id, layer, state, &[[x0, y0], [x1, y0], [x1, y1], [x0, y1]], true)
}

fn arc(id: &str, layer: &str, state: &str, center_mm: [f64; 2], r_mm: f64, start_deg: f64, sweep_deg: f64) -> Entity {
    let mut e = base_entity(id, "arc", layer, state);
    e.center_um = pt_um(center_mm);
    e.radius_um = um(r_mm);
    e.start_mdeg = (start_deg * 1000.0).round() as i64;
    e.sweep_mdeg = (sweep_deg * 1000.0).round() as i64;
    e
}

fn circle(id: &str, layer: &str, state: &str, center_mm: [f64; 2], r_mm: f64) -> Entity {
    let mut e = base_entity(id, "circle", layer, state);
    e.center_um = pt_um(center_mm);
    e.radius_um = um(r_mm);
    e
}

fn text(id: &str, layer: &str, state: &str, pos_mm: [f64; 2], height_mm: f64, rot_deg: f64, s: &str) -> Entity {
    let mut e = base_entity(id, "text", layer, state);
    e.position_um = pt_um(pos_mm);
    e.height_um = um(height_mm);
    e.rotation_mdeg = (rot_deg * 1000.0).round() as i64;
    e.text = s.to_string();
    e
}

/// Fill a closed polyline (proto-only `fill` extension, not part of
/// `scarpa.plan/1`).
fn filled_rect(id: &str, layer: &str, state: &str, x0: f64, y0: f64, x1: f64, y1: f64, fill_hex: &str) -> Entity {
    let mut e = closed_rect(id, layer, state, x0, y0, x1, y1);
    e.fill = Some(fill_hex.to_string());
    e
}

fn finish(name: &str, paper: Paper, layers: Vec<Layer>, entities: Vec<Entity>) -> Plan {
    Plan {
        schema: "scarpa.plan/1".to_string(),
        name: name.to_string(),
        paper,
        layers,
        next_id: entities.len() as i64 + 1,
        entities,
    }
}

/// Hand-laid A3 demo sheet (420 x 297 mm): double-line walls, partitions
/// with door gaps, door arcs, fixtures, proportions-rough furniture, room
/// labels, tinted fills and a proposed overlay (dashed #7C3AED).
pub fn demo_plan() -> Plan {
    let layers = vec![
        layer("fills", "#D8E3DD", 0.13, "continuous"),
        layer("walls", "#1B222A", 0.35, "continuous"),
        layer("partitions", "#33414D", 0.25, "continuous"),
        layer("doors", "#2F6F5E", 0.25, "continuous"),
        layer("fixtures", "#3F6C8A", 0.18, "continuous"),
        layer("annotations", "#4B5563", 0.18, "continuous"),
    ];
    let mut es: Vec<Entity> = Vec::new();
    let mut id = 0usize;
    let mut next = || {
        id += 1;
        format!("e{id}")
    };

    // --- tinted fills (drawn first: layer "fills" is first in layer order) --
    es.push(filled_rect(&next(), "fills", "confirmed", 161.0, 53.0, 277.0, 100.0, "#E7EEE9"));
    es.push(filled_rect(&next(), "fills", "confirmed", 42.0, 51.0, 84.0, 97.0, "#E9EDF4"));
    es.push(filled_rect(&next(), "fills", "confirmed", 158.0, 155.0, 278.0, 232.0, "#F2EFE6"));

    // --- walls ---------------------------------------------------------------
    es.push(closed_rect(&next(), "walls", "confirmed", 30.0, 40.0, 290.0, 245.0));
    es.push(closed_rect(&next(), "walls", "confirmed", 37.0, 47.0, 283.0, 238.0));

    // --- partitions (0.25 mm) ------------------------------------------------
    es.push(line(&next(), "partitions", "confirmed", [37.0, 150.0], [62.0, 150.0]));
    es.push(line(&next(), "partitions", "confirmed", [84.0, 150.0], [146.0, 150.0]));
    es.push(line(&next(), "partitions", "confirmed", [150.0, 47.0], [150.0, 168.0]));
    es.push(line(&next(), "partitions", "confirmed", [150.0, 190.0], [150.0, 238.0]));
    es.push(line(&next(), "partitions", "confirmed", [150.0, 110.0], [283.0, 110.0]));

    // --- doors: arc + open leaf ---------------------------------------------
    es.push(arc(&next(), "doors", "confirmed", [62.0, 150.0], 22.0, 0.0, -90.0));
    es.push(line(&next(), "doors", "confirmed", [62.0, 150.0], [62.0, 128.0]));
    es.push(arc(&next(), "doors", "confirmed", [150.0, 168.0], 22.0, 90.0, -90.0));
    es.push(line(&next(), "doors", "confirmed", [150.0, 168.0], [172.0, 168.0]));

    // --- fixtures (0.18 mm) --------------------------------------------------
    // dining table + chairs (top-left room)
    es.push(circle(&next(), "fixtures", "confirmed", [95.0, 195.0], 17.0));
    es.push(circle(&next(), "fixtures", "confirmed", [72.0, 195.0], 4.0));
    es.push(circle(&next(), "fixtures", "confirmed", [118.0, 195.0], 4.0));
    es.push(circle(&next(), "fixtures", "confirmed", [95.0, 172.0], 4.0));
    es.push(circle(&next(), "fixtures", "confirmed", [95.0, 218.0], 4.0));
    // kitchen counter, sink, burners (bottom-right)
    es.push(closed_rect(&next(), "fixtures", "confirmed", 160.0, 52.0, 278.0, 62.0));
    es.push(circle(&next(), "fixtures", "confirmed", [200.0, 57.0], 3.4));
    es.push(circle(&next(), "fixtures", "confirmed", [240.0, 57.0], 3.2));
    es.push(circle(&next(), "fixtures", "confirmed", [248.0, 57.0], 3.2));
    // bath: toilet + shower tray
    es.push(circle(&next(), "fixtures", "confirmed", [50.0, 57.0], 4.0));
    es.push(closed_rect(&next(), "fixtures", "confirmed", 46.0, 64.0, 54.0, 70.0));
    es.push(closed_rect(&next(), "fixtures", "confirmed", 64.0, 52.0, 80.0, 68.0));
    es.push(circle(&next(), "fixtures", "confirmed", [72.0, 60.0], 1.5));
    // living: sofa
    es.push(closed_rect(&next(), "fixtures", "confirmed", 45.0, 78.0, 86.0, 98.0));
    es.push(closed_rect(&next(), "fixtures", "confirmed", 48.0, 81.0, 83.0, 93.0));
    // bedroom: bed + pillows + throw line
    es.push(closed_rect(&next(), "fixtures", "confirmed", 180.0, 160.0, 252.0, 224.0));
    es.push(closed_rect(&next(), "fixtures", "confirmed", 184.0, 214.0, 204.0, 222.0));
    es.push(closed_rect(&next(), "fixtures", "confirmed", 228.0, 214.0, 248.0, 222.0));
    es.push(line(&next(), "fixtures", "confirmed", [180.0, 184.0], [252.0, 184.0]));

    // --- annotations (5x7 placeholder font) ---------------------------------
    es.push(text(&next(), "annotations", "confirmed", [30.0, 271.0], 6.0, 0.0, "PAPER LOOP - A3 DEMO PLAN"));
    es.push(text(&next(), "annotations", "confirmed", [30.0, 263.0], 2.8, 0.0, "SCALE 1:1 - PAPER MM - 127 DPI (5 PX/MM)"));
    es.push(text(&next(), "annotations", "confirmed", [30.0, 256.5], 2.8, 0.0, "CONFIRMED SOLID - PROPOSED DASHED #7C3AED"));
    es.push(text(&next(), "annotations", "confirmed", [168.0, 84.0], 4.0, 0.0, "KITCHEN"));
    es.push(text(&next(), "annotations", "confirmed", [46.0, 112.0], 4.0, 0.0, "LIVING"));
    es.push(text(&next(), "annotations", "confirmed", [44.0, 226.0], 4.0, 0.0, "DINING"));
    es.push(text(&next(), "annotations", "confirmed", [184.0, 230.0], 4.0, 0.0, "BEDROOM"));
    es.push(text(&next(), "annotations", "confirmed", [46.0, 88.0], 3.2, 0.0, "BATH"));
    es.push(text(&next(), "annotations", "confirmed", [158.0, 102.0], 3.2, 0.0, "GALLEY"));
    es.push(text(&next(), "annotations", "confirmed", [296.0, 44.0], 2.8, 0.0, "SHEET 1 OF 1"));

    // --- PROPOSED overlay (drawn last, dashed #7C3AED) ----------------------
    es.push(polyline(&next(), "walls", "proposed", &[[150.0, 150.0], [283.0, 150.0]], false));
    es.push(line(&next(), "walls", "proposed", [222.0, 110.0], [222.0, 150.0]));
    es.push(arc(&next(), "doors", "proposed", [222.0, 150.0], 18.0, 180.0, 90.0));
    es.push(line(&next(), "doors", "proposed", [222.0, 150.0], [204.0, 150.0]));
    es.push(circle(&next(), "walls", "proposed", [264.0, 200.0], 6.0));
    es.push(text(&next(), "annotations", "proposed", [224.0, 128.0], 3.0, 0.0, "NEW WALL"));
    es.push(polyline(&next(), "partitions", "proposed", &[[168.0, 166.0], [208.0, 166.0], [208.0, 200.0]], false));

    finish("paper-loop-demo", Paper { width_um: 420_000, height_um: 297_000 }, layers, es)
}

/// Deterministic large synthetic plan whose flattened stroke count is exactly
/// `segments` at the given `px_per_mm` (arc chord counts depend on the DPI, so
/// the plan is tuned to the view it will be benchmarked at).
pub fn synth_plan(segments: usize, paper_w_um: i64, paper_h_um: i64, px_per_mm: f64, seed: u64) -> Plan {
    let segments = segments.max(16);
    let w_mm = paper_w_um as f64 / 1000.0;
    let h_mm = paper_h_um as f64 / 1000.0;
    let margin = 6.0f64;
    let mut rng = Rng::new(seed);
    let ls = (20_000.0 / segments as f64).sqrt().clamp(0.35, 1.0);

    let layers = vec![
        layer("fills", "#DDE5E0", 0.13, "continuous"),
        layer("walls", "#1B222A", 0.35, "continuous"),
        layer("partitions", "#33414D", 0.25, "continuous"),
        layer("fixtures", "#3F6C8A", 0.18, "continuous"),
        layer("doors", "#2F6F5E", 0.25, "continuous"),
        layer("annotations", "#4B5563", 0.18, "continuous"),
    ];

    let mut es: Vec<Entity> = Vec::new();
    let mut id = 0usize;
    let mut next = || {
        id += 1;
        format!("e{id}")
    };
    let mut budget = segments;

    // fills: each closed rect = 4 outline segments + 1 fill primitive
    let n_fills = (segments / 1000).clamp(1, 16).min(budget / 4);
    let fill_w = 18.0 + 10.0 * ls;
    let fill_h = 12.0 + 8.0 * ls;
    for _ in 0..n_fills {
        let x = rng.range(margin, w_mm - margin - fill_w);
        let y = rng.range(margin, h_mm - margin - fill_h);
        es.push(filled_rect(&next(), "fills", "confirmed", x, y, x + fill_w, y + fill_h, "#E3EAE6"));
        budget -= 4;
    }

    // texts (no stroke budget; fills only)
    let vocab = [
        "KITCHEN", "LIVING", "BED", "BATH", "HALL", "STORE", "WC", "OFFICE", "A-01", "A-02", "+3.50", "CHECK",
    ];
    let n_texts = (segments / 500).clamp(1, 50);
    for _ in 0..n_texts {
        let x = rng.range(margin, w_mm - margin - 24.0);
        let y = rng.range(margin, h_mm - margin - 5.0);
        let s = vocab[rng.below(vocab.len())];
        let rot = if rng.below(6) == 0 { 90.0 } else { 0.0 };
        es.push(text(&next(), "annotations", "confirmed", [x, y], 3.5, rot, s));
    }

    // proposed dashed lines (~8% of the stroke-primitive budget; each line
    // expands into several dash capsules, so deduct the emitted pieces)
    let prop_goal = ((segments * 8) / 100).max(1);
    let mut prop_done = 0usize;
    let mut prop_guard = 0usize;
    while prop_done < prop_goal && prop_guard < prop_goal * 8 + 64 {
        prop_guard += 1;
        let a = [rng.range(margin, w_mm - margin), rng.range(margin, h_mm - margin)];
        let ang = rng.range(0.0, std::f64::consts::TAU);
        let len = rng.range(6.0, 20.0) * ls;
        let b = [
            (a[0] + ang.cos() * len).clamp(margin, w_mm - margin),
            (a[1] + ang.sin() * len).clamp(margin, h_mm - margin),
        ];
        // mirror emit_path: coordinates are rounded to integer µm and then
        // mapped to px, so compute the piece count from the same values
        let a_px = [um(a[0]) as f64 * px_per_mm / 1000.0, um(a[1]) as f64 * px_per_mm / 1000.0];
        let b_px = [um(b[0]) as f64 * px_per_mm / 1000.0, um(b[1]) as f64 * px_per_mm / 1000.0];
        let len_px = (b_px[0] - a_px[0]).hypot(b_px[1] - a_px[1]);
        let pieces = crate::display::dash_pieces_for_straight(len_px, px_per_mm);
        if pieces == 0 || pieces > budget.saturating_sub(8) {
            continue;
        }
        es.push(line(&next(), "doors", "proposed", a, b));
        budget -= pieces;
        prop_done += 1;
    }

    // arcs + circles: ~6% of budget, exact chord accounting
    let arc_reserve = (segments * 6 / 100).max(8).min(budget.saturating_sub(8));
    let mut arc_used = 0usize;
    let mut guard = 0;
    while arc_used + 12 <= arc_reserve && guard < 100_000 {
        guard += 1;
        let r_mm = rng.range(3.0, 16.0) * ls.max(0.6);
        let center = [rng.range(margin + r_mm, w_mm - margin - r_mm), rng.range(margin + r_mm, h_mm - margin - r_mm)];
        let start = rng.range(0.0, 360.0);
        let sweep = rng.range(30.0, 140.0) * if rng.below(2) == 0 { 1.0 } else { -1.0 };
        let chords = arc_chords_for(r_mm * 1000.0, sweep, px_per_mm);
        if arc_used + chords > arc_reserve {
            continue;
        }
        es.push(arc(&next(), "doors", "confirmed", center, r_mm, start, sweep));
        arc_used += chords;
    }
    budget -= arc_used;

    // a few full circles
    let circle_reserve = (segments * 2 / 100).max(0).min(budget.saturating_sub(4));
    let mut circle_used = 0usize;
    guard = 0;
    while guard < 10_000 {
        guard += 1;
        let r_mm = rng.range(4.0, 14.0) * ls.max(0.6);
        let chords = arc_chords_for(r_mm * 1000.0, 360.0, px_per_mm);
        if circle_used + chords > circle_reserve {
            break;
        }
        let center = [rng.range(margin + r_mm, w_mm - margin - r_mm), rng.range(margin + r_mm, h_mm - margin - r_mm)];
        es.push(circle(&next(), "fixtures", "confirmed", center, r_mm));
        circle_used += chords;
        if circle_used > 0 && guard > 4 {
            break;
        }
    }
    budget -= circle_used;

    // polylines: ~20% of remaining budget, 2..4 new segments each
    let poly_budget = (budget * 20) / 100;
    let mut poly_used = 0usize;
    while budget >= 2 && poly_used + 2 <= poly_budget {
        let k = 2 + rng.below(3); // new segments
        if k > budget {
            break;
        }
        let mut p = [rng.range(margin, w_mm - margin), rng.range(margin, h_mm - margin)];
        let mut dir: f64 = if rng.below(2) == 0 { 0.0 } else { 90.0 };
        let mut pts = vec![p];
        for i in 0..k {
            if i > 0 {
                dir += if rng.below(2) == 0 { 90.0 } else { -90.0 };
            }
            let len = rng.range(3.0, 10.0) * ls;
            let (dx, dy) = (dir.to_radians().cos() * len, dir.to_radians().sin() * len);
            let q = [(p[0] + dx).clamp(margin, w_mm - margin), (p[1] + dy).clamp(margin, h_mm - margin)];
            pts.push(q);
            p = q;
        }
        es.push(polyline(&next(), "partitions", "confirmed", &pts, false));
        budget -= k;
        poly_used += k;
    }

    // remaining: line segments (60% axis-aligned walls/partitions, 40% diagonals)
    let mut remaining = budget;
    let mut guard_lines = 0usize;
    while remaining > 0 && guard_lines < segments * 4 {
        guard_lines += 1;
        let diag = rng.below(10) < 4;
        let a = [rng.range(margin, w_mm - margin), rng.range(margin, h_mm - margin)];
        let (ang, len) = if diag {
            (rng.range(0.0, std::f64::consts::TAU), rng.range(3.0, 10.0) * ls)
        } else if rng.below(2) == 0 {
            (0.0, rng.range(4.0, 18.0) * ls)
        } else {
            (std::f64::consts::FRAC_PI_2, rng.range(4.0, 18.0) * ls)
        };
        let b = [
            (a[0] + ang.cos() * len).clamp(margin, w_mm - margin),
            (a[1] + ang.sin() * len).clamp(margin, h_mm - margin),
        ];
        let layer = if diag {
            "fixtures"
        } else if rng.below(3) == 0 {
            "walls"
        } else {
            "partitions"
        };
        es.push(line(&next(), layer, "confirmed", a, b));
        remaining -= 1;
    }

    finish(&format!("synthetic-{segments}"), Paper { width_um: paper_w_um, height_um: paper_h_um }, layers, es)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{build_display_list, View};

    #[test]
    fn synthetic_plan_hits_segment_budget_exactly() {
        let view = View::from_size(400_000, 280_000, 2000, 1400);
        for &n in &[1_000usize, 10_000, 100_000] {
            let plan = synth_plan(n, 400_000, 280_000, view.px_per_mm, 42);
            let dl = build_display_list(&plan, &view);
            assert_eq!(dl.stats.strokes, n, "target {n}");
            assert!(dl.stats.dash_pieces > 0, "proposed dashes present");
            assert!(dl.stats.texts > 0, "texts present");
            assert!(dl.stats.fills > 0, "fills present");
        }
    }

    #[test]
    fn synthetic_plan_is_deterministic() {
        let a = serde_json::to_string(&synth_plan(1000, 400_000, 280_000, 5.0, 7)).unwrap();
        let b = serde_json::to_string(&synth_plan(1000, 400_000, 280_000, 5.0, 7)).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn demo_plan_roundtrips_through_json() {
        let plan = demo_plan();
        let s = serde_json::to_string(&plan).unwrap();
        let back = crate::plan::parse_plan(&s).unwrap();
        assert_eq!(back.entities.len(), plan.entities.len());
        assert!(back.entities.iter().any(|e| e.state == "proposed"));
        assert!(back.entities.iter().any(|e| e.kind == "arc"));
        assert!(back.entities.iter().any(|e| e.kind == "circle"));
        assert!(back.entities.iter().any(|e| e.kind == "text"));
    }
}
