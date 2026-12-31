//! `fit` integration tests on synthetic raster images: parameter recovery, statistics,
//! tolerance honesty, refusals, calibration modes, overlay and determinism.

mod common;

use common::*;
use scarpa_trace::curve::{parse_entity_json, Curve};
use scarpa_trace::geom::Pt;
use serde_json::json;

fn curve_of_command(res: &scarpa_trace::result::TraceResult) -> Curve {
    let cmd = command_object(res);
    let (c, _, _) = parse_entity_json(&cmd, None).expect("command parses as an entity");
    c
}

#[test]
fn fit_line_recovers_parameters_statistics_overlay_and_is_deterministic() {
    let dir = test_dir("line");
    let img = render(&dir, "crop.png", &[&line_truth()], 3.0, true, 0);
    let spec = fit_spec(&img, LINE_ROI, "line", line_seed(), default_options());

    let out = run_fit_value(&dir, &spec);
    let r = &out.result;
    assert!(r.ok, "fit should succeed: {:?}", r.notes);
    assert_eq!(r.schema, "scarpa.trace.result/1");
    assert_eq!(r.op, "fit");
    assert_eq!(r.model, "line");
    assert!(r.reason.is_none());
    assert_eq!(r.overlay.as_deref(), Some("overlay.png"));

    let cmd = r.command.as_ref().expect("command");
    assert_eq!(cmd.name, "drawing.line.create");
    assert_eq!(cmd.version, 1);
    assert_eq!(cmd.args["layer"], "0");
    let a = args_point_um(&cmd.args, "a_um");
    let b = args_point_um(&cmd.args, "b_um");
    // endpoints within 0.7 mm of truth, line angle within 0.2 degrees
    assert!(dist_pts(a, Pt::new(-40_000.0, 10_000.0)) < 700.0, "a={a:?}");
    assert!(dist_pts(b, Pt::new(40_000.0, 60_000.0)) < 700.0, "b={b:?}");
    let truth_ang = 50_000f64.atan2(80_000.0).to_degrees();
    let fit_ang = (b.y - a.y).atan2(b.x - a.x).to_degrees();
    assert!((fit_ang - truth_ang).abs() < 0.2, "angle {fit_ang} vs {truth_ang}");

    let s = &r.statistics;
    assert!(s.ink_points > 800, "ink {}", s.ink_points);
    assert!(s.support_points >= 30);
    assert!(s.coverage >= 0.99, "coverage {}", s.coverage);
    assert!(s.rms_px > 0.3 && s.rms_px < 1.2, "rms {}", s.rms_px);
    assert!(s.max_px <= 2.0, "max {}", s.max_px);
    assert!(s.within_tolerance, "stats {s:?}");
    // rms_um is the paper-space residual: 1 px = 250 um at 4 px/mm
    approx(s.rms_um, s.rms_px * 250.0, 3.0, "rms_um vs rms_px*250");
    assert!(s.confidence > 0.5 && s.confidence < 0.95, "confidence {}", s.confidence);
    // confidence = coverage / (1 + rms_px / max_residual_px), rounded to 4 decimals
    let expected_conf = (s.coverage / (1.0 + s.rms_px / 2.0) * 10_000.0).round() / 10_000.0;
    approx(s.confidence, expected_conf, 2e-4, "confidence heuristic");
    assert!(r.notes.iter().any(|n| n.contains("calibration pixel")), "notes {:?}", r.notes);
    assert!(r.notes.iter().any(|n| n.contains("otsu threshold")), "notes {:?}", r.notes);
    assert!(r.notes.iter().any(|n| n.contains("association radius 3 px")), "notes {:?}", r.notes);

    // Overlay: ROI crop size, green curve, blue ROI frame, magenta whiskers, no red.
    let (w, h, rgb) = decode_png_bytes(&out.overlay_png);
    assert_eq!((w, h), (400, 260));
    assert!(count_pixels(&rgb, is_green) > 200, "green curve pixels");
    assert!(count_pixels(&rgb, is_blue) >= 2 * (400 + 260) - 4, "ROI frame pixels");
    assert_eq!(count_pixels(&rgb, is_red), 0, "no red pixels in a passing overlay");

    // Determinism: byte-identical result JSON and overlay PNG across two runs.
    let out2 = run_fit_value(&dir, &spec);
    assert_eq!(out.result.to_json_bytes(), out2.result.to_json_bytes());
    assert_eq!(out.overlay_png, out2.overlay_png);
}

