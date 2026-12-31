//! `check` integration tests: authored curves (command args, command object, entity JSON)
//! measured against synthetic ink; tolerance, coverage gate, bad entities, calibration.

mod common;

use common::*;
use serde_json::json;

#[test]
fn check_accepts_command_args_command_object_and_entity_json() {
    let dir = test_dir("check-line");
    render(&dir, "line.png", &[&line_truth()], 3.0, true, 0);
    let truth_args = json!({"layer": "0", "a_um": [-40_000, 10_000], "b_um": [40_000, 60_000]});

    // 1. plain command args + spec.model
    let spec = check_spec("line.png", LINE_ROI, Some("line"), truth_args.clone(), default_options());
    let out = run_check_value(&dir, &spec);
    let r = &out.result;
    assert!(r.ok);
    assert_eq!(r.schema, "scarpa.trace.result/1");
    assert_eq!(r.op, "check");
    assert_eq!(r.model, "line");
    assert!(r.command.is_none());
    assert!(r.reason.is_none());
    let s = &r.statistics;
    assert!(s.within_tolerance, "truth line must pass: {s:?}");
    assert!(s.coverage >= 0.99, "coverage {}", s.coverage);
    assert!(s.rms_px > 0.3 && s.rms_px < 1.1, "rms {}", s.rms_px);
    assert!(s.max_px <= 2.0, "max {}", s.max_px);
    assert!(s.support_points > 800);
    approx(s.rms_um, s.rms_px * 250.0, 3.0, "rms_um");
    assert_eq!(r.exit_code(), 0);
    let (w, h, rgb) = decode_png_bytes(&out.overlay_png);
    assert_eq!((w, h), (400, 260));
    assert!(count_pixels(&rgb, is_green) > 200);
    assert_eq!(count_pixels(&rgb, is_red), 0);

    // 2. command object form {name, version, args}
    let cmd = json!({"name": "drawing.line.create", "version": 1, "args": truth_args});
    let out2 = run_check_value(&dir, &check_spec("line.png", LINE_ROI, None, cmd.clone(), default_options()));
    assert_eq!(out2.result.statistics, r.statistics);
    // 3. kind-tagged entity JSON without spec.model
    let entity = json!({"kind": "line", "a_um": [-40_000, 10_000], "b_um": [40_000, 60_000]});
    let out3 = run_check_value(&dir, &check_spec("line.png", LINE_ROI, None, entity, default_options()));
    assert_eq!(out3.result.statistics, r.statistics);
    // 4. kind-tagged entity wrapped with args
    let entity_args = json!({"kind": "line", "args": truth_args});
    let out4 = run_check_value(&dir, &check_spec("line.png", LINE_ROI, None, entity_args, default_options()));
    assert_eq!(out4.result.statistics, r.statistics);

    // determinism of check outputs
    let again = run_check_value(&dir, &spec);
    assert_eq!(out.result.to_json_bytes(), again.result.to_json_bytes());
    assert_eq!(out.overlay_png, again.overlay_png);
}

fn decode_png_bytes(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let img = image::load_from_memory(bytes).expect("overlay decodes").to_rgb8();
    let (w, h) = img.dimensions();
    (w, h, img.into_raw())
}

