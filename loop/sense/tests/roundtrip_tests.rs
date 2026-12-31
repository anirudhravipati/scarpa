//! Synthetic → raster sensor round-trip, calibration honesty, determinism and malformed PNG tests.

use std::sync::OnceLock;

use scarpa_sense::image::{sense_png, ImageOptions, NOMINAL_RESIDUAL_UM};
use scarpa_sense::schema::{Calibration, Entity, EntityKind, SensedDrawing, SourceKind};
use scarpa_sense::synthetic::{generate, SyntheticOptions};
use scarpa_sense::SenseError;

const PAPER_297: (i64, i64) = (297_000, 210_000);
/// Endpoint tolerance for matching a truth line to a sensed line (mm).
const LINE_ENDPOINT_TOL_MM: f64 = 2.0;
/// Angle tolerance for line matching (degrees).
const LINE_ANGLE_TOL_DEG: f64 = 2.0;
/// Precision / recall sampling tolerance for all geometry classes (mm).
const SHAPE_TOL_MM: f64 = 1.5;
/// Upper bound on per-entity residual for clean/skewed/noisy synthetic sheets (µm).
const RESIDUAL_BOUND_UM: f64 = 1000.0;

struct Scenario {
    png: Vec<u8>,
    truth: SensedDrawing,
    truth_json: String,
    sensed: SensedDrawing,
    sensed_json: String,
}

fn scenario(skew: f64, noise: u8) -> Scenario {
    let out = generate(
        &SyntheticOptions { skew_deg: skew, noise, ..SyntheticOptions::default() },
        "sheet.png",
    )
    .unwrap();
    let sensed = sense_png(
        &out.png_bytes,
        "sheet.png",
        &ImageOptions { paper_um: Some(PAPER_297), max_res: None },
    )
    .unwrap();
    let sensed_json = sensed.to_json().unwrap();
    Scenario { png: out.png_bytes, truth: out.truth, truth_json: out.truth_json, sensed, sensed_json }
}

struct Scenarios {
    clean: Scenario,
    skew_pos: Scenario,
    skew_neg: Scenario,
    noisy: Scenario,
    skew_noisy: Scenario,
}

fn scenarios() -> &'static Scenarios {
    static CELL: OnceLock<Scenarios> = OnceLock::new();
    CELL.get_or_init(|| Scenarios {
        clean: scenario(0.0, 0),
        skew_pos: scenario(6.0, 0),
        skew_neg: scenario(-7.0, 0),
        noisy: scenario(0.0, 100),
        skew_noisy: scenario(-7.0, 100),
    })
}

#[derive(Clone, Copy, Debug)]
struct P {
    x: f64,
    y: f64,
}

fn p_um(a: [i64; 2]) -> P {
    P { x: a[0] as f64 / 1000.0, y: a[1] as f64 / 1000.0 }
}

fn dist(a: P, b: P) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn seg_dist(p: P, a: P, b: P) -> f64 {
    let vx = b.x - a.x;
    let vy = b.y - a.y;
    let l2 = vx * vx + vy * vy;
    if l2 <= 1e-18 {
        return dist(p, a);
    }
    let t = (((p.x - a.x) * vx + (p.y - a.y) * vy) / l2).clamp(0.0, 1.0);
    dist(p, P { x: a.x + t * vx, y: a.y + t * vy })
}

fn polyline_dist(pts: &[P], closed: bool, p: P) -> f64 {
    let mut best = f64::INFINITY;
    for w in pts.windows(2) {
        best = best.min(seg_dist(p, w[0], w[1]));
    }
    if closed && pts.len() >= 2 {
        best = best.min(seg_dist(p, pts[pts.len() - 1], pts[0]));
    }
    best
}

fn arc_point(c: P, r: f64, deg: f64) -> P {
    let a = deg.to_radians();
    P { x: c.x + r * a.cos(), y: c.y + r * a.sin() }
}