fn decode_png_bytes(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let img = image::load_from_memory(bytes).expect("overlay decodes").to_rgb8();
    let (w, h) = img.dimensions();
    (w, h, img.into_raw())
}

#[test]
fn fit_circle_from_center_seed_and_from_three_points() {
    let dir = test_dir("circle");
    for (name, aa, width, seed) in [
        ("aa", true, 3.0, circle_seed()),
        (
            "bw",
            false,
            2.5,
            json!({"points_um": [um(0.0 + 24.0, 42.0), um(0.0, 42.0 + 24.0), um(0.0 - 24.0, 42.0)]}),
        ),
    ] {
        let file = render(&dir, &format!("{name}.png"), &[&circle_truth()], width, aa, 0);
        let spec = fit_spec(&file, CIRCLE_ROI, "circle", seed, default_options());
        let out = run_fit_value(&dir, &spec);
        let r = &out.result;
        assert!(r.ok, "{name}: {:?}", r.notes);
        assert_eq!(r.model, "circle");
        let cmd = r.command.as_ref().unwrap();
        assert_eq!(cmd.name, "drawing.circle.create");
        let c = args_point_um(&cmd.args, "center_um");
        let radius = args_i64(&cmd.args, "radius_um") as f64;
        assert!(dist_pts(c, Pt::new(0.0, 42_000.0)) < 300.0, "{name}: center {c:?}");
        approx(radius, 24_000.0, 300.0, &format!("{name} radius"));
        let s = &r.statistics;
        assert!(s.coverage >= 0.99, "{name}: coverage {}", s.coverage);
        assert!(s.rms_px < 1.1, "{name}: rms {}", s.rms_px);
        assert!(s.max_px <= 2.0, "{name}: max {}", s.max_px);
        assert!(s.within_tolerance, "{name}: stats {s:?}");
        // overlay is the ROI crop, curve is green
        let (w, h, rgb) = decode_png_bytes(&out.overlay_png);
        assert_eq!((w, h), (220, 230));
        assert!(count_pixels(&rgb, is_green) > 300);
        assert!(count_pixels(&rgb, is_red) == 0);
    }
}

#[test]
fn fit_arc_recovers_circle_and_angular_extent_from_points_and_explicit_seeds() {
    let dir = test_dir("arc");
    render(&dir, "arc.png", &[&arc_truth()], 3.0, true, 0);
    let seeds = [
        ("points", arc_points_seed()),
        (
            "explicit",
            json!({"center_um": um(5.3, 39.7), "radius_um": 28_400.0, "start_mdeg": 28_000, "sweep_mdeg": 114_000}),
        ),
    ];
    for (name, seed) in seeds {
        let spec = fit_spec("arc.png", ARC_ROI, "arc", seed, default_options());
        let out = run_fit_value(&dir, &spec);
        let r = &out.result;
        assert!(r.ok, "{name}: {:?}", r.notes);
        let cmd = r.command.as_ref().unwrap();
        assert_eq!(cmd.name, "drawing.arc.create");
        let c = args_point_um(&cmd.args, "center_um");
        let radius = args_i64(&cmd.args, "radius_um") as f64;
        let start = args_i64(&cmd.args, "start_mdeg") as f64;
        let sweep = args_i64(&cmd.args, "sweep_mdeg") as f64;
        assert!(dist_pts(c, Pt::new(5_000.0, 40_000.0)) < 300.0, "{name}: center {c:?}");
        approx(radius, 28_000.0, 300.0, &format!("{name} radius"));
        assert!(angle_diff_mdeg(start, 30_000.0, 360_000.0) < 2_000.0, "{name}: start {start}");
        assert!((sweep - 110_000.0).abs() < 2_000.0, "{name}: sweep {sweep}");
        assert!(start >= 0.0 && start < 360_000.0);
        assert!(sweep.abs() < 360_000.0 && sweep != 0.0);
        let fit_curve = curve_of_command(r);
        let dev = curve_deviation_um(&arc_truth(), &fit_curve);
        assert!(dev < 900.0, "{name}: curve deviation {dev} um");
        let s = &r.statistics;
        assert!(s.within_tolerance, "{name}: {s:?}");
        assert!(s.coverage >= 0.99, "{name}: coverage {}", s.coverage);
        assert!(s.rms_px < 1.1, "{name}: rms {}", s.rms_px);
    }
}