#[test]
fn check_passes_for_every_entity_kind_from_command_args() {
    let dir = test_dir("check-kinds");

    // circle
    render(&dir, "circle.png", &[&circle_truth()], 3.0, true, 0);
    let circle_cmd = json!({"name": "drawing.circle.create", "version": 1, "args": {"layer": "0", "center_um": [0, 42_000], "radius_um": 24_000}});
    let out = run_check_value(&dir, &check_spec("circle.png", CIRCLE_ROI, None, circle_cmd, default_options()));
    assert!(out.result.ok && out.result.statistics.within_tolerance, "{:?}", out.result.statistics);
    assert_eq!(out.result.model, "circle");

    // arc (with a small, honest tolerance margin)
    render(&dir, "arc.png", &[&arc_truth()], 3.0, true, 0);
    let arc_cmd = json!({"name": "drawing.arc.create", "version": 1, "args": {"layer": "0", "center_um": [5_000, 40_000], "radius_um": 28_000, "start_mdeg": 30_000, "sweep_mdeg": 110_000}});
    let out = run_check_value(&dir, &check_spec("arc.png", ARC_ROI, None, arc_cmd, default_options()));
    assert!(out.result.ok && out.result.statistics.within_tolerance, "{:?}", out.result.statistics);
    assert_eq!(out.result.model, "arc");

    // full ellipse (command args with default rotation/start/sweep where possible)
    render(&dir, "ell.png", &[&ellipse_truth()], 3.0, true, 0);
    let ell_cmd = json!({"name": "drawing.ellipse.create", "version": 1, "args": {"layer": "0", "center_um": [0, 42_000], "major_radius_um": 32_000, "minor_radius_um": 17_000, "rotation_mdeg": 30_000}});
    let out = run_check_value(&dir, &check_spec("ell.png", ELLIPSE_ROI, None, ell_cmd.clone(), default_options()));
    assert!(out.result.ok && out.result.statistics.within_tolerance, "{:?}", out.result.statistics);
    assert_eq!(out.result.model, "ellipse");
    // full ellipse with explicit start=0, sweep=360000 matches
    let mut args_explicit = ell_cmd["args"].clone();
    args_explicit["start_mdeg"] = json!(0);
    args_explicit["sweep_mdeg"] = json!(360_000);
    let out2 = run_check_value(&dir, &check_spec("ell.png", ELLIPSE_ROI, None, json!({"name": "drawing.ellipse.create", "version": 1, "args": args_explicit}), default_options()));
    assert_eq!(out2.result.statistics, out.result.statistics);

    // elliptical arc
    render(&dir, "earc.png", &[&ellipse_arc_truth()], 3.0, true, 0);
    let earc_entity = json!({"kind": "ellipse", "center_um": [0, 42_000], "major_radius_um": 30_000, "minor_radius_um": 18_000, "rotation_mdeg": 20_000, "start_mdeg": 30_000, "sweep_mdeg": 220_000});
    let out = run_check_value(&dir, &check_spec("earc.png", ELLIPSE_ARC_ROI, None, earc_entity, default_options()));
    assert!(out.result.ok && out.result.statistics.within_tolerance, "{:?}", out.result.statistics);

    // cubic Bezier as a degree-3 spline with 4 control points
    render(&dir, "bez.png", &[&bezier_truth()], 3.0, true, 0);
    let bez_cmd = json!({"name": "drawing.spline.create", "version": 1, "args": {"layer": "0", "control_points_um": [[-45_000, 15_000], [-25_000, 70_000], [25_000, 65_000], [45_000, 20_000]], "degree": 3, "closed": false}});
    let out = run_check_value(&dir, &check_spec("bez.png", BEZIER_ROI, None, bez_cmd, default_options()));
    assert!(out.result.ok && out.result.statistics.within_tolerance, "{:?}", out.result.statistics);
    assert_eq!(out.result.model, "spline");

    // closed quadratic spline
    render(&dir, "closed.png", &[&bspline_closed_truth()], 3.0, true, 0);
    let closed_entity = json!({"kind": "spline", "control_points_um": [[0, 22_000], [22_000, 20_000], [30_000, 42_000], [8_000, 60_000], [-16_000, 45_000]], "degree": 2, "closed": true});
    let out = run_check_value(&dir, &check_spec("closed.png", BSPLINE_CLOSED_ROI, None, closed_entity, default_options()));
    assert!(out.result.ok && out.result.statistics.within_tolerance, "{:?}", out.result.statistics);

    // spec model hint "bspline" is accepted for a spline entity
    let open_entity = json!({"kind": "spline", "control_points_um": [[-45_000, 20_000], [-30_000, 60_000], [-5_000, 25_000], [15_000, 65_000], [35_000, 25_000], [45_000, 50_000]], "degree": 3, "closed": false});
    render(&dir, "open.png", &[&bspline_open_truth()], 3.0, true, 0);
    let out = run_check_value(&dir, &check_spec("open.png", BSPLINE_OPEN_ROI, Some("bspline"), open_entity, default_options()));
    assert!(out.result.ok && out.result.statistics.within_tolerance, "{:?}", out.result.statistics);
    assert_eq!(out.result.model, "spline");
}