fn entity_distance(e: &Entity, p: P) -> f64 {
    match e.kind {
        EntityKind::Line => seg_dist(p, p_um(e.a_um.unwrap()), p_um(e.b_um.unwrap())),
        EntityKind::Polyline => {
            let pts: Vec<P> = e.points_um.as_ref().unwrap().iter().map(|&q| p_um(q)).collect();
            polyline_dist(&pts, e.closed.unwrap_or(false), p)
        }
        EntityKind::Arc => {
            let c = p_um(e.center_um.unwrap());
            let r = e.radius_um.unwrap() as f64 / 1000.0;
            let start = e.start_mdeg.unwrap() as f64 / 1000.0;
            let sweep = e.sweep_mdeg.unwrap() as f64 / 1000.0;
            let dx = p.x - c.x;
            let dy = p.y - c.y;
            let d = dx.hypot(dy);
            let delta = (dy.atan2(dx).to_degrees() - start).rem_euclid(360.0);
            if sweep >= 360.0 || delta <= sweep {
                (d - r).abs()
            } else {
                dist(p, arc_point(c, r, start)).min(dist(p, arc_point(c, r, start + sweep)))
            }
        }
        EntityKind::Circle => {
            let c = p_um(e.center_um.unwrap());
            let r = e.radius_um.unwrap() as f64 / 1000.0;
            ((p.x - c.x).hypot(p.y - c.y) - r).abs()
        }
        EntityKind::Text => f64::INFINITY,
        // The raster sensor never emits ellipse/spline; these arms keep the test helper
        // exhaustive without changing the synthetic round-trip assertions.
        EntityKind::Ellipse | EntityKind::Spline => f64::INFINITY,
    }
}

fn min_dist_to_entities(p: P, ents: &[Entity]) -> f64 {
    ents.iter().map(|e| entity_distance(e, p)).fold(f64::INFINITY, f64::min)
}