#[test]
fn fit_ellipse_full_from_explicit_and_bbox_seeds() {
    let dir = test_dir("ellipse-full");
    render(&dir, "ell.png", &[&ellipse_truth()], 3.0, true, 0);
    // Axis-aligned bounding box of the rotated ellipse: half extents
    // hx = sqrt((a cos r)^2 + (b sin r)^2), hy = sqrt((a sin r)^2 + (b cos r)^2), slightly off.
    let r = 30.5f64.to_radians();
    let hx = (32_200.0f64.powi(2) * r.cos().powi(2) + 16_800.0f64.powi(2) * r.sin().powi(2)).sqrt();
    let hy = (32_200.0f64.powi(2) * r.sin().powi(2) + 16_800.0f64.powi(2) * r.cos().powi(2)).sqrt();
    let bbox_seed = json!({"bbox_um": [-hx + 300.0, 42_000.0 - hy - 200.0, hx + 300.0, 42_000.0 + hy - 200.0], "rotation_mdeg": 30_500});
    for (name, seed) in [("explicit", ellipse_seed()), ("bbox", bbox_seed)] {
        let spec = fit_spec("ell.png", ELLIPSE_ROI, "ellipse", seed, default_options());
        let out = run_fit_value(&dir, &spec);
        let r = &out.result;
        assert!(r.ok, "{name}: {:?}", r.notes);
        let cmd = r.command.as_ref().unwrap();
        assert_eq!(cmd.name, "drawing.ellipse.create");
        let c = args_point_um(&cmd.args, "center_um");
        let major = args_i64(&cmd.args, "major_radius_um") as f64;
        let minor = args_i64(&cmd.args, "minor_radius_um") as f64;
        let rot = args_i64(&cmd.args, "rotation_mdeg") as f64;
        assert_eq!(args_i64(&cmd.args, "start_mdeg"), 0, "{name}: full ellipse canonical start");
        assert_eq!(args_i64(&cmd.args, "sweep_mdeg"), 360_000, "{name}: full ellipse canonical sweep");
        assert!(dist_pts(c, Pt::new(0.0, 42_000.0)) < 300.0, "{name}: center {c:?}");
        approx(major, 32_000.0, 300.0, &format!("{name} major"));
        approx(minor, 17_000.0, 300.0, &format!("{name} minor"));
        assert!(angle_diff_mdeg(rot, 30_000.0, 180_000.0) < 1_500.0, "{name}: rotation {rot}");
        assert!(rot >= 0.0 && rot < 180_000.0);
        let s = &r.statistics;
        assert!(s.within_tolerance, "{name}: {s:?}");
        assert!(s.coverage >= 0.99, "{name}: coverage {}", s.coverage);
        assert!(s.rms_px < 1.1, "{name}: rms {}", s.rms_px);
        let dev = curve_deviation_um(&ellipse_truth(), &curve_of_command(r));
        assert!(dev < 500.0, "{name}: curve deviation {dev} um");
    }
    // the bbox seed note is stated in the result
    let spec = fit_spec(
        "ell.png",
        ELLIPSE_ROI,
        "ellipse",
        json!({"bbox_um": [-hx + 300.0, 42_000.0 - hy - 200.0, hx + 300.0, 42_000.0 + hy - 200.0], "rotation_mdeg": 30_500}),
        default_options(),
    );
    let out = run_fit_value(&dir, &spec);
    assert!(out.result.notes.iter().any(|n| n.contains("axis-aligned bounding box")));
}

