//! CLI tests for `scarpa-trace`: exit codes 0/1/2, typed stderr, relative image paths,
//! atomic outputs, determinism, spec validation, calibration refusal and image formats.

mod common;

use std::io::Cursor;
use std::path::Path;
use std::process::{Command, Output};

use common::*;
use serde_json::{json, Value};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-trace")
}

fn run_cli(args: &[&str]) -> Output {
    Command::new(bin())
        .args(args)
        .output()
        .expect("run scarpa-trace")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn write_json(path: &Path, v: &Value) {
    std::fs::write(path, serde_json::to_string_pretty(v).unwrap()).unwrap();
}

fn read_result(dir: &Path) -> Value {
    let text = std::fs::read_to_string(dir.join("result.json")).expect("result.json exists");
    serde_json::from_str(&text).expect("result.json is valid JSON")
}

#[test]
fn cli_help_version_and_usage_errors_exit_2() {
    let help = run_cli(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(stdout(&help).contains("USAGE:"), "{}", stdout(&help));
    assert!(stdout(&help).contains("scarpa-trace fit   --spec SPEC.json --out DIR"));

    let ver = run_cli(&["--version"]);
    assert_eq!(ver.status.code(), Some(0));
    assert!(stdout(&ver).starts_with("scarpa-trace "));

    let no_args = run_cli(&[]);
    assert_eq!(no_args.status.code(), Some(2));
    assert!(stderr(&no_args).starts_with("scarpa-trace for usage:"), "{}", stderr(&no_args));

    let bad_sub = run_cli(&["draw", "--spec", "x.json", "--out", "out"]);
    assert_eq!(bad_sub.status.code(), Some(2));
    assert!(stderr(&bad_sub).contains("unknown subcommand"), "{}", stderr(&bad_sub));

    let missing_out = run_cli(&["fit", "--spec", "spec.json"]);
    assert_eq!(missing_out.status.code(), Some(2));
    assert!(stderr(&missing_out).contains("missing --out"), "{}", stderr(&missing_out));

    let missing_spec = run_cli(&["check", "--out", "out"]);
    assert_eq!(missing_spec.status.code(), Some(2));
    assert!(stderr(&missing_spec).contains("missing --spec"), "{}", stderr(&missing_spec));

    let unknown_flag = run_cli(&["fit", "--spec", "s.json", "--out", "o", "--fast"]);
    assert_eq!(unknown_flag.status.code(), Some(2));
    assert!(stderr(&unknown_flag).contains("unknown argument"), "{}", stderr(&unknown_flag));

    let dup = run_cli(&["fit", "--spec", "a.json", "--spec", "b.json", "--out", "o"]);
    assert_eq!(dup.status.code(), Some(2));
    assert!(stderr(&dup).contains("more than once"), "{}", stderr(&dup));

    let help_alone = run_cli(&["--help", "fit"]);
    assert_eq!(help_alone.status.code(), Some(2));
}

#[test]
fn cli_fit_then_check_end_to_end_with_relative_paths_and_determinism() {
    let dir = test_dir("cli-e2e");
    render(&dir, "crop.png", &[&circle_truth()], 3.0, true, 0);
    let spec_path = dir.join("fit.spec.json");
    write_json(&spec_path, &fit_spec("crop.png", CIRCLE_ROI, "circle", circle_seed(), default_options()));
    let out_dir = dir.join("out-fit");
    let out_dir_s = out_dir.to_string_lossy().into_owned();
    let spec_s = spec_path.to_string_lossy().into_owned();

    // run from a different working directory to prove image.path resolves relative to the spec
    let o = Command::new(bin())
        .current_dir(std::env::temp_dir())
        .args(["fit", "--spec", &spec_s, "--out", &out_dir_s])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "stderr: {}", stderr(&o));
    assert_eq!(stdout(&o), "", "fit prints nothing on success");
    assert_eq!(stderr(&o), "", "fit prints nothing on success");
    let result = read_result(&out_dir);
    assert_eq!(result["schema"], "scarpa.trace.result/1");
    assert_eq!(result["op"], "fit");
    assert_eq!(result["ok"], true);
    assert_eq!(result["model"], "circle");
    assert_eq!(result["command"]["name"], "drawing.circle.create");
    assert_eq!(result["command"]["version"], 1);
    assert_eq!(result["overlay"], "overlay.png");
    assert_eq!(result["statistics"]["within_tolerance"], true);
    assert!(result.get("reason").is_none(), "no reason key on success");
    let (w, h, _) = decode_png(&out_dir.join("overlay.png"));
    assert_eq!((w, h), (220, 230));

    // second run: byte-identical result.json and overlay.png
    let r1 = std::fs::read(out_dir.join("result.json")).unwrap();
    let p1 = std::fs::read(out_dir.join("overlay.png")).unwrap();
    let o2 = run_cli(&["fit", "--spec", &spec_s, "--out", &out_dir_s]);
    assert_eq!(o2.status.code(), Some(0));
    assert_eq!(r1, std::fs::read(out_dir.join("result.json")).unwrap());
    assert_eq!(p1, std::fs::read(out_dir.join("overlay.png")).unwrap());

    // check with the command object taken straight from result.json
    let check_spec_path = dir.join("check.spec.json");
    write_json(
        &check_spec_path,
        &check_spec("crop.png", CIRCLE_ROI, None, result["command"].clone(), default_options()),
    );
    let check_out = dir.join("out-check");
    let o3 = run_cli(&[
        "check",
        "--spec",
        &check_spec_path.to_string_lossy(),
        "--out",
        &check_out.to_string_lossy(),
    ]);
    assert_eq!(o3.status.code(), Some(0), "stderr: {}", stderr(&o3));
    let chk = read_result(&check_out);
    assert_eq!(chk["op"], "check");
    assert_eq!(chk["ok"], true);
    assert_eq!(chk["statistics"]["within_tolerance"], true);
    assert_eq!(chk["statistics"], result["statistics"], "fit stats == check stats for the emitted command");
    assert!(chk.get("command").is_none(), "check has no command");
    // deterministic check outputs
    let c1 = std::fs::read(check_out.join("result.json")).unwrap();
    let cp1 = std::fs::read(check_out.join("overlay.png")).unwrap();
    let o5 = run_cli(&[
        "check",
        "--spec",
        &check_spec_path.to_string_lossy(),
        "--out",
        &check_out.to_string_lossy(),
    ]);
    assert_eq!(o5.status.code(), Some(0));
    assert_eq!(c1, std::fs::read(check_out.join("result.json")).unwrap());
    assert_eq!(cp1, std::fs::read(check_out.join("overlay.png")).unwrap());

    // check with a bad entity: exit 1, result.json still written, ok true, within_tolerance false
    let bad_spec = dir.join("bad.spec.json");
    write_json(
        &bad_spec,
        &check_spec(
            "crop.png",
            CIRCLE_ROI,
            Some("circle"),
            json!({"center_um": [8000, 42_000], "radius_um": 30_000}),
            default_options(),
        ),
    );
    let bad_out = dir.join("out-bad");
    let o6 = run_cli(&[
        "check",
        "--spec",
        &bad_spec.to_string_lossy(),
        "--out",
        &bad_out.to_string_lossy(),
    ]);
    assert_eq!(o6.status.code(), Some(1), "bad check exits 1");
    assert!(stderr(&o6).contains("check outside tolerance"), "{}", stderr(&o6));
    let bad = read_result(&bad_out);
    assert_eq!(bad["ok"], true);
    assert_eq!(bad["statistics"]["within_tolerance"], false);

    // fit with no ink: exit 1, result.json written with ok:false and no command key
    // (fixed ink threshold so the threshold step succeeds and zero ink pixels are found)
    let blank = scarpa_trace::synth::Canvas::new(W, H, 240);
    std::fs::write(dir.join("blank.png"), blank.to_png()).unwrap();
    let blank_spec = dir.join("blank.spec.json");
    let mut blank_opts = default_options();
    blank_opts["ink_threshold"] = json!(100);
    write_json(&blank_spec, &fit_spec("blank.png", CIRCLE_ROI, "circle", circle_seed(), blank_opts));
    let blank_out = dir.join("out-blank");
    let o7 = run_cli(&[
        "fit",
        "--spec",
        &blank_spec.to_string_lossy(),
        "--out",
        &blank_out.to_string_lossy(),
    ]);
    assert_eq!(o7.status.code(), Some(1));
    assert!(stderr(&o7).contains("fit refused: insufficient_ink"), "{}", stderr(&o7));
    let refused = read_result(&blank_out);
    assert_eq!(refused["ok"], false);
    assert_eq!(refused["reason"], "insufficient_ink");
    assert!(refused.get("command").is_none(), "no command on refusal");
    assert!(blank_out.join("overlay.png").exists());
}

#[test]
fn cli_missing_calibration_is_refused_without_outputs() {
    let dir = test_dir("cli-calib");
    render(&dir, "crop.png", &[&line_truth()], 3.0, true, 0);
    for tag in ["absent", "null", "empty"] {
        let mut spec = fit_spec("crop.png", LINE_ROI, "line", line_seed(), default_options());
        match tag {
            "absent" => {
                spec.as_object_mut().unwrap().remove("calibration");
            }
            "null" => spec["calibration"] = json!(null),
            _ => spec["calibration"] = json!({}),
        }
        let spec_path = dir.join(format!("nocal-{tag}.json"));
        write_json(&spec_path, &spec);
        let out_dir = dir.join(format!("out-{tag}"));
        let o = run_cli(&[
            "fit",
            "--spec",
            &spec_path.to_string_lossy(),
            "--out",
            &out_dir.to_string_lossy(),
        ]);
        assert_eq!(o.status.code(), Some(1), "{tag}: {}", stderr(&o));
        let se = stderr(&o);
        assert!(se.starts_with(&format!("scarpa-trace for {}", spec_path.display())), "{se}");
        assert!(se.contains("calibration required"), "{tag}: {se}");
        assert!(!out_dir.join("result.json").exists(), "{tag}: no result.json");
        assert!(!out_dir.join("overlay.png").exists(), "{tag}: no overlay.png");
        assert!(!out_dir.exists(), "{tag}: output dir not created");
    }
    // same refusal for check
    let mut spec = check_spec("crop.png", LINE_ROI, Some("line"), json!({"a_um": [-40_000, 10_000], "b_um": [40_000, 60_000]}), default_options());
    spec.as_object_mut().unwrap().remove("calibration");
    let spec_path = dir.join("nocal-check.json");
    write_json(&spec_path, &spec);
    let out_dir = dir.join("out-check-nocal");
    let o = run_cli(&[
        "check",
        "--spec",
        &spec_path.to_string_lossy(),
        "--out",
        &out_dir.to_string_lossy(),
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("calibration required"), "{}", stderr(&o));
    assert!(!out_dir.join("result.json").exists());
}

#[test]
fn cli_spec_validation_errors_exit_1_and_write_nothing() {
    let dir = test_dir("cli-spec-errors");
    render(&dir, "crop.png", &[&line_truth()], 3.0, true, 0);
    let base_fit = fit_spec("crop.png", LINE_ROI, "line", line_seed(), default_options());

    let cases: Vec<(&str, Value, &str)> = vec![
        ("bad-schema", {
            let mut s = base_fit.clone();
            s["schema"] = json!("scarpa.trace/2");
            s
        }, "unsupported spec schema"),
        ("op-mismatch", {
            let mut s = base_fit.clone();
            s["op"] = json!("check");
            s
        }, "does not match the subcommand"),
        ("bad-model", {
            let mut s = base_fit.clone();
            s["model"] = json!("parabola");
            s
        }, "unknown model"),
        ("missing-seed", {
            let mut s = base_fit.clone();
            s.as_object_mut().unwrap().remove("seed");
            s
        }, "spec.seed is required"),
        ("bad-seed-shape", {
            let mut s = base_fit.clone();
            s["seed"] = json!({"a_um": [0, 0]});
            s
        }, "invalid seed"),
        ("unknown-option", {
            let mut s = base_fit.clone();
            s["options"] = json!({"max_residual": 2.0});
            s
        }, "unknown options key"),
        ("bad-option-value", {
            let mut s = base_fit.clone();
            s["options"] = json!({"max_residual_px": -1});
            s
        }, "max_residual_px must be > 0"),
        ("roi-outside", {
            let mut s = base_fit.clone();
            s["image"]["roi_px"] = json!([600, 600, 700, 700]);
            s
        }, "image.roi_px"),
        ("roi-inverted", {
            let mut s = base_fit.clone();
            s["image"]["roi_px"] = json!([300, 100, 100, 200]);
            s
        }, "roi_px must satisfy"),
        ("missing-image", {
            let mut s = base_fit.clone();
            s["image"]["path"] = json!("nope.png");
            s
        }, "cannot open image"),
        ("empty-layer", {
            let mut s = base_fit.clone();
            s["layer"] = json!("");
            s
        }, "spec.layer"),
    ];
    for (name, spec, needle) in cases {
        let spec_path = dir.join(format!("{name}.json"));
        write_json(&spec_path, &spec);
        let out_dir = dir.join(format!("out-{name}"));
        let o = run_cli(&[
            "fit",
            "--spec",
            &spec_path.to_string_lossy(),
            "--out",
            &out_dir.to_string_lossy(),
        ]);
        assert_eq!(o.status.code(), Some(1), "{name}: {}", stderr(&o));
        let se = stderr(&o);
        assert!(se.contains(needle), "{name}: stderr {se:?} missing {needle:?}");
        assert!(!out_dir.exists(), "{name}: no outputs on spec error");
    }

    // not valid JSON at all
    let bad_json = dir.join("bad.json");
    std::fs::write(&bad_json, "{ not json").unwrap();
    let o = run_cli(&["fit", "--spec", &bad_json.to_string_lossy(), "--out", &dir.join("out-json").to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("not valid JSON"), "{}", stderr(&o));

    // check op mismatch: spec says fit but subcommand is check
    let fit_path = dir.join("fit-for-check.json");
    write_json(&fit_path, &base_fit);
    let o = run_cli(&["check", "--spec", &fit_path.to_string_lossy(), "--out", &dir.join("out-x").to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("does not match the subcommand"), "{}", stderr(&o));

    // --spec=PATH inline form is accepted
    let inline_out = dir.join("out-inline");
    let inline_arg = format!("--spec={}", fit_path.to_string_lossy());
    let o = run_cli(&["check", &inline_arg, "--out", &inline_out.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1), "still refused for op mismatch, not for usage");
    assert!(stderr(&o).contains("does not match the subcommand"), "{}", stderr(&o));

    // check spec missing entity
    let mut chk = check_spec("crop.png", LINE_ROI, Some("line"), json!({}), default_options());
    chk.as_object_mut().unwrap().remove("entity");
    let p = dir.join("no-entity.json");
    write_json(&p, &chk);
    let o = run_cli(&["check", "--spec", &p.to_string_lossy(), "--out", &dir.join("out-ne").to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("spec.entity is required"), "{}", stderr(&o));

    // check spec with an invalid entity (kind mismatch)
    let p = dir.join("bad-entity.json");
    write_json(&p, &check_spec("crop.png", LINE_ROI, Some("circle"), json!({"a_um": [0, 0], "b_um": [5, 0]}), default_options()));
    let o = run_cli(&["check", "--spec", &p.to_string_lossy(), "--out", &dir.join("out-be").to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("invalid entity"), "{}", stderr(&o));
}

#[test]
fn cli_decodes_png_tiff_jpeg_and_rgba_png_inputs() {
    let dir = test_dir("cli-formats");
    // Build a grayscale raster of the circle once.
    let mut c = scarpa_trace::synth::Canvas::new(W, H, 245);
    circle_truth().draw_on(&mut c, &calib(), 3.0, 25, true);
    std::fs::write(dir.join("circle.png"), c.to_png()).unwrap();

    // TIFF (lossless) via the image crate
    let gray = image::GrayImage::from_raw(W as u32, H as u32, c.luma.clone()).unwrap();
    let mut tiff_buf = Vec::new();
    image::DynamicImage::ImageLuma8(gray.clone())
        .write_to(&mut Cursor::new(&mut tiff_buf), image::ImageFormat::Tiff)
        .expect("encode tiff");
    std::fs::write(dir.join("circle.tiff"), &tiff_buf).unwrap();

    // JPEG (lossy)
    let mut jpeg_buf = Vec::new();
    image::DynamicImage::ImageLuma8(gray.clone())
        .write_to(&mut Cursor::new(&mut jpeg_buf), image::ImageFormat::Jpeg)
        .expect("encode jpeg");
    std::fs::write(dir.join("circle.jpg"), &jpeg_buf).unwrap();

    // RGBA PNG with opaque alpha via the image crate
    let rgba = image::DynamicImage::ImageLuma8(gray).to_rgba8();
    let mut rgba_buf = Vec::new();
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut Cursor::new(&mut rgba_buf), image::ImageFormat::Png)
        .expect("encode rgba png");
    std::fs::write(dir.join("circle-rgba.png"), &rgba_buf).unwrap();

    let cases: [(&str, f64, f64); 4] = [
        ("circle.png", 300.0, 2.0),
        ("circle-rgba.png", 300.0, 2.0),
        ("circle.tiff", 300.0, 2.0),
        // JPEG ringing shifts the Otsu ink boundary slightly; allow a coarser centre/radius
        ("circle.jpg", 1200.0, 2.5),
    ];
    for (i, (file, param_tol, res_tol)) in cases.iter().enumerate() {
        let out_dir = dir.join(format!("out-{i}"));
        let mut opts = default_options();
        opts["max_residual_px"] = json!(res_tol);
        let spec_path = dir.join(format!("fmt-{i}.json"));
        write_json(&spec_path, &fit_spec(file, CIRCLE_ROI, "circle", circle_seed(), opts));
        let o = run_cli(&[
            "fit",
            "--spec",
            &spec_path.to_string_lossy(),
            "--out",
            &out_dir.to_string_lossy(),
        ]);
        assert_eq!(o.status.code(), Some(0), "{file}: stderr {}", stderr(&o));
        let r = read_result(&out_dir);
        assert_eq!(r["ok"], true, "{file}: {r}");
        let cx = r["command"]["args"]["center_um"][0].as_f64().unwrap();
        let cy = r["command"]["args"]["center_um"][1].as_f64().unwrap();
        let rad = r["command"]["args"]["radius_um"].as_f64().unwrap();
        let dc = ((cx - 0.0f64).powi(2) + (cy - 42_000.0).powi(2)).sqrt();
        assert!(dc <= *param_tol, "{file}: center off by {dc} um");
        assert!((rad - 24_000.0).abs() <= *param_tol, "{file}: radius {rad}");
        assert_eq!(r["statistics"]["within_tolerance"], true, "{file}: {}", r["statistics"]);
    }

    // an unsupported/garbage file is a typed image error (exit 1, no outputs)
    std::fs::write(dir.join("junk.png"), b"not an image").unwrap();
    let spec_path = dir.join("junk.json");
    write_json(&spec_path, &fit_spec("junk.png", CIRCLE_ROI, "circle", circle_seed(), default_options()));
    let out_dir = dir.join("out-junk");
    let o = run_cli(&["fit", "--spec", &spec_path.to_string_lossy(), "--out", &out_dir.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("image:"), "{}", stderr(&o));
    assert!(!out_dir.exists());
}
