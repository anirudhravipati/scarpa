//! Shared helpers for `scarpa-trace` integration tests: synthetic raster fixtures,
//! spec builders, library runners and overlay decoding.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use scarpa_trace::calib::Calibration;
use scarpa_trace::curve::Curve;
use scarpa_trace::geom::{dist, Pt};
use scarpa_trace::ops::{run_check, run_fit, RunOutput};
use scarpa_trace::spec::{parse_spec, Op};
use scarpa_trace::synth::Canvas;
use serde_json::{json, Value};

/// Standard fixture frame: 520x400 px, 4 px/mm, paper origin at pixel (260, 330).
pub const PPM: f64 = 4.0;
pub const OX: f64 = 260.0;
pub const OY: f64 = 330.0;
pub const W: usize = 520;
pub const H: usize = 400;

pub fn calib() -> Calibration {
    Calibration::Pixel {
        px_per_mm: PPM,
        origin_px: [OX, OY],
    }
}

pub fn um(x_mm: f64, y_mm: f64) -> [f64; 2] {
    [x_mm * 1000.0, y_mm * 1000.0]
}

pub fn calib_json() -> Value {
    json!({"kind": "pixel", "px_per_mm": PPM, "origin_px": [OX, OY]})
}

/// Fresh per-test directory under the system temp dir (unique by pid + test name).
pub fn test_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("scarpa-trace-it-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("create test dir");
    d
}

/// Draw `curves` on a 520x400 light canvas and write `name` (PNG) in `dir`.
pub fn render(dir: &Path, name: &str, curves: &[&Curve], width_px: f64, aa: bool, speckle: u8) -> String {
    let mut c = Canvas::new(W, H, 245);
    for curve in curves {
        curve.draw_on(&mut c, &calib(), width_px, 25, aa);
    }
    if speckle > 0 {
        c.speckle(speckle);
    }
    std::fs::write(dir.join(name), c.to_png()).expect("write fixture png");
    name.to_string()
}

pub fn default_options() -> Value {
    json!({"max_residual_px": 2.0, "min_support_px": 30})
}

pub fn fit_spec(image: &str, roi: [f64; 4], model: &str, seed: Value, options: Value) -> Value {
    json!({
        "schema": "scarpa.trace/1",
        "op": "fit",
        "image": {"path": image, "roi_px": roi},
        "calibration": calib_json(),
        "model": model,
        "seed": seed,
        "options": options
    })
}

pub fn check_spec(
    image: &str,
    roi: [f64; 4],
    model: Option<&str>,
    entity: Value,
    options: Value,
) -> Value {
    let mut v = json!({
        "schema": "scarpa.trace/1",
        "op": "check",
        "image": {"path": image, "roi_px": roi},
        "calibration": calib_json(),
        "entity": entity,
        "options": options
    });
    if let Some(m) = model {
        v["model"] = json!(m);
    }
    v
}

pub fn parse_fit(dir: &Path, spec: &Value) -> scarpa_trace::spec::Spec {
    parse_spec(spec, Op::Fit, dir).expect("valid fit spec")
}

pub fn parse_check(dir: &Path, spec: &Value) -> scarpa_trace::spec::Spec {
    parse_spec(spec, Op::Check, dir).expect("valid check spec")
}

pub fn run_fit_value(dir: &Path, spec: &Value) -> RunOutput {
    run_fit(&parse_fit(dir, spec)).expect("fit run")
}

pub fn run_check_value(dir: &Path, spec: &Value) -> RunOutput {
    run_check(&parse_check(dir, spec)).expect("check run")
}

/// Command object form (`{name, version, args}`) from a produced result.
pub fn command_object(res: &scarpa_trace::result::TraceResult) -> Value {
    let cmd = res.command.as_ref().expect("result has a command");
    json!({"name": cmd.name, "version": cmd.version, "args": cmd.args})
}

pub fn args_i64(args: &Value, key: &str) -> i64 {
    args.get(key)
        .and_then(|v| v.as_i64())
        .unwrap_or_else(|| panic!("args.{key} is not an integer: {args}"))
}