fn sample_segment(a: P, b: P, out: &mut Vec<P>) {
    let len = dist(a, b);
    let n = (len / 0.25).ceil().max(1.0) as usize;
    for i in 0..=n {
        let t = i as f64 / n as f64;
        out.push(P { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
    }
}

fn sample_entity(e: &Entity) -> Vec<P> {
    let mut out = Vec::new();
    match e.kind {
        EntityKind::Line => sample_segment(p_um(e.a_um.unwrap()), p_um(e.b_um.unwrap()), &mut out),
        EntityKind::Polyline => {
            let pts: Vec<P> = e.points_um.as_ref().unwrap().iter().map(|&q| p_um(q)).collect();
            for w in pts.windows(2) {
                sample_segment(w[0], w[1], &mut out);
            }
            if e.closed == Some(true) && pts.len() >= 2 {
                sample_segment(pts[pts.len() - 1], pts[0], &mut out);
            }
        }
        EntityKind::Arc => {
            let c = p_um(e.center_um.unwrap());
            let r = e.radius_um.unwrap() as f64 / 1000.0;
            let start = e.start_mdeg.unwrap() as f64 / 1000.0;
            let sweep = e.sweep_mdeg.unwrap() as f64 / 1000.0;
            let n = ((r * sweep.to_radians()) / 0.25).ceil().max(2.0) as usize;
            for i in 0..=n {
                out.push(arc_point(c, r, start + sweep * i as f64 / n as f64));
            }
        }
        EntityKind::Circle => {
            let c = p_um(e.center_um.unwrap());
            let r = e.radius_um.unwrap() as f64 / 1000.0;
            let n = ((std::f64::consts::TAU * r) / 0.25).ceil().max(8.0) as usize;
            for i in 0..n {
                out.push(arc_point(c, r, 360.0 * i as f64 / n as f64));
            }
        }
        EntityKind::Text => {}
        EntityKind::Ellipse | EntityKind::Spline => {}
    }
    out
}

#[derive(Debug)]
struct LineStats {
    truth_lines: usize,
    sensed_lines: usize,
    matched: usize,
    max_endpoint_mm: f64,
    max_angle_deg: f64,
}

impl LineStats {
    fn recall(&self) -> f64 {
        self.matched as f64 / self.truth_lines as f64
    }
    fn precision(&self) -> f64 {
        if self.sensed_lines == 0 {
            0.0
        } else {
            self.matched as f64 / self.sensed_lines as f64
        }
    }
}

fn line_stats(truth: &SensedDrawing, sensed: &SensedDrawing) -> LineStats {
    let t_lines: Vec<&Entity> = truth.entities.iter().filter(|e| e.kind == EntityKind::Line).collect();
    let s_lines: Vec<&Entity> = sensed.entities.iter().filter(|e| e.kind == EntityKind::Line).collect();
    let mut used = vec![false; s_lines.len()];
    let mut matched = 0usize;
    let mut max_endpoint = 0.0f64;
    let mut max_angle = 0.0f64;
    for tl in &t_lines {
        let ta = p_um(tl.a_um.unwrap());
        let tb = p_um(tl.b_um.unwrap());
        let tu = (tb.x - ta.x, tb.y - ta.y);
        let tlen = tu.0.hypot(tu.1);
        let mut best: Option<(f64, f64, usize)> = None;
        for (i, sl) in s_lines.iter().enumerate() {
            if used[i] {
                continue;
            }
            let sa = p_um(sl.a_um.unwrap());
            let sb = p_um(sl.b_um.unwrap());
            let su = (sb.x - sa.x, sb.y - sa.y);
            let slen = su.0.hypot(su.1);
            if tlen <= 0.0 || slen <= 0.0 {
                continue;
            }
            let sin = (tu.0 * su.1 - tu.1 * su.0).abs() / (tlen * slen);
            let cos = (tu.0 * su.0 + tu.1 * su.1).abs() / (tlen * slen);
            let angle = sin.atan2(cos).to_degrees();
            let direct = dist(ta, sa).max(dist(tb, sb));
            let flipped = dist(ta, sb).max(dist(tb, sa));
            let ep = direct.min(flipped);
            if angle <= LINE_ANGLE_TOL_DEG && ep <= LINE_ENDPOINT_TOL_MM {
                if best.map_or(true, |b| ep < b.0) {
                    best = Some((ep, angle, i));
                }
            }
        }
        if let Some((ep, angle, i)) = best {
            used[i] = true;
            matched += 1;
            max_endpoint = max_endpoint.max(ep);
            max_angle = max_angle.max(angle);
        }
    }
    LineStats {
        truth_lines: t_lines.len(),
        sensed_lines: s_lines.len(),
        matched,
        max_endpoint_mm: max_endpoint,
        max_angle_deg: max_angle,
    }
}

/// Fraction of `from` entities whose sampled points all lie within `tol_mm` of some entity
/// in `to`.
fn coverage(from: &SensedDrawing, to: &SensedDrawing, tol_mm: f64) -> (usize, usize, f64) {
    let mut good = 0usize;
    let mut worst = 0.0f64;
    for e in &from.entities {
        let samples = sample_entity(e);
        if samples.is_empty() {
            continue;
        }
        let mut emax = 0.0f64;
        for s in samples {
            emax = emax.max(min_dist_to_entities(s, &to.entities));
        }
        worst = worst.max(emax);
        if emax <= tol_mm {
            good += 1;
        }
    }
    (good, from.entities.len(), worst)
}

fn check_scenario(name: &str, sc: &Scenario) {
    let truth = &sc.truth;
    let sensed = &sc.sensed;

    assert_eq!(sensed.schema, "scarpa.sensed/1");
    assert_eq!(sensed.source.kind, SourceKind::Image);
    assert_eq!(sensed.source.name, "sheet.png");
    assert_eq!(sensed.source.sha256, scarpa_sense::sha256_hex(&sc.png));
    assert_eq!(sensed.paper.width_um, 297_000);
    assert_eq!(sensed.paper.height_um, 210_000);
    assert_eq!(sensed.paper.calibration, Calibration::Known, "{name}: {}", sensed.paper.note);
    assert!(sensed.paper.note.contains("declared"), "{name}: {}", sensed.paper.note);
    assert!(sensed.paper.note.contains("quad detected"), "{name}: {}", sensed.paper.note);

    // Truth sanity: declared ground truth is synthetic/known.
    assert_eq!(truth.source.kind, SourceKind::Synthetic);
    assert_eq!(truth.paper.calibration, Calibration::Known);
    assert_eq!(truth.entities.len(), 9);

    // --- truth lines recovered as lines (endpoints ≤ 2 mm, angle < 2°) ---
    let stats = line_stats(truth, sensed);
    assert_eq!(stats.truth_lines, 6, "{name}");
    assert!(
        stats.recall() >= 1.0 && stats.precision() >= 0.8,
        "{name}: line stats {stats:?}"
    );
    assert!(
        stats.max_endpoint_mm <= LINE_ENDPOINT_TOL_MM,
        "{name}: endpoint error {:.3} mm ({stats:?})",
        stats.max_endpoint_mm
    );
    assert!(stats.max_angle_deg < LINE_ANGLE_TOL_DEG, "{name}: angle {:.3}°", stats.max_angle_deg);

    // --- overall precision / recall by dense sampling ---
    let (good_sensed, total_sensed, worst_sensed) = coverage(sensed, truth, SHAPE_TOL_MM);
    assert_eq!(
        good_sensed, total_sensed,
        "{name}: precision {good_sensed}/{total_sensed}, worst {worst_sensed:.3} mm"
    );
    let (good_truth, total_truth, worst_truth) = coverage(truth, sensed, SHAPE_TOL_MM);
    assert_eq!(
        good_truth, total_truth,
        "{name}: recall {good_truth}/{total_truth}, worst {worst_truth:.3} mm"
    );

    // The built-in sheet has 6 wall/partition lines, 1 open polyline, 1 arc (open polyline
    // from the v0 sensor) and 1 circle (closed polyline). The border frame and registration
    // marks inside the 14 mm ignored band must not appear.
    let lines = sensed.entities.iter().filter(|e| e.kind == EntityKind::Line).count();
    let polylines: Vec<&Entity> =
        sensed.entities.iter().filter(|e| e.kind == EntityKind::Polyline).collect();
    let closed = polylines.iter().filter(|e| e.closed == Some(true)).count();
    assert_eq!(lines, 6, "{name}: expected 6 sensed lines, got {lines}");
    assert_eq!(sensed.entities.len(), 9, "{name}: expected 9 entities, got {}", sensed.entities.len());
    assert_eq!(polylines.len(), 3, "{name}");
    assert_eq!(closed, 1, "{name}: the circle must be the single closed polyline");
    assert!(sensed.entities.iter().all(|e| e.layer == "0"));
    assert!(sensed.entities.iter().all(|e| e.kind != EntityKind::Arc && e.kind != EntityKind::Circle));
    assert!(sensed.entities.iter().all(|e| e.kind != EntityKind::Text));

    // --- residual and confidence bounds ---
    for e in &sensed.entities {
        assert!(e.residual_um > 0.0, "{name}: {} residual {}", e.sensed_id, e.residual_um);
        assert!(
            e.residual_um <= RESIDUAL_BOUND_UM,
            "{name}: {} residual {:.1} um exceeds bound",
            e.sensed_id,
            e.residual_um
        );
        assert!(e.confidence > 0.0 && e.confidence <= 1.0, "{name}: {} confidence {}", e.sensed_id, e.confidence);
        let expected = (1.0 - e.residual_um / NOMINAL_RESIDUAL_UM).clamp(0.0, 1.0);
        assert!(
            (e.confidence - expected).abs() < 1e-3,
            "{name}: {} confidence {} vs expected {:.4}",
            e.sensed_id,
            e.confidence,
            expected
        );
    }

    // --- paper coordinates are sane (inside the sheet), ids sequential ---
    for (i, e) in sensed.entities.iter().enumerate() {
        assert_eq!(e.sensed_id, format!("s{}", i + 1));
        for s in sample_entity(e) {
            assert!(s.x >= -1.0 && s.x <= 298.0 && s.y >= -1.0 && s.y <= 211.0, "{name}: point outside paper {s:?}");
        }
    }
}

#[test]
fn clean_sheet_roundtrip() {
    check_scenario("clean", &scenarios().clean);
}

#[test]
fn skewed_sheet_roundtrip() {
    check_scenario("skew+6", &scenarios().skew_pos);
    check_scenario("skew-7", &scenarios().skew_neg);
}

#[test]
fn noisy_sheet_roundtrip() {
    check_scenario("noise100", &scenarios().noisy);
}

#[test]
fn skewed_noisy_sheet_roundtrip() {
    check_scenario("skew-7+noise100", &scenarios().skew_noisy);
}

#[test]
fn truth_json_is_exact_ground_truth() {
    let truth = &scenarios().clean.truth;
    assert_eq!(truth.schema, "scarpa.sensed/1");
    assert_eq!(truth.paper.width_um, 297_000);
    assert_eq!(truth.paper.height_um, 210_000);
    assert_eq!(truth.paper.calibration, Calibration::Known);
    for e in &truth.entities {
        assert_eq!(e.residual_um, 0.0);
        assert_eq!(e.confidence, 1.0);
        assert_eq!(e.layer, "0");
    }
    let line0 = &truth.entities[0];
    assert_eq!(line0.a_um, Some([32_000, 30_000]));
    assert_eq!(line0.b_um, Some([265_000, 30_000]));
    assert_eq!(truth.entities[4].a_um, Some([148_000, 30_000]));
    assert_eq!(truth.entities[4].b_um, Some([148_000, 90_000]));
    assert_eq!(truth.entities[5].a_um, Some([148_000, 110_000]));
    assert_eq!(truth.entities[5].b_um, Some([148_000, 180_000]));
    assert_eq!(truth.entities[6].kind, EntityKind::Polyline);
    assert_eq!(truth.entities[6].closed, Some(false));
    assert_eq!(truth.entities[6].points_um.as_ref().unwrap().len(), 4);
    assert_eq!(truth.entities[7].kind, EntityKind::Arc);
    assert_eq!(truth.entities[7].radius_um, Some(40_000));
    assert_eq!(truth.entities[7].start_mdeg, Some(30_000));
    assert_eq!(truth.entities[7].sweep_mdeg, Some(110_000));
    assert_eq!(truth.entities[8].kind, EntityKind::Circle);
    assert_eq!(truth.entities[8].center_um, Some([185_000, 62_000]));
    assert_eq!(truth.entities[8].radius_um, Some(20_000));
    // The JSON carries the same values.
    let v: serde_json::Value = serde_json::from_str(&scenarios().clean.truth_json).unwrap();
    assert_eq!(v["source"]["kind"], "synthetic");
    assert_eq!(v["source"]["name"], "sheet.png");
    assert_eq!(v["entities"].as_array().unwrap().len(), 9);
}

#[test]
fn deterministic_png_truth_and_sensed_json() {
    let sc = &scenarios().clean;
    // Two independent synthetic runs: PNG and truth JSON byte-identical.
    let a = generate(&SyntheticOptions::default(), "sheet.png").unwrap();
    let b = generate(&SyntheticOptions::default(), "sheet.png").unwrap();
    assert_eq!(a.png_bytes, b.png_bytes);
    assert_eq!(a.truth_json, b.truth_json);
    assert_eq!(a.png_bytes, sc.png);
    assert_eq!(a.truth_json, sc.truth_json);

    // Two independent image-sensor runs: JSON byte-identical.
    let opts = ImageOptions { paper_um: Some(PAPER_297), max_res: None };
    let s1 = sense_png(&a.png_bytes, "sheet.png", &opts).unwrap();
    let s2 = sense_png(&a.png_bytes, "sheet.png", &opts).unwrap();
    assert_eq!(s1.to_json().unwrap(), s2.to_json().unwrap());
    assert_eq!(s1.to_json().unwrap(), sc.sensed_json);

    // Skewed/noisy variant is deterministic too (PNG only, to keep the test fast).
    let o = SyntheticOptions { skew_deg: -7.0, noise: 100, ..SyntheticOptions::default() };
    let x = generate(&o, "n.png").unwrap();
    let y = generate(&o, "n.png").unwrap();
    assert_eq!(x.png_bytes, y.png_bytes);
    assert_eq!(x.truth_json, y.truth_json);
}

#[test]
fn calibration_is_unclaimed_without_declared_paper() {
    let sc = &scenarios().clean;
    let d = sense_png(&sc.png, "sheet.png", &ImageOptions::default()).unwrap();
    assert_eq!(d.paper.calibration, Calibration::Unclaimed);
    assert!(d.paper.note.contains("no paper size declared"), "{}", d.paper.note);
    assert!(d.paper.note.contains("unclaimed"), "{}", d.paper.note);
    assert!(d.paper.note.contains("quad detected"), "{}", d.paper.note);
    // Assumed A3 frame is declared in the note and paper fields.
    assert_eq!(d.paper.width_um, 420_000);
    assert_eq!(d.paper.height_um, 297_000);
    assert!(!d.entities.is_empty());
}

#[test]
fn calibration_is_unclaimed_when_paper_quad_is_not_found() {
    // All-white image: no dark background, so no paper quad can be detected.
    let png = solid_png(48, 48, [255, 255, 255]);
    let d = sense_png(&png, "white.png", &ImageOptions { paper_um: Some((100_000, 100_000)), max_res: None }).unwrap();
    assert_eq!(d.paper.calibration, Calibration::Unclaimed);
    assert!(d.paper.note.contains("quad not detected"), "{}", d.paper.note);
    assert!(d.paper.note.contains("full image frame used"), "{}", d.paper.note);
    assert_eq!(d.paper.width_um, 100_000);
    assert!(d.entities.is_empty());

    // Same without a declared paper size: still unclaimed, assumed paper noted.
    let d2 = sense_png(&png, "white.png", &ImageOptions::default()).unwrap();
    assert_eq!(d2.paper.calibration, Calibration::Unclaimed);
    assert!(d2.paper.note.contains("no paper size declared"), "{}", d2.paper.note);
    assert!(d2.paper.note.contains("quad not detected"), "{}", d2.paper.note);
}

#[test]
fn blank_sheet_with_paper_but_no_ink_has_no_entities() {
    // Dark canvas with a bright rectangle, nothing drawn on it.
    let (w, h) = (96u32, 72u32);
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let inside = (12..84).contains(&x) && (10..62).contains(&y);
            let v: u8 = if inside { 245 } else { 30 };
            let o = ((y * w + x) * 3) as usize;
            rgb[o] = v;
            rgb[o + 1] = v;
            rgb[o + 2] = v;
        }
    }
    let png = encode_rgb(w, h, &rgb);
    let d = sense_png(&png, "blank.png", &ImageOptions { paper_um: Some((80_000, 60_000)), max_res: None }).unwrap();
    assert_eq!(d.paper.calibration, Calibration::Known, "{}", d.paper.note);
    assert!(d.entities.is_empty());
}