#[test]
fn fit_elliptical_arc_recovers_axes_rotation_and_extent() {
    let dir = test_dir("ellipse-arc");
    render(&dir, "earc.png", &[&ellipse_arc_truth()], 3.0, true, 0);
    let spec = fit_spec("earc.png", ELLIPSE_ARC_ROI, "ellipse", ellipse_arc_seed(), default_options());
    let out = run_fit_value(&dir, &spec);
    let r = &out.result;
    assert!(r.ok, "{:?}", r.notes);
    let cmd = r.command.as_ref().unwrap();
    assert_eq!(cmd.name, "drawing.ellipse.create");
    let c = args_point_um(&cmd.args, "center_um");
    let major = args_i64(&cmd.args, "major_radius_um") as f64;
    let minor = args_i64(&cmd.args, "minor_radius_um") as f64;
    let rot = args_i64(&cmd.args, "rotation_mdeg") as f64;
    let start = args_i64(&cmd.args, "start_mdeg") as f64;
    let sweep = args_i64(&cmd.args, "sweep_mdeg") as f64;
    assert!(dist_pts(c, Pt::new(0.0, 42_000.0)) < 400.0, "center {c:?}");
    approx(major, 30_000.0, 400.0, "major");
    approx(minor, 18_000.0, 400.0, "minor");
    assert!(angle_diff_mdeg(rot, 20_000.0, 180_000.0) < 2_000.0, "rotation {rot}");
    assert!(angle_diff_mdeg(start, 30_000.0, 360_000.0) < 3_000.0, "start {start}");
    assert!((sweep - 220_000.0).abs() < 3_000.0, "sweep {sweep}");
    assert!(sweep > 0.0 && sweep < 360_000.0);
    let dev = curve_deviation_um(&ellipse_arc_truth(), &curve_of_command(r));
    assert!(dev < 1_200.0, "curve deviation {dev} um");
    let s = &r.statistics;
    assert!(s.within_tolerance, "{s:?}");
    assert!(s.coverage >= 0.99, "coverage {}", s.coverage);
    assert!(s.rms_px < 1.1, "rms {}", s.rms_px);
}

#[test]
fn fit_bezier_emits_degree3_four_point_spline_and_matches_ink() {
    let dir = test_dir("bezier");
    render(&dir, "bez.png", &[&bezier_truth()], 3.0, true, 0);
    let spec = fit_spec("bez.png", BEZIER_ROI, "bezier", bezier_seed(), default_options());
    let out = run_fit_value(&dir, &spec);
    let r = &out.result;
    assert!(r.ok, "{:?}", r.notes);
    assert_eq!(r.model, "bezier");
    let cmd = r.command.as_ref().unwrap();
    assert_eq!(cmd.name, "drawing.spline.create");
    assert_eq!(cmd.args["degree"], 3);
    assert_eq!(cmd.args["closed"], false);
    let pts = cmd.args["control_points_um"].as_array().unwrap();
    assert_eq!(pts.len(), 4);
    let truth = [(-45_000.0, 15_000.0), (-25_000.0, 70_000.0), (25_000.0, 65_000.0), (45_000.0, 20_000.0)];
    let fitted: Vec<Pt> = pts
        .iter()
        .map(|p| Pt::new(p[0].as_f64().unwrap(), p[1].as_f64().unwrap()))
        .collect();
    // endpoints (ink extent anchors) within 0.7 mm, interior controls within 2 mm
    assert!(dist_pts(fitted[0], Pt::new(truth[0].0, truth[0].1)) < 700.0, "P0 {:?}", fitted[0]);
    assert!(dist_pts(fitted[3], Pt::new(truth[3].0, truth[3].1)) < 700.0, "P3 {:?}", fitted[3]);
    assert!(dist_pts(fitted[1], Pt::new(truth[1].0, truth[1].1)) < 2_000.0, "P1 {:?}", fitted[1]);
    assert!(dist_pts(fitted[2], Pt::new(truth[2].0, truth[2].1)) < 2_000.0, "P2 {:?}", fitted[2]);
    let fit_curve = curve_of_command(r);
    let dev = curve_deviation_um(&bezier_truth(), &fit_curve);
    assert!(dev < 500.0, "curve deviation {dev} um");
    let s = &r.statistics;
    assert!(s.within_tolerance, "{s:?}");
    assert!(s.coverage >= 0.98, "coverage {}", s.coverage);
    assert!(s.rms_px < 1.1, "rms {}", s.rms_px);
    assert!(s.max_px <= 2.0, "max {}", s.max_px);
    assert!(r.notes.iter().any(|n| n.contains("cubic Bezier is exactly a degree-3 clamped uniform B-spline")));
}