#[test]
fn check_rejects_bad_entities_with_measured_statistics_and_red_overlay() {
    let dir = test_dir("check-bad");
    render(&dir, "line.png", &[&line_truth()], 3.0, true, 0);

    // 1. line shifted 20 px (5 mm) sideways: no support, large curve-to-ink residual
    let shifted = json!({"a_um": [-40_000, 15_000], "b_um": [40_000, 65_000]});
    let out = run_check_value(&dir, &check_spec("line.png", LINE_ROI, Some("line"), shifted, default_options()));
    let r = &out.result;
    assert!(r.ok, "the check ran; the verdict is negative");
    assert_eq!(r.exit_code(), 1);
    assert!(!r.statistics.within_tolerance);
    assert_eq!(r.statistics.support_points, 0);
    assert_eq!(r.statistics.coverage, 0.0);
    assert!(r.statistics.rms_px > 15.0, "rms_px {}", r.statistics.rms_px);
    assert!(r.statistics.max_px >= r.statistics.rms_px);
    assert_eq!(r.statistics.confidence, 0.0);
    assert!(r.notes.iter().any(|n| n.contains("no ink within the association radius")), "notes {:?}", r.notes);
    let (_, _, rgb) = decode_png_bytes(&out.overlay_png);
    assert!(count_pixels(&rgb, is_red) > 200, "red curve when out of tolerance");
    assert_eq!(count_pixels(&rgb, is_green), 0);
    assert!(count_pixels(&rgb, is_magenta) > 200, "long residual whiskers from curve to ink");

    // 2. wrong circle radius (30 mm vs 24 mm ink): support only near the crossings
    render(&dir, "circle.png", &[&circle_truth()], 3.0, true, 0);
    let wrong_circle = json!({"center_um": [0, 42_000], "radius_um": 30_000});
    let out = run_check_value(&dir, &check_spec("circle.png", CIRCLE_ROI, Some("circle"), wrong_circle, default_options()));
    assert!(out.result.ok);
    assert!(!out.result.statistics.within_tolerance, "{:?}", out.result.statistics);
    assert!(out.result.statistics.coverage < 0.2, "coverage {}", out.result.statistics.coverage);
    assert_eq!(out.result.exit_code(), 1);

    // 3. overlong line inside the ROI: it lies on the ink from x=10..40 mm and then runs
    //    10 mm past the ink end (to x=50 mm, still inside the ROI). The residual over the
    //    supported ink is small, so only the coverage gate catches that a quarter of the
    //    authored curve lies on nothing.
    //    (max_residual_px is 3.0 here because the entity starts mid-stroke: supported ink
    //    pixels just behind its start are up to ~3 px away, which is geometry, not misfit.)
    let overlong = json!({"a_um": [10_000, 41_250], "b_um": [50_000, 66_250]});
    let mut base_opts = default_options();
    base_opts["max_residual_px"] = json!(3.0);
    let out = run_check_value(&dir, &check_spec("line.png", LINE_ROI, Some("line"), overlong.clone(), base_opts.clone()));
    let s = &out.result.statistics;
    assert!(out.result.ok);
    assert!(s.rms_px < 1.2, "rms {}", s.rms_px);
    assert!(s.max_px <= 3.0, "max {}", s.max_px);
    assert!(s.support_points > 300 && s.support_points < 700, "support {}", s.support_points);
    assert!(s.coverage > 0.70 && s.coverage < 0.80, "coverage {}", s.coverage);
    assert!(!s.within_tolerance, "under-covered curve must fail the coverage gate: {s:?}");
    assert_eq!(out.result.exit_code(), 1);
    let (_, _, rgb) = decode_png_bytes(&out.overlay_png);
    assert!(count_pixels(&rgb, is_red) > 100, "red curve when outside tolerance");
    // lowering min_coverage turns the same measurement into a pass (the residual is fine)
    base_opts["min_coverage"] = json!(0.65);
    let out2 = run_check_value(&dir, &check_spec("line.png", LINE_ROI, Some("line"), overlong, base_opts));
    assert!(out2.result.statistics.within_tolerance, "{:?}", out2.result.statistics);
    assert!(count_pixels(&decode_png_bytes(&out2.overlay_png).2, is_green) > 100);

    // 3b. a line covering only the second half of the ink, with a 1 px association radius so
    //     the ink just behind its start (3 px away) is not dragged into the residual: the
    //     curve lies on ink (coverage 1.0) and passes, but support_points shows it only
    //     explains part of the ink. Check cannot know the ROI's stroke was meant to be longer.
    let half = json!({"a_um": [0, 35_000], "b_um": [40_000, 60_000]});
    let mut tight_assoc = default_options();
    tight_assoc["assoc_radius_px"] = json!(1.0);
    let out_half = run_check_value(&dir, &check_spec("line.png", LINE_ROI, Some("line"), half.clone(), tight_assoc));
    assert_eq!(out_half.result.statistics.coverage, 1.0);
    assert!(out_half.result.statistics.within_tolerance, "{:?}", out_half.result.statistics);
    assert!(out_half.result.statistics.support_points < 600, "support {}", out_half.result.statistics.support_points);
    // With the default 3 px association radius, ink behind the start counts as support and
    // its distance to the segment (up to ~2.9 px) fails the default 2 px tolerance.
    let out_half_default = run_check_value(&dir, &check_spec("line.png", LINE_ROI, Some("line"), half, default_options()));
    assert_eq!(out_half_default.result.statistics.coverage, 1.0);
    assert!(out_half_default.result.statistics.support_points > 600);
    assert!(!out_half_default.result.statistics.within_tolerance, "{:?}", out_half_default.result.statistics);

    // 4. tight tolerance turns a good circle into a failure: thresholds are measured
    let good = json!({"center_um": [0, 42_000], "radius_um": 24_000});
    let mut strict = default_options();
    strict["max_residual_px"] = json!(0.3);
    let out3 = run_check_value(&dir, &check_spec("circle.png", CIRCLE_ROI, Some("circle"), good.clone(), strict));
    assert!(out3.result.ok);
    assert!(!out3.result.statistics.within_tolerance, "{:?}", out3.result.statistics);
    let out4 = run_check_value(&dir, &check_spec("circle.png", CIRCLE_ROI, Some("circle"), good, default_options()));
    assert!(out4.result.statistics.within_tolerance);

    // 5. weak support: min_support_px above the ink count fails even with a perfect curve
    let mut demanding = default_options();
    demanding["min_support_px"] = json!(100_000);
    let out5 = run_check_value(&dir, &check_spec("line.png", LINE_ROI, Some("line"), json!({"a_um": [-40_000, 10_000], "b_um": [40_000, 60_000]}), demanding));
    assert!(out5.result.ok);
    assert!(!out5.result.statistics.within_tolerance);
    assert_eq!(out5.result.exit_code(), 1);
}