#[test]
fn max_res_option_is_respected() {
    let sc = &scenarios().clean;
    let d = sense_png(&sc.png, "sheet.png", &ImageOptions { paper_um: Some(PAPER_297), max_res: Some(800) }).unwrap();
    assert_eq!(d.paper.calibration, Calibration::Known);
    assert!(d.paper.note.contains("800x566 px"), "{}", d.paper.note);
    let lines = d.entities.iter().filter(|e| e.kind == EntityKind::Line).count();
    assert_eq!(lines, 6, "entities: {:?}", d.entities.iter().map(|e| e.kind).collect::<Vec<_>>());
    let stats = line_stats(&sc.truth, &d);
    assert_eq!(stats.matched, 6, "{stats:?}");

    let err = sense_png(&sc.png, "sheet.png", &ImageOptions { paper_um: Some(PAPER_297), max_res: Some(50) }).unwrap_err();
    assert!(matches!(err, SenseError::Usage(_)));
    assert_eq!(err.exit_code(), 2);
}

#[test]
fn malformed_png_is_a_typed_error() {
    let opts = ImageOptions { paper_um: Some(PAPER_297), max_res: None };
    let err = sense_png(b"this is not a png file at all", "bad.png", &opts).unwrap_err();
    assert!(matches!(err, SenseError::Png(_)), "{err:?}");
    assert_eq!(err.exit_code(), 1);

    let sc = &scenarios().clean;
    let err = sense_png(&sc.png[..24], "trunc.png", &opts).unwrap_err();
    assert!(matches!(err, SenseError::Png(_)), "{err:?}");

    // Valid PNG but too small.
    let tiny = solid_png(8, 8, [255, 255, 255]);
    let err = sense_png(&tiny, "tiny.png", &opts).unwrap_err();
    assert!(matches!(err, SenseError::Png(_)), "{err:?}");
    assert!(err.to_string().contains("too small"), "{err}");

    // Valid size but pitch black: no paper can be found.
    let black = solid_png(48, 48, [0, 0, 0]);
    let err = sense_png(&black, "black.png", &opts).unwrap_err();
    assert!(matches!(err, SenseError::Image(_)), "{err:?}");
    assert!(err.to_string().contains("too dark"), "{err}");

    // Invalid paper size.
    let err = sense_png(&sc.png, "sheet.png", &ImageOptions { paper_um: Some((0, 100)), max_res: None }).unwrap_err();
    assert!(matches!(err, SenseError::Image(_)), "{err:?}");
}

fn encode_rgb(w: u32, h: u32, rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(rgb).unwrap();
        writer.finish().unwrap();
    }
    out
}

fn solid_png(w: u32, h: u32, c: [u8; 3]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for _ in 0..(w * h) {
        rgb.extend_from_slice(&c);
    }
    encode_rgb(w, h, &rgb)
}