pub fn args_point_um(args: &Value, key: &str) -> Pt {
    let arr = args
        .get(key)
        .and_then(|v| v.as_array())
        .unwrap_or_else(|| panic!("args.{key} is not an array: {args}"));
    assert_eq!(arr.len(), 2);
    Pt::new(arr[0].as_f64().unwrap(), arr[1].as_f64().unwrap())
}

pub fn approx(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} vs {b} (tol {tol})");
}

/// Smallest absolute difference between two angles given a period (e.g. 360000 mdeg for
/// start angles, 180000 mdeg for an ellipse rotation / major-axis direction).
pub fn angle_diff_mdeg(a: f64, b: f64, period_mdeg: f64) -> f64 {
    let d = (a - b).rem_euclid(period_mdeg);
    d.min(period_mdeg - d)
}

/// Maximum distance (paper µm) from 200 evenly spaced samples of `a` to the curve `b`.
pub fn curve_deviation_um(a: &Curve, b: &Curve) -> f64 {
    let sa = a.flatten(20.0).expect("curve a flattens");
    let sb = b.flatten(20.0).expect("curve b flattens");
    let mut worst = 0.0f64;
    for i in 0..=200 {
        let p = sa.point_at_fraction(i as f64 / 200.0);
        let d = sb.nearest(p).dist;
        if d > worst {
            worst = d;
        }
    }
    worst
}

/// Decode a PNG file to `(width, height, rgb bytes)`.
pub fn decode_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let img = image::open(path)
        .unwrap_or_else(|e| panic!("cannot decode {}: {e}", path.display()))
        .to_rgb8();
    let (w, h) = img.dimensions();
    (w, h, img.into_raw())
}

pub fn count_pixels(rgb: &[u8], pred: impl Fn(u8, u8, u8) -> bool) -> usize {
    rgb.chunks(3).filter(|c| pred(c[0], c[1], c[2])).count()
}

pub fn is_green(r: u8, g: u8, b: u8) -> bool {
    g > 140 && g > r.saturating_add(60) && g > b.saturating_add(40)
}

pub fn is_red(r: u8, g: u8, b: u8) -> bool {
    r > 180 && r > g.saturating_add(100) && r > b.saturating_add(100)
}

pub fn is_blue(r: u8, g: u8, b: u8) -> bool {
    b > 180 && b > r.saturating_add(100) && g > r
}

pub fn is_magenta(r: u8, g: u8, b: u8) -> bool {
    r > 150 && b > 150 && g < 120
}

// ---------------------------------------------------------------------------------------
// Standard fixtures (shared between fit / check / CLI tests)
// ---------------------------------------------------------------------------------------

pub fn line_truth() -> Curve {
    Curve::Line {
        a: Pt::new(-40_000.0, 10_000.0),
        b: Pt::new(40_000.0, 60_000.0),
    }
}

pub const LINE_ROI: [f64; 4] = [60.0, 60.0, 460.0, 320.0];

pub fn line_seed() -> Value {
    json!({"a_um": um(-39.5, 10.4), "b_um": um(40.6, 59.2)})
}

pub fn circle_truth() -> Curve {
    Curve::Circle {
        center: Pt::new(0.0, 42_000.0),
        radius: 24_000.0,
    }
}

pub const CIRCLE_ROI: [f64; 4] = [150.0, 50.0, 370.0, 280.0];

pub fn circle_seed() -> Value {
    json!({"center_um": um(0.5, 41.4), "radius_um": 24_300.0})
}

pub fn arc_truth() -> Curve {
    Curve::Arc {
        center: Pt::new(5_000.0, 40_000.0),
        radius: 28_000.0,
        start_mdeg: 30_000.0,
        sweep_mdeg: 110_000.0,
    }
}

pub const ARC_ROI: [f64; 4] = [150.0, 20.0, 430.0, 190.0];

/// Three points near the true arc: start / middle / end of the ink arc (30..140 deg) on a
/// slightly perturbed circle (centre 5.15, 39.85 mm; radius 28.15 mm), so the seed arc
/// covers the ink extent and stays within the 3 px association radius.
pub fn arc_points_seed() -> Value {
    let pt = |deg: f64| -> Value {
        let a = deg.to_radians();
        json!(um(5.15 + 28.15 * a.cos(), 39.85 + 28.15 * a.sin()))
    };
    json!({"points_um": [pt(30.3), pt(85.0), pt(139.7)]})
}