#[test]
fn fit_bspline_open_cubic_and_closed_quadratic() {
    let dir = test_dir("bspline");
    // open cubic, 6 control points
    render(&dir, "open.png", &[&bspline_open_truth()], 3.0, true, 0);
    let spec = fit_spec("open.png", BSPLINE_OPEN_ROI, "bspline", bspline_open_seed(), default_options());
    let out = run_fit_value(&dir, &spec);
    let r = &out.result;
    assert!(r.ok, "{:?}", r.notes);
    let cmd = r.command.as_ref().unwrap();
    assert_eq!(cmd.name, "drawing.spline.create");
    assert_eq!(cmd.args["degree"], 3);
    assert_eq!(cmd.args["closed"], false);
    let pts = cmd.args["control_points_um"].as_array().unwrap();
    assert_eq!(pts.len(), 6);
    let truth = [
        (-45_000.0, 20_000.0),
        (-30_000.0, 60_000.0),
        (-5_000.0, 25_000.0),
        (15_000.0, 65_000.0),
        (35_000.0, 25_000.0),
        (45_000.0, 50_000.0),
    ];
    for (i, (tx, ty)) in truth.iter().enumerate() {
        let p = Pt::new(pts[i][0].as_f64().unwrap(), pts[i][1].as_f64().unwrap());
        assert!(dist_pts(p, Pt::new(*tx, *ty)) < 800.0, "ctrl {i} {p:?}");
    }
    let dev = curve_deviation_um(&bspline_open_truth(), &curve_of_command(r));
    assert!(dev < 400.0, "open curve deviation {dev} um");
    let s = &r.statistics;
    assert!(s.within_tolerance, "open: {s:?}");
    assert!(s.coverage >= 0.99, "open coverage {}", s.coverage);
    assert!(s.rms_px < 1.1, "open rms {}", s.rms_px);

    // closed quadratic, 5 control points
    render(&dir, "closed.png", &[&bspline_closed_truth()], 3.0, true, 0);
    let spec = fit_spec("closed.png", BSPLINE_CLOSED_ROI, "bspline", bspline_closed_seed(), default_options());
    let out = run_fit_value(&dir, &spec);
    let r = &out.result;
    assert!(r.ok, "{:?}", r.notes);
    let cmd = r.command.as_ref().unwrap();
    assert_eq!(cmd.args["degree"], 2);
    assert_eq!(cmd.args["closed"], true);
    assert_eq!(cmd.args["control_points_um"].as_array().unwrap().len(), 5);
    let dev = curve_deviation_um(&bspline_closed_truth(), &curve_of_command(r));
    assert!(dev < 600.0, "closed curve deviation {dev} um");
    let s = &r.statistics;
    assert!(s.within_tolerance, "closed: {s:?}");
    assert!(s.coverage >= 0.98, "closed coverage {}", s.coverage);
    assert!(s.rms_px < 1.2, "closed rms {}", s.rms_px);
    assert!(r.notes.iter().any(|n| n.contains("periodic uniform B-spline")));
}

#[test]
fn fit_paper_rect_calibration_with_anisotropic_scale() {
    // Paper rect 440x340 px <-> 110000 x 100000 um: 250 um/px in X, ~294.12 um/px in Y.
    // A true paper circle therefore appears as an ellipse in the raster; fitting in paper
    // space must still recover the circle.
    let dir = test_dir("paper-rect");
    let calib = scarpa_trace::calib::Calibration::PaperRect {
        px: [40.0, 30.0, 480.0, 370.0],
        paper_um: [0.0, 0.0, 110_000.0, 100_000.0],
    };
    let truth = Curve::Circle {
        center: Pt::new(55_000.0, 45_000.0),
        radius: 28_000.0,
    };
    let mut canvas = scarpa_trace::synth::Canvas::new(W, H, 245);
    canvas.stroke_curve(&truth, &calib, 3.0, 25, true, 20.0).expect("fixture flattens");
    std::fs::write(dir.join("aniso.png"), canvas.to_png()).unwrap();
    let roi = [130.0, 100.0, 390.0, 335.0];
    let spec = json!({
        "schema": "scarpa.trace/1", "op": "fit",
        "image": {"path": "aniso.png", "roi_px": roi},
        "calibration": {"kind": "paper_rect", "px": [40, 30, 480, 370], "paper_um": [0, 0, 110000, 100000]},
        "model": "circle",
        "seed": {"center_um": [55_400.0, 44_600.0], "radius_um": 28_400.0},
        "options": default_options()
    });
    let out = run_fit_value(&dir, &spec);
    let r = &out.result;
    assert!(r.ok, "{:?}", r.notes);
    let cmd = r.command.as_ref().unwrap();
    let c = args_point_um(&cmd.args, "center_um");
    let radius = args_i64(&cmd.args, "radius_um") as f64;
    assert!(dist_pts(c, Pt::new(55_000.0, 45_000.0)) < 500.0, "center {c:?}");
    approx(radius, 28_000.0, 500.0, "radius");
    let s = &r.statistics;
    assert!(s.within_tolerance, "{s:?}");
    assert!(s.rms_px < 1.3, "rms_px {}", s.rms_px);
    // rms_um is measured in paper space, where the residual is scaled by the local axes
    // (250–294 um per pixel here, mean ~272 um/px)
    assert!(s.rms_um > 180.0 && s.rms_um < 550.0, "rms_um {}", s.rms_um);
    assert!(r.notes.iter().any(|n| n.contains("paper_rect") && n.contains("axis-aligned rectilinear")), "notes {:?}", r.notes);
    // check of the fitted command under the same calibration passes
    let chk = json!({
        "schema": "scarpa.trace/1", "op": "check",
        "image": {"path": "aniso.png", "roi_px": roi},
        "calibration": {"kind": "paper_rect", "px": [40, 30, 480, 370], "paper_um": [0, 0, 110000, 100000]},
        "entity": command_object(r),
        "options": default_options()
    });
    let cout = run_check_value(&dir, &chk);
    assert!(cout.result.ok && cout.result.statistics.within_tolerance, "{:?}", cout.result.statistics);
    // fit and check measure the same command curve against the same ink
    assert_eq!(cout.result.statistics, r.statistics);
}

