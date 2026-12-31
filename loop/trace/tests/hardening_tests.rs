//! Review-001 hardening regression tests for `scarpa-trace`:
//! * flattening tolerance refusals (`flatten_tolerance_exceeded`) instead of silent overruns;
//! * spline fit control-point cap (64) and check of a 1024-point spline entity;
//! * ink budget (`too_many_ink_points`) and dense-ROI indexed measurement;
//! * strict/bounded seed parsing;
//! * oversized image headers rejected from the header before decode, corrupt images typed;
//! * atomic rollback (unit tests live in `src/atomic.rs`).

mod common;

use std::process::Command;
use std::time::Instant;

use common::*;
use scarpa_trace::curve::{parse_entity_json, Curve};
use scarpa_trace::geom::Pt;
use scarpa_trace::synth::Canvas;
use serde_json::{json, Value};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-trace")
}

fn run_cli(args: &[&str]) -> std::process::Output {
    Command::new(bin()).args(args).output().expect("run scarpa-trace")
}

fn stderr_of(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn decode_overlay_png(bytes: &[u8]) -> (u32, u32) {
    let img = image::load_from_memory(bytes).expect("overlay decodes").to_rgb8();
    img.dimensions()
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Valid PNG bytes (8x8 canvas) whose IHDR declares `w x h` with a fixed-up CRC.
fn patched_dims_png(w: u32, h: u32) -> Vec<u8> {
    let mut bytes = Canvas::new(8, 8, 255).to_png();
    bytes[16..20].copy_from_slice(&w.to_be_bytes());
    bytes[20..24].copy_from_slice(&h.to_be_bytes());
    let crc = crc32(&bytes[12..29]);
    bytes[29..33].copy_from_slice(&crc.to_be_bytes());
    bytes
}

/// 1024 control points evenly spaced on a circle (paper µm), closed cubic periodic spline.
fn circle_spline_1024() -> Curve {
    let center = Pt::new(0.0, 42_000.0);
    let radius = 24_000.0;
    let control: Vec<Pt> = (0..1024)
        .map(|i| {
            let t = std::f64::consts::TAU * i as f64 / 1024.0;
            Pt::new(center.x + radius * t.cos(), center.y + radius * t.sin())
        })
        .collect();
    Curve::Spline {
        control,
        degree: 3,
        closed: true,
    }
}

fn entity_json(c: &Curve) -> Value {
    match c {
        Curve::Circle { center, radius } => json!({
            "kind": "circle", "center_um": [center.x as i64, center.y as i64], "radius_um": radius.round() as i64
        }),
        Curve::Spline { control, degree, closed } => json!({
            "kind": "spline",
            "control_points_um": control.iter().map(|p| json!([p.x.round() as i64, p.y.round() as i64])).collect::<Vec<_>>(),
            "degree": degree,
            "closed": closed
        }),
        _ => panic!("entity_json helper: unsupported curve"),
    }
}

// ---------------------------------------------------------------------------------------
// Flattening refusals in fit / check
// ---------------------------------------------------------------------------------------

#[test]
fn check_refuses_curves_that_cannot_meet_the_sagitta_tolerance() {
    let dir = test_dir("hard-flatten-check");
    render(&dir, "circle.png", &[&circle_truth()], 3.0, true, 0);
    // 1. Entity within the allowed coordinate domain (a = b = 1e15 um) but impossible to
    //    flatten at 50 um within the 65536-chord budget: typed refusal, no fake fit.
    let huge = json!({
        "kind": "ellipse",
        "center_um": [0, 42000],
        "major_radius_um": 1e15,
        "minor_radius_um": 1e15,
        "rotation_mdeg": 0,
        "start_mdeg": 0,
        "sweep_mdeg": 360000
    });
    let spec = check_spec("circle.png", CIRCLE_ROI, None, huge, default_options());
    // The entity parses and validates (within the 1e15 domain), so this is a result
    // refusal, not a spec error.
    let parsed = parse_entity_json(&spec["entity"], None);
    assert!(parsed.is_ok(), "huge allowed entity parses: {:?}", parsed.err());
    let out = run_check_value(&dir, &spec);
    let r = &out.result;
    assert!(!r.ok, "must refuse rather than flatten beyond tolerance");
    assert_eq!(r.reason.as_deref(), Some("flatten_tolerance_exceeded"));
    assert_eq!(r.exit_code(), 1);
    assert_eq!(r.statistics.within_tolerance, false);
    assert!(r.statistics.ink_points > 1000, "ink was extracted: {}", r.statistics.ink_points);
    assert!(r.notes.iter().any(|n| n.contains("flatten_tolerance_exceeded") && n.contains("65536")), "notes {:?}", r.notes);
    assert_eq!(decode_overlay_png(&out.overlay_png), (220, 230));

    // 2. An ordinary circle entity with an absurd sagitta option is refused as well.
    let circle_entity = json!({"kind": "circle", "center_um": [0, 42000], "radius_um": 24000});
    let mut opts = default_options();
    opts["sagitta_um"] = json!(1e-9);
    let out = run_check_value(&dir, &check_spec("circle.png", CIRCLE_ROI, None, circle_entity, opts));
    assert!(!out.result.ok);
    assert_eq!(out.result.reason.as_deref(), Some("flatten_tolerance_exceeded"));
    assert!(out.result.notes.iter().any(|n| n.contains("sagitta_um")), "{:?}", out.result.notes);
    // And with the default 50 um sagitta the very same entity passes: the refusal is
    // about the tolerance request, not about the curve.
    let good = json!({"kind": "circle", "center_um": [0, 42000], "radius_um": 24000});
    let out_ok = run_check_value(&dir, &check_spec("circle.png", CIRCLE_ROI, None, good, default_options()));
    assert!(out_ok.result.ok && out_ok.result.statistics.within_tolerance);
}

#[test]
fn fit_refuses_a_seed_that_cannot_be_flattened_within_the_tolerance() {
    let dir = test_dir("hard-flatten-fit");
    render(&dir, "circle.png", &[&circle_truth()], 3.0, true, 0);
    // Huge ellipse seed (within the 1e15 um domain) on a valid circle image.
    let seed = json!({
        "center_um": [0, 42000],
        "major_radius_um": 1e14,
        "minor_radius_um": 5e13,
        "rotation_mdeg": 0,
        "start_mdeg": 0,
        "sweep_mdeg": 360000
    });
    let out = run_fit_value(&dir, &fit_spec("circle.png", CIRCLE_ROI, "ellipse", seed, default_options()));
    let r = &out.result;
    assert!(!r.ok);
    assert_eq!(r.reason.as_deref(), Some("flatten_tolerance_exceeded"));
    assert!(r.command.is_none(), "no command on flatten refusal");
    assert_eq!(r.exit_code(), 1);
    assert!(r.statistics.ink_points > 1000);
    assert!(!r.statistics.within_tolerance);
    assert!(r.notes.iter().any(|n| n.contains("flatten_tolerance_exceeded")), "{:?}", r.notes);
    let (_, _, rgb) = decode_overlay_png_rgb(&out.overlay_png);
    assert_eq!(count_pixels(&rgb, is_green), 0, "no fitted/seed curve drawn when refused");

    // Tiny sagitta makes even the ordinary circle seed un-flattenable: typed refusal.
    let mut opts = default_options();
    opts["sagitta_um"] = json!(1e-9);
    let out = run_fit_value(&dir, &fit_spec("circle.png", CIRCLE_ROI, "circle", circle_seed(), opts));
    assert!(!out.result.ok);
    assert_eq!(out.result.reason.as_deref(), Some("flatten_tolerance_exceeded"));
    assert!(out.result.command.is_none());
}

fn decode_overlay_png_rgb(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let img = image::load_from_memory(bytes).expect("overlay decodes").to_rgb8();
    let (w, h) = img.dimensions();
    (w, h, img.into_raw())
}

// ---------------------------------------------------------------------------------------
// Spline fit cap + large spline check
// ---------------------------------------------------------------------------------------

#[test]
fn bspline_fit_seed_control_points_are_capped_but_check_handles_1024() {
    let dir = test_dir("hard-spline-cap");
    let pt = |i: usize| -> Value {
        let t = std::f64::consts::TAU * i as f64 / 1024.0;
        json!([(24_000.0 * t.cos()).round() as i64, (42_000.0 + 24_000.0 * t.sin()).round() as i64])
    };
    render(&dir, "circle.png", &[&circle_truth()], 3.0, true, 0);

    // 65 control points: fit seed refused as a spec error naming the cap.
    let seed65 = json!({"control_points_um": (0..65).map(pt).collect::<Vec<_>>(), "degree": 3, "closed": true});
    let spec = fit_spec("circle.png", CIRCLE_ROI, "bspline", seed65, default_options());
    let err = scarpa_trace::spec::parse_spec(&spec, scarpa_trace::spec::Op::Fit, &dir).unwrap_err();
    assert!(err.contains("at most 64 control points"), "{err}");
    assert!(err.contains("65 points"), "{err}");
    // 1024 control points: also refused for fit with the same typed message.
    let seed1024 = json!({"control_points_um": (0..1024).map(pt).collect::<Vec<_>>(), "degree": 3, "closed": true});
    let spec = fit_spec("circle.png", CIRCLE_ROI, "bspline", seed1024, default_options());
    let err = scarpa_trace::spec::parse_spec(&spec, scarpa_trace::spec::Op::Fit, &dir).unwrap_err();
    assert!(err.contains("at most 64 control points"), "{err}");
    // 64 control points is accepted by the spec parser (cap boundary).
    let seed64 = json!({"control_points_um": (0..64).map(pt).collect::<Vec<_>>(), "degree": 3, "closed": true});
    let spec = fit_spec("circle.png", CIRCLE_ROI, "bspline", seed64, default_options());
    assert!(scarpa_trace::spec::parse_spec(&spec, scarpa_trace::spec::Op::Fit, &dir).is_ok());

    // check of a 1024-point closed cubic spline (control points on the 24 mm circle) on an
    // image drawn from that very spline: flattening + indexing must handle it normally.
    let spline = circle_spline_1024();
    let mut canvas = Canvas::new(W, H, 245);
    canvas
        .stroke_curve(&spline, &calib(), 3.0, 25, true, 20.0)
        .expect("1024-point spline flattens at 20 um");
    std::fs::write(dir.join("spline1024.png"), canvas.to_png()).unwrap();
    let spec = check_spec("spline1024.png", CIRCLE_ROI, Some("bspline"), entity_json(&spline), default_options());
    let t0 = Instant::now();
    let out = run_check_value(&dir, &spec);
    let elapsed = t0.elapsed();
    let r = &out.result;
    assert!(r.ok, "{:?}", r.notes);
    assert_eq!(r.model, "spline");
    assert!(r.statistics.ink_points > 1500, "ink {}", r.statistics.ink_points);
    assert!(r.statistics.coverage >= 0.99, "coverage {}", r.statistics.coverage);
    assert!(r.statistics.rms_px > 0.3 && r.statistics.rms_px < 1.2, "rms {}", r.statistics.rms_px);
    assert!(r.statistics.within_tolerance, "{:?}", r.statistics);
    assert!(r.notes.iter().any(|n| n.contains("spline degree 3 closed with 1024 control points")), "{:?}", r.notes);
    assert!(elapsed.as_secs_f64() < 20.0, "1024-point spline check took {elapsed:?} (debug)");
}

// ---------------------------------------------------------------------------------------
// Ink budget + dense ROI indexed measurement
// ---------------------------------------------------------------------------------------

/// 320x320 image with 60 dark horizontal stripes (2 px high, 240 px wide, rows 39..278):
/// 29 040 ink pixels inside ROI [30, 30, 290, 290].
fn dense_stripes_canvas() -> Canvas {
    let mut c = Canvas::new(320, 320, 245);
    for k in 0..60 {
        let y = 40.0 + 4.0 * k as f64;
        c.stroke_polyline(&[Pt::new(40.0, y), Pt::new(280.0, y)], false, 2.0, 25, false);
    }
    c
}

#[test]
fn too_many_ink_points_is_a_typed_refusal_and_the_budget_can_be_raised() {
    let dir = test_dir("hard-ink-budget");
    let canvas = dense_stripes_canvas();
    std::fs::write(dir.join("stripes.png"), canvas.to_png()).unwrap();
    let roi = [30.0, 30.0, 290.0, 290.0];
    let line = json!({"a_um": [-50_000, 40_000], "b_um": [50_000, 60_000]});

    // Fit with a 1000-ink budget: typed refusal with the full ink count, no command.
    let mut opts = default_options();
    opts["max_ink_points"] = json!(1000);
    let out = run_fit_value(&dir, &fit_spec("stripes.png", roi, "line", line_seed(), opts.clone()));
    let r = &out.result;
    assert!(!r.ok);
    assert_eq!(r.reason.as_deref(), Some("too_many_ink_points"));
    assert!(r.command.is_none());
    assert_eq!(r.statistics.ink_points, 29_040, "full ink count is still reported");
    assert_eq!(r.exit_code(), 1);
    assert!(r.notes.iter().any(|n| n.contains("too_many_ink_points") && n.contains("max_ink_points 1000")), "{:?}", r.notes);
    assert_eq!(decode_overlay_png(&out.overlay_png), (260, 260));

    // Check with the same budget: typed refusal (ok:false), not a measurement.
    let out = run_check_value(&dir, &check_spec("stripes.png", roi, Some("line"), line.clone(), opts.clone()));
    assert!(!out.result.ok);
    assert_eq!(out.result.reason.as_deref(), Some("too_many_ink_points"));
    assert_eq!(out.result.statistics.ink_points, 29_040);
    assert_eq!(out.result.exit_code(), 1);

    // Raising the budget within the hard ceiling lets the same measurement run.
    let mut raised = default_options();
    raised["max_ink_points"] = json!(40_000);
    let t0 = Instant::now();
    let out = run_check_value(&dir, &check_spec("stripes.png", roi, Some("line"), line.clone(), raised.clone()));
    let elapsed = t0.elapsed();
    let r = &out.result;
    assert!(r.ok, "check ran with the raised budget: {:?}", r.notes);
    assert_eq!(r.statistics.ink_points, 29_040);
    assert!(r.statistics.support_points > 0);
    assert!(!r.statistics.within_tolerance, "a single line does not explain dense stripes");
    // Dense ROI + 20k coverage samples + support residuals stay fast (indexed queries);
    // the old brute-force nearest-ink scan was ~20k x 28.8k = 5.8e8 distance evaluations.
    assert!(elapsed.as_secs_f64() < 20.0, "dense ROI check took {elapsed:?} (debug)");

    // Exactly at the budget is accepted; one below is refused.
    let mut exact = default_options();
    exact["max_ink_points"] = json!(29_040);
    let out = run_check_value(&dir, &check_spec("stripes.png", roi, Some("line"), line.clone(), exact));
    assert!(out.result.ok, "budget == ink count must be accepted: {:?}", out.result.reason);
    let mut below = default_options();
    below["max_ink_points"] = json!(29_039);
    let out = run_check_value(&dir, &check_spec("stripes.png", roi, Some("line"), line, below));
    assert!(!out.result.ok);
    assert_eq!(out.result.reason.as_deref(), Some("too_many_ink_points"));
    assert_eq!(out.result.statistics.ink_points, 29_040);

    // Option bounds: 0 and above the hard ceiling are spec errors.
    for bad in [0u64, 1_000_001u64] {
        let mut o = default_options();
        o["max_ink_points"] = json!(bad);
        let spec = check_spec("stripes.png", roi, Some("line"), json!({"a_um": [0, 0], "b_um": [1000, 0]}), o);
        let err = scarpa_trace::spec::parse_spec(&spec, scarpa_trace::spec::Op::Check, &dir).unwrap_err();
        assert!(err.contains("max_ink_points must be within 1..=1000000"), "{bad}: {err}");
    }
}

#[test]
fn dense_roi_with_a_many_segment_spline_stays_bounded() {
    let dir = test_dir("hard-dense-spline");
    let canvas = dense_stripes_canvas();
    std::fs::write(dir.join("stripes.png"), canvas.to_png()).unwrap();
    let roi = [30.0, 30.0, 290.0, 290.0];
    // 1024-point closed cubic spline (≈ 1000 Bézier pieces → thousands of chords) and a
    // 29 040-ink ROI: association and residuals use the curve BVH + ink kd-tree, so this
    // completes without quadratic blowup. (Brute force would be > 1e9 operations.)
    let spline = circle_spline_1024();
    let mut opts = default_options();
    opts["max_ink_points"] = json!(40_000);
    let spec = check_spec("stripes.png", roi, None, entity_json(&spline), opts);
    let t0 = Instant::now();
    let out = run_check_value(&dir, &spec);
    let elapsed = t0.elapsed();
    assert!(out.result.ok, "{:?}", out.result.notes);
    assert_eq!(out.result.statistics.ink_points, 29_040);
    assert!(elapsed.as_secs_f64() < 30.0, "dense spline check took {elapsed:?} (debug)");
}

// ---------------------------------------------------------------------------------------
// Strict seed parsing / bounds
// ---------------------------------------------------------------------------------------

#[test]
fn seeds_are_strict_and_bounded() {
    let dir = test_dir("hard-seed-bounds");
    let parse = |model: &str, seed: Value| -> Result<(), String> {
        let spec = fit_spec("unused.png", [0.0, 0.0, 10.0, 10.0], model, seed, default_options());
        scarpa_trace::spec::parse_spec(&spec, scarpa_trace::spec::Op::Fit, &dir).map(|_| ())
    };
    // Unknown seed keys are rejected (typos do not fall back to defaults).
    let err = parse("circle", json!({"center_um": [0, 0], "radius_um": 100, "colour": "red"})).unwrap_err();
    assert!(err.contains("unknown key \"colour\""), "{err}");
    let err = parse("ellipse", json!({"center_um": [0, 0], "major_radius_um": 200, "minor_radius_um": 100, "rot_mdeg": 5})).unwrap_err();
    assert!(err.contains("unknown key \"rot_mdeg\""), "{err}");
    let err = parse("line", json!({"a_um": [0, 0], "b_um": [10, 0], "points_um": [[0, 0], [1, 1], [2, 0]]})).unwrap_err();
    assert!(err.contains("unknown key \"points_um\""), "{err}");
    // Coordinate domain +-1e15 um.
    let err = parse("line", json!({"a_um": [0, 0], "b_um": [1e16, 0]})).unwrap_err();
    assert!(err.contains("coordinate domain"), "{err}");
    let err = parse("circle", json!({"center_um": [0, 0], "radius_um": 2e15})).unwrap_err();
    assert!(err.contains("coordinate domain"), "{err}");
    let err = parse("ellipse", json!({"center_um": [0, 0], "major_radius_um": 200, "minor_radius_um": 100, "rotation_mdeg": 1e10})).unwrap_err();
    assert!(err.contains("angle domain"), "{err}");
    let err = parse("arc", json!({"center_um": [0, 0], "radius_um": 100, "start_mdeg": -2e9, "sweep_mdeg": 90000})).unwrap_err();
    assert!(err.contains("angle domain"), "{err}");
    // Point-array caps.
    let many: Vec<Value> = (0..1030).map(|i| json!([i * 10, 0])).collect();
    let err = parse("circle", json!({"points_um": many})).unwrap_err();
    assert!(err.contains("at most 1024 points"), "{err}");
    let err = parse("bezier", json!({"control_points_um": [[0, 0], [1, 0], [2, 1], [3, 0], [4, 0]]})).unwrap_err();
    assert!(err.contains("at most 4 points"), "{err}");
    let err = parse("bspline", json!({"control_points_um": [[0, 0], [10, 0]], "degree": 3})).unwrap_err();
    assert!(err.contains("degree 3 exceeds"), "{err}");
    // Valid seeds still parse.
    assert!(parse("circle", json!({"center_um": [0, 42000], "radius_um": 24000})).is_ok());
    assert!(parse("ellipse", json!({"bbox_um": [-1000, 0, 1000, 500], "rotation_mdeg": 0})).is_ok());
    assert!(parse("bspline", json!({"control_points_um": [[0, 0], [10, 0], [20, 5]], "degree": 2, "closed": false})).is_ok());
    // Bbox corners outside the coordinate domain are refused.
    let err = parse("ellipse", json!({"bbox_um": [-1e16, 0, 1000, 500]})).unwrap_err();
    assert!(err.contains("coordinate domain"), "{err}");
}

#[test]
fn option_bounds_are_enforced() {
    let dir = test_dir("hard-option-bounds");
    let base = fit_spec("unused.png", [0.0, 0.0, 10.0, 10.0], "line", line_seed(), default_options());
    for (key, value, needle) in [
        ("max_residual_px", json!(1e9), "max_residual_px"),
        ("max_residual_px", json!(-1), "max_residual_px"),
        ("min_support_px", json!(10_000_001), "min_support_px"),
        ("min_support_px", json!(0), "min_support_px"),
        ("assoc_radius_px", json!(1001), "assoc_radius_px"),
        ("sagitta_um", json!(0), "sagitta_um"),
        ("sagitta_um", json!(1e9), "sagitta_um"),
        ("min_coverage", json!(1.5), "min_coverage"),
        ("ink_threshold", json!(300), "ink_threshold"),
        ("max_ink_points", json!(1_000_001), "max_ink_points"),
    ] {
        let mut spec = base.clone();
        let mut o = spec["options"].as_object().unwrap().clone();
        o.insert(key.to_string(), value.clone());
        spec["options"] = Value::Object(o);
        let err = scarpa_trace::spec::parse_spec(&spec, scarpa_trace::spec::Op::Fit, &dir).unwrap_err();
        assert!(err.contains(needle), "{key}={value}: {err}");
    }
}

// ---------------------------------------------------------------------------------------
// Image header / corrupt input via the CLI
// ---------------------------------------------------------------------------------------

#[test]
fn cli_rejects_oversized_image_header_fast_and_corrupt_images_typed() {
    let dir = test_dir("hard-cli-image");
    // 1. Oversized header: tiny file declaring 20000x20000 px.
    std::fs::write(dir.join("huge.png"), patched_dims_png(20_000, 20_000)).unwrap();
    let spec_path = dir.join("huge.spec.json");
    std::fs::write(
        &spec_path,
        serde_json::to_string_pretty(&fit_spec("huge.png", [0.0, 0.0, 100.0, 100.0], "line", line_seed(), default_options())).unwrap(),
    )
    .unwrap();
    let out_dir = dir.join("out-huge");
    let t0 = Instant::now();
    let o = run_cli(&["fit", "--spec", &spec_path.to_string_lossy(), "--out", &out_dir.to_string_lossy()]);
    let elapsed = t0.elapsed();
    assert_eq!(o.status.code(), Some(1), "stderr {}", stderr_of(&o));
    let se = stderr_of(&o);
    assert!(se.contains("image:") && se.contains("too large") && se.contains("20000x20000"), "{se}");
    assert!(se.contains("rejected from its header before decoding"), "{se}");
    assert!(!out_dir.exists(), "no outputs for an oversized image");
    assert!(elapsed.as_secs_f64() < 10.0, "oversized header rejection took {elapsed:?}");

    // 2. Pixel-cap overflow (6000x5000 = 30 MP) is also rejected from the header.
    std::fs::write(dir.join("big.png"), patched_dims_png(6_000, 5_000)).unwrap();
    let spec_path = dir.join("big.spec.json");
    std::fs::write(
        &spec_path,
        serde_json::to_string_pretty(&fit_spec("big.png", [0.0, 0.0, 100.0, 100.0], "line", line_seed(), default_options())).unwrap(),
    )
    .unwrap();
    let out_dir = dir.join("out-big");
    let o = run_cli(&["fit", "--spec", &spec_path.to_string_lossy(), "--out", &out_dir.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr_of(&o).contains("too large") && stderr_of(&o).contains("6000x5000"), "{}", stderr_of(&o));
    assert!(!out_dir.exists());

    // 2b. File-byte cap: a 64 MiB + 1 byte file is rejected from its metadata before parsing.
    {
        let big = dir.join("bigfile.png");
        std::fs::write(&big, b"placeholder").unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&big).unwrap();
        f.set_len(64 * 1024 * 1024 + 1).unwrap();
        drop(f);
        let spec_path = dir.join("bigfile.spec.json");
        std::fs::write(
            &spec_path,
            serde_json::to_string_pretty(&fit_spec("bigfile.png", [0.0, 0.0, 100.0, 100.0], "line", line_seed(), default_options())).unwrap(),
        )
        .unwrap();
        let out_dir = dir.join("out-bigfile");
        let t0 = Instant::now();
        let o = run_cli(&["fit", "--spec", &spec_path.to_string_lossy(), "--out", &out_dir.to_string_lossy()]);
        let elapsed = t0.elapsed();
        assert_eq!(o.status.code(), Some(1), "stderr {}", stderr_of(&o));
        let se = stderr_of(&o);
        assert!(se.contains("image:") && se.contains("image file") && se.contains("too large"), "{se}");
        assert!(se.contains("64 MiB") && se.contains("rejected before decoding"), "{se}");
        assert!(!out_dir.exists());
        assert!(elapsed.as_secs_f64() < 10.0, "file-size rejection took {elapsed:?}");
    }

    // 3. Corrupt/truncated files are typed image errors (exit 1), never panics.
    for (name, bytes) in [
        ("garbage.png", b"not a png".to_vec()),
        ("truncated.png", vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I']),
        ("fake.jpg", vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]),
    ] {
        std::fs::write(dir.join(name), &bytes).unwrap();
        let spec_path = dir.join(format!("{name}.json"));
        std::fs::write(
            &spec_path,
            serde_json::to_string_pretty(&fit_spec(name, [0.0, 0.0, 100.0, 100.0], "line", line_seed(), default_options())).unwrap(),
        )
        .unwrap();
        let out_dir = dir.join(format!("out-{name}"));
        let o = run_cli(&["fit", "--spec", &spec_path.to_string_lossy(), "--out", &out_dir.to_string_lossy()]);
        assert_eq!(o.status.code(), Some(1), "{name}: {}", stderr_of(&o));
        assert!(stderr_of(&o).contains("image:"), "{name}: {}", stderr_of(&o));
        assert!(!out_dir.exists(), "{name}: no outputs");
    }

    // 4. Fit seed with > 64 spline control points is a typed spec error via the CLI.
    let pt = |i: usize| -> Value {
        let t = std::f64::consts::TAU * i as f64 / 80.0;
        json!([(20_000.0 * t.cos()).round() as i64, (42_000.0 + 20_000.0 * t.sin()).round() as i64])
    };
    let seed = json!({"control_points_um": (0..80).map(pt).collect::<Vec<_>>(), "degree": 3, "closed": true});
    let spec_path = dir.join("seed80.spec.json");
    std::fs::write(
        &spec_path,
        serde_json::to_string_pretty(&fit_spec("huge.png", [0.0, 0.0, 100.0, 100.0], "bspline", seed, default_options())).unwrap(),
    )
    .unwrap();
    let out_dir = dir.join("out-seed80");
    let o = run_cli(&["fit", "--spec", &spec_path.to_string_lossy(), "--out", &out_dir.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1));
    let se = stderr_of(&o);
    assert!(se.contains("at most 64 control points") && se.contains("80 points"), "{se}");
    assert!(!out_dir.exists());
}