pub fn ellipse_truth() -> Curve {
    Curve::Ellipse {
        center: Pt::new(0.0, 42_000.0),
        major: 32_000.0,
        minor: 17_000.0,
        rotation_mdeg: 30_000.0,
        start_mdeg: 0.0,
        sweep_mdeg: 360_000.0,
    }
}

pub const ELLIPSE_ROI: [f64; 4] = [120.0, 40.0, 400.0, 285.0];

pub fn ellipse_seed() -> Value {
    json!({
        "center_um": um(0.4, 41.6),
        "major_radius_um": 32_400.0,
        "minor_radius_um": 16_700.0,
        "rotation_mdeg": 29_300.0
    })
}

pub fn ellipse_arc_truth() -> Curve {
    Curve::Ellipse {
        center: Pt::new(0.0, 42_000.0),
        major: 30_000.0,
        minor: 18_000.0,
        rotation_mdeg: 20_000.0,
        start_mdeg: 30_000.0,
        sweep_mdeg: 220_000.0,
    }
}

pub const ELLIPSE_ARC_ROI: [f64; 4] = [40.0, 20.0, 480.0, 370.0];

pub fn ellipse_arc_seed() -> Value {
    json!({
        "center_um": um(0.5, 41.5),
        "major_radius_um": 30_400.0,
        "minor_radius_um": 17_600.0,
        "rotation_mdeg": 21_000.0,
        "start_mdeg": 27_000.0,
        "sweep_mdeg": 226_000.0
    })
}

pub fn bezier_truth() -> Curve {
    Curve::Spline {
        control: vec![
            Pt::new(-45_000.0, 15_000.0),
            Pt::new(-25_000.0, 70_000.0),
            Pt::new(25_000.0, 65_000.0),
            Pt::new(45_000.0, 20_000.0),
        ],
        degree: 3,
        closed: false,
    }
}

pub const BEZIER_ROI: [f64; 4] = [40.0, 20.0, 480.0, 300.0];

pub fn bezier_seed() -> Value {
    json!({"control_points_um": [um(-45.2, 15.2), um(-23.5, 67.0), um(23.5, 67.5), um(45.1, 20.4)]})
}

pub fn bspline_open_truth() -> Curve {
    Curve::Spline {
        control: vec![
            Pt::new(-45_000.0, 20_000.0),
            Pt::new(-30_000.0, 60_000.0),
            Pt::new(-5_000.0, 25_000.0),
            Pt::new(15_000.0, 65_000.0),
            Pt::new(35_000.0, 25_000.0),
            Pt::new(45_000.0, 50_000.0),
        ],
        degree: 3,
        closed: false,
    }
}

pub const BSPLINE_OPEN_ROI: [f64; 4] = [30.0, 20.0, 490.0, 330.0];

pub fn bspline_open_seed() -> Value {
    json!({"control_points_um": [um(-44.4, 19.2), um(-29.4, 59.2), um(-4.4, 24.2), um(15.6, 64.2), um(35.6, 24.2), um(45.6, 49.2)], "degree": 3, "closed": false})
}

pub fn bspline_closed_truth() -> Curve {
    Curve::Spline {
        control: vec![
            Pt::new(0.0, 22_000.0),
            Pt::new(22_000.0, 20_000.0),
            Pt::new(30_000.0, 42_000.0),
            Pt::new(8_000.0, 60_000.0),
            Pt::new(-16_000.0, 45_000.0),
        ],
        degree: 2,
        closed: true,
    }
}

pub const BSPLINE_CLOSED_ROI: [f64; 4] = [100.0, 50.0, 420.0, 300.0];

pub fn bspline_closed_seed() -> Value {
    json!({"control_points_um": [um(0.5, 22.6), um(22.5, 20.6), um(30.5, 42.6), um(8.5, 60.6), um(-15.5, 45.6)], "degree": 2, "closed": true})
}

/// Distance from a point to a curve given in paper space (µgm).
pub fn point_to_curve_um(p: Pt, c: &Curve) -> f64 {
    c.flatten(10.0).expect("curve flattens").nearest(p).dist
}

pub fn dist_pts(a: Pt, b: Pt) -> f64 {
    dist(a, b)
}