#[test]
fn fit_refuses_with_typed_reasons_and_no_command() {
    let dir = test_dir("refusals");

    // 1. blank ROI with an explicit fixed ink threshold: the threshold succeeds, finds
    //    zero ink pixels -> insufficient_ink (Otsu on a flat ROI is the separate
    //    ink_threshold_failed case tested below)
    let blank = scarpa_trace::synth::Canvas::new(W, H, 245);
    std::fs::write(dir.join("blank.png"), blank.to_png()).unwrap();
    let mut fixed_opts = default_options();
    fixed_opts["ink_threshold"] = json!(130);
    let spec = fit_spec("blank.png", [100.0, 100.0, 300.0, 250.0], "line", line_seed(), fixed_opts);
    let out = run_fit_value(&dir, &spec);
    let r = &out.result;
    assert!(!r.ok);
    assert_eq!(r.reason.as_deref(), Some("insufficient_ink"));
    assert!(r.command.is_none());
    assert_eq!(r.statistics.ink_points, 0);
    assert!(!r.statistics.within_tolerance);
    assert_eq!(out.result.exit_code(), 1);
    let (w, h, rgb) = decode_png_bytes(&out.overlay_png);
    assert_eq!((w, h), (200, 150));
    // No curve is drawn on an ink-less overlay: no curve-green, no whisker-magenta, and
    // red appears only in the small legend verdict text.
    assert_eq!(count_pixels(&rgb, is_green), 0);
    assert_eq!(count_pixels(&rgb, is_magenta), 0);
    assert!(count_pixels(&rgb, is_red) < 150, "red only in legend text: {}", count_pixels(&rgb, is_red));
    assert!(r.notes.iter().any(|n| n.contains("no ink pixels")));

    // 2. tiny ink blob far below min_support_px -> insufficient_support
    let mut small = scarpa_trace::synth::Canvas::new(W, H, 245);
    let dot = Curve::Circle { center: Pt::new(0.0, 42_000.0), radius: 500.0 }; // ~6.3 mm circumference -> ~60 px of ink at 4 px/mm
    dot.draw_on(&mut small, &calib(), 2.0, 25, true);
    std::fs::write(dir.join("small.png"), small.to_png()).unwrap();
    let mut opts = default_options();
    opts["min_support_px"] = json!(100);
    let spec = fit_spec("small.png", CIRCLE_ROI, "circle", circle_seed(), opts);
    let out = run_fit_value(&dir, &spec);
    let r = &out.result;
    assert!(!r.ok);
    assert_eq!(r.reason.as_deref(), Some("insufficient_support"));
    assert!(r.command.is_none());
    assert!(r.statistics.ink_points > 10, "ink {}", r.statistics.ink_points);
    assert!(r.statistics.support_points < 100);
    assert!(!r.statistics.within_tolerance);
    assert_eq!(r.statistics.confidence, 0.0);
    assert!(r.notes.iter().any(|n| n.contains("statistics describe the seed curve")));

    // 3. ink present but the seed is far away -> insufficient_support
    render(&dir, "line.png", &[&line_truth()], 3.0, true, 0);
    let far_seed = json!({"a_um": um(-40.0, 40.0), "b_um": um(40.0, 75.0)});
    let out = run_fit_value(&dir, &fit_spec("line.png", LINE_ROI, "line", far_seed, default_options()));
    assert!(!out.result.ok);
    assert_eq!(out.result.reason.as_deref(), Some("insufficient_support"));
    assert!(out.result.command.is_none());

    // 4. collinear circle seed points -> degenerate_seed
    let bad_circle = json!({"points_um": [um(-10.0, 10.0), um(0.0, 15.0), um(10.0, 20.0)]});
    let out = run_fit_value(&dir, &fit_spec("line.png", LINE_ROI, "circle", bad_circle, default_options()));
    assert!(!out.result.ok);
    assert_eq!(out.result.reason.as_deref(), Some("degenerate_seed"));
    assert!(out.result.command.is_none());

    // 5. arc seed from points whose start and end coincide -> full_turn_arc
    let full_turn = json!({"points_um": [um(-10.0, 42.0), um(0.0, 52.0), um(-10.0, 42.0)]});
    let out = run_fit_value(&dir, &fit_spec("line.png", LINE_ROI, "arc", full_turn, default_options()));
    assert!(!out.result.ok);
    assert_eq!(out.result.reason.as_deref(), Some("full_turn_arc"));
    assert!(out.result.command.is_none());

    // 6. arc seed almost a full turn on full-circle ink -> cannot_fit (honest, no guess)
    render(&dir, "circle.png", &[&circle_truth()], 3.0, true, 0);
    let nearly_full = json!({"center_um": um(0.0, 42.0), "radius_um": 24_000.0, "start_mdeg": 0, "sweep_mdeg": 359_900});
    let out = run_fit_value(&dir, &fit_spec("circle.png", CIRCLE_ROI, "arc", nearly_full, default_options()));
    let r = &out.result;
    assert!(!r.ok);
    assert_eq!(r.reason.as_deref(), Some("cannot_fit"));
    assert!(r.command.is_none());
    assert!(r.statistics.support_points >= 30, "support was sufficient; the fit itself is refused: {:?}", r.statistics);
    assert!(!r.statistics.within_tolerance);
}