#[test]
fn check_entity_spec_errors_are_typed() {
    let dir = test_dir("check-spec-errors");
    render(&dir, "line.png", &[&line_truth()], 3.0, true, 0);
    // Entity validation happens in `run_check` (after spec parsing); map both stages to a
    // typed error string. A valid entity/image would return Ok(()).
    let parse = |entity: serde_json::Value, model: Option<&str>| -> Result<(), String> {
        let spec = check_spec("line.png", LINE_ROI, model, entity, default_options());
        let parsed = scarpa_trace::spec::parse_spec(&spec, scarpa_trace::spec::Op::Check, &dir)
            .map_err(|e| e.to_string())?;
        match scarpa_trace::ops::run_check(&parsed) {
            Ok(_) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    };
    // kind mismatch between entity.kind and spec.model
    let err = parse(json!({"kind": "circle", "center_um": [0, 0], "radius_um": 10}), Some("line")).unwrap_err();
    assert!(err.contains("does not match"), "{err}");
    // command name mismatch with spec.model
    let err = parse(json!({"name": "drawing.circle.create", "version": 1, "args": {"center_um": [0, 0], "radius_um": 10}}), Some("line")).unwrap_err();
    assert!(err.contains("does not match"), "{err}");
    let _ = &dir;
    // unknown kind with no hint
    let err = parse(json!({"a_um": [0, 0], "b_um": [1, 0]}), None).unwrap_err();
    assert!(err.contains("entity kind is unknown"), "{err}");
    // untraceable command
    let err = parse(json!({"name": "drawing.polyline.create", "version": 1, "args": {"points_um": [[0, 0], [1, 0]]}}), None).unwrap_err();
    assert!(err.contains("not a traceable curve command"), "{err}");
    // invalid arc sweep (full turn must be a circle)
    let err = parse(json!({"center_um": [0, 0], "radius_um": 100, "start_mdeg": 0, "sweep_mdeg": 360_000}), Some("arc")).unwrap_err();
    assert!(err.contains("sweep_mdeg"), "{err}");
    // ellipse minor > major is refused per the entity contract
    let err = parse(json!({"center_um": [0, 0], "major_radius_um": 100, "minor_radius_um": 200}), Some("ellipse")).unwrap_err();
    assert!(err.contains("minor_radius_um"), "{err}");
    // spline degree > points-1 ("bspline" is the spec model name for spline entities)
    let err = parse(json!({"control_points_um": [[0, 0], [10, 0]], "degree": 3}), Some("bspline")).unwrap_err();
    assert!(err.contains("degree"), "{err}");
    // unknown spec model name
    let err = parse(json!({"center_um": [0, 0], "radius_um": 10}), Some("spline")).unwrap_err();
    assert!(err.contains("unknown model"), "{err}");
    // degenerate line
    let err = parse(json!({"a_um": [10, 10], "b_um": [10, 10]}), Some("line")).unwrap_err();
    assert!(err.contains("degenerate line"), "{err}");
    // command object without args
    let err = parse(json!({"name": "drawing.line.create", "version": 1}), None).unwrap_err();
    assert!(err.contains("args"), "{err}");
}