#[test]
fn fit_flat_roi_reports_ink_threshold_failure() {
    let dir = test_dir("flat");
    // Uniform dark-ish ROI: Otsu has no two populated classes -> typed failure, not a guess.
    let canvas = scarpa_trace::synth::Canvas::new(W, H, 128);
    std::fs::write(dir.join("flat.png"), canvas.to_png()).unwrap();
    let spec = fit_spec("flat.png", [100.0, 100.0, 300.0, 250.0], "line", line_seed(), default_options());
    let out = run_fit_value(&dir, &spec);
    assert!(!out.result.ok);
    assert_eq!(out.result.reason.as_deref(), Some("ink_threshold_failed"));
    assert!(out.result.command.is_none());
    assert_eq!(out.result.exit_code(), 1);
    assert!(out.result.notes.iter().any(|n| n.contains("ink_threshold_failed")));
}

#[test]
fn fit_reports_half_stroke_width_honestly_and_fails_tight_tolerance() {
    let dir = test_dir("stroke-width");
    // A 5 px wide stroke has a half-width of ~2.5 px; the residual of a perfect centreline
    // fit is the stroke scatter, so the default 2 px tolerance must report failure.
    render(&dir, "wide.png", &[&circle_truth()], 5.0, true, 0);
    let spec = fit_spec("wide.png", CIRCLE_ROI, "circle", circle_seed(), default_options());
    let out = run_fit_value(&dir, &spec);
    let r = &out.result;
    assert!(r.ok, "fit still produces a command");
    let cmd = r.command.as_ref().expect("command");
    let radius = args_i64(&cmd.args, "radius_um") as f64;
    approx(radius, 24_000.0, 300.0, "wide-stroke radius is still unbiased");
    let s = &r.statistics;
    assert!(s.rms_px > 1.2 && s.rms_px < 1.9, "rms {}", s.rms_px);
    assert!(s.max_px > 2.0, "max {}", s.max_px);
    assert!(!s.within_tolerance, "5 px stroke exceeds the 2 px tolerance: {s:?}");
    assert!(s.confidence < 0.7, "confidence {}", s.confidence);
    assert!(r.notes.iter().any(|n| n.contains("outside tolerance")), "notes {:?}", r.notes);
    // the overlay shows the red curve when outside tolerance
    let (_, _, rgb) = decode_png_bytes(&out.overlay_png);
    assert!(count_pixels(&rgb, is_red) > 200, "red curve pixels");
    assert!(count_pixels(&rgb, is_green) < 50, "no green curve pixels");
    // with a declared 3 px tolerance the same fit passes; thresholds are data, not assertions
    let mut relaxed = default_options();
    relaxed["max_residual_px"] = json!(3.0);
    let out2 = run_fit_value(&dir, &fit_spec("wide.png", CIRCLE_ROI, "circle", circle_seed(), relaxed));
    assert!(out2.result.statistics.within_tolerance, "{:?}", out2.result.statistics);
    let (_, _, rgb2) = decode_png_bytes(&out2.overlay_png);
    assert!(count_pixels(&rgb2, is_green) > 200, "green curve pixels when within tolerance");
    assert_eq!(count_pixels(&rgb2, is_red), 0);
}

#[test]
fn fit_survives_speckle_noise_and_hard_edges_and_custom_layer() {
    let dir = test_dir("noise");
    render(&dir, "noisy.png", &[&line_truth()], 3.0, true, 70);
    let mut opts = default_options();
    opts["max_residual_px"] = json!(3.5);
    let mut spec = fit_spec("noisy.png", LINE_ROI, "line", line_seed(), opts);
    spec["layer"] = json!("walls");
    let out = run_fit_value(&dir, &spec);
    let r = &out.result;
    assert!(r.ok, "{:?}", r.notes);
    let cmd = r.command.as_ref().unwrap();
    assert_eq!(cmd.args["layer"], "walls");
    let a = args_point_um(&cmd.args, "a_um");
    let b = args_point_um(&cmd.args, "b_um");
    assert!(dist_pts(a, Pt::new(-40_000.0, 10_000.0)) < 900.0, "a={a:?}");
    assert!(dist_pts(b, Pt::new(40_000.0, 60_000.0)) < 900.0, "b={b:?}");
    let s = &r.statistics;
    assert!(s.rms_px < 1.6, "rms {}", s.rms_px);
    assert!(s.within_tolerance, "{s:?}");

    // explicit fixed ink threshold option works on a hard-edged (bitonal) image
    render(&dir, "hard.png", &[&line_truth()], 2.5, false, 0);
    let mut opts = default_options();
    opts["ink_threshold"] = json!(128);
    let spec = fit_spec("hard.png", LINE_ROI, "line", line_seed(), opts);
    let out = run_fit_value(&dir, &spec);
    assert!(out.result.ok && out.result.statistics.within_tolerance, "{:?}", out.result.statistics);
    assert!(out.result.notes.iter().any(|n| n.contains("fixed threshold 128")));
}

#[test]
fn fit_tolerates_a_rough_seed_within_the_association_radius_and_reports_coverage() {
    let dir = test_dir("seed-quality");
    render(&dir, "bez.png", &[&bezier_truth()], 3.0, true, 0);
    // Good seed: curve computed with the default 3 px association radius.
    let out = run_fit_value(&dir, &fit_spec("bez.png", BEZIER_ROI, "bezier", bezier_seed(), default_options()));
    assert!(out.result.ok && out.result.statistics.within_tolerance);
    assert!(out.result.statistics.coverage >= 0.98);
    // Huge association radius: other ink is still absent here, support stays the stroke,
    // but pixels up to assoc radius now count; stats stay honest about what was measured.
    let mut opts = default_options();
    opts["assoc_radius_px"] = json!(6.0);
    let out = run_fit_value(&dir, &fit_spec("bez.png", BEZIER_ROI, "bezier", bezier_seed(), opts));
    assert!(out.result.ok);
    assert!(out.result.notes.iter().any(|n| n.contains("association radius 6 px")));
}
