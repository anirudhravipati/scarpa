//! End-to-end tests of the `scarpa-sense` binary: exit codes, typed stderr format, atomic
//! writes (no partial artifact on failure) and the three subcommands.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-sense")
}

fn temp_dir(tag: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "scarpa-sense-cli-{}-{}-{}",
        std::process::id(),
        tag,
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&str]) -> Output {
    Command::new(exe()).args(args).output().expect("failed to launch scarpa-sense")
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn dir_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

const SAMPLE_DXF: &str = "\
0
SECTION
2
ENTITIES
0
LINE
8
WALLS
10
0
20
0
11
100
21
50
0
ARC
10
50
20
50
40
20
50
350
51
20
0
CIRCLE
8
FURN
10
30
20
40
40
10
0
TEXT
8
NOTES
10
5
20
6
40
3.5
50
0
1
ROOM
0
ENDSEC
0
EOF
";

#[test]
fn help_exits_zero() {
    for args in [vec!["--help"], vec!["dxf", "--help"], vec!["synthetic", "--help"], vec!["image", "--help"]] {
        let o = run(&args);
        assert_eq!(o.status.code(), Some(0), "args {args:?}: {}", stderr(&o));
        let out = stdout(&o);
        assert!(out.contains("USAGE:"), "{out}");
        assert!(out.contains("scarpa.sensed/1"), "{out}");
        assert!(out.contains("dxf"), "{out}");
        assert!(out.contains("synthetic"), "{out}");
        assert!(out.contains("image"), "{out}");
    }
}

#[test]
fn usage_errors_exit_two_with_typed_stderr() {
    let dir = temp_dir("usage");
    let out_path = dir.join("out.json");
    let out_s = out_path.to_string_lossy().into_owned();
    let cases: Vec<Vec<String>> = vec![
        vec![],
        vec!["frobnicate".into()],
        vec!["dxf".into(), "only-one".into()],
        vec!["dxf".into(), "in.dxf".into(), out_s.clone(), "--units".into(), "inches".into()],
        vec!["dxf".into(), "in.dxf".into(), out_s.clone(), "--paper".into(), "420".into()],
        vec!["dxf".into(), "in.dxf".into(), out_s.clone(), "--paper".into(), "0x10".into()],
        vec!["dxf".into(), "in.dxf".into(), out_s.clone(), "--bogus".into()],
        vec!["dxf".into(), "in.dxf".into(), out_s.clone(), "--units".into()],
        vec!["synthetic".into(), "out.png".into()],
        vec!["synthetic".into(), "out.png".into(), "out.json".into(), "--noise".into(), "256".into()],
        vec!["synthetic".into(), "out.png".into(), "out.json".into(), "--noise".into(), "abc".into()],
        vec!["synthetic".into(), "out.png".into(), "out.json".into(), "--skew".into(), "30".into()],
        vec!["synthetic".into(), "out.png".into(), "out.json".into(), "--paper".into(), "nope".into()],
        vec!["synthetic".into(), "same.out".into(), "same.out".into()],
        vec!["synthetic".into(), "out.png".into(), "out.json".into(), "--out-png".into(), "x.png".into()],
        vec!["synthetic".into(), "--out-png".into(), "x.png".into()],
        vec!["synthetic".into(), "--out-png".into(), "x.png".into(), "--out-truth".into(), "x.json".into(), "extra".into()],
        vec!["image".into(), "in.png".into()],
        vec!["image".into(), "in.png".into(), "--out".into(), out_s.clone(), "--max-res".into(), "50".into()],
        vec!["image".into(), "in.png".into(), "--out".into(), out_s.clone(), "--max-res".into(), "ten".into()],
        vec!["image".into(), "in.png".into(), "--out".into(), out_s.clone(), "--paper".into(), "abc".into()],
        vec!["image".into(), "in.png".into(), "extra.png".into(), "--out".into(), out_s.clone()],
    ];
    for args in cases {
        let o = Command::new(exe()).args(&args).output().unwrap();
        let err = stderr(&o);
        assert_eq!(o.status.code(), Some(2), "args {args:?}: stderr {err}");
        assert!(err.starts_with("scarpa-sense for usage:"), "args {args:?}: {err}");
        assert!(stdout(&o).is_empty(), "args {args:?}");
    }
    // None of the usage errors wrote anything.
    assert!(dir_names(&dir).is_empty(), "{:?}", dir_names(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dxf_cli_writes_json() {
    let dir = temp_dir("dxf");
    let input = dir.join("plan.dxf");
    let output = dir.join("plan.sensed.json");
    fs::write(&input, SAMPLE_DXF).unwrap();
    let in_s = input.to_string_lossy().into_owned();
    let out_s = output.to_string_lossy().into_owned();

    let o = run(&["dxf", &in_s, &out_s]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(stdout(&o).is_empty());
    assert!(stderr(&o).is_empty(), "clean input must be silent: {}", stderr(&o));
    let bytes1 = fs::read(&output).unwrap();
    let v: Value = serde_json::from_slice(&bytes1).unwrap();
    assert_eq!(v["schema"], "scarpa.sensed/1");
    assert_eq!(v["source"]["kind"], "dxf");
    assert_eq!(v["source"]["name"], "plan.dxf");
    assert_eq!(v["source"]["sha256"], scarpa_sense::sha256_hex(SAMPLE_DXF.as_bytes()));
    assert_eq!(v["paper"]["width_um"], 420_000);
    assert_eq!(v["paper"]["height_um"], 297_000);
    assert_eq!(v["paper"]["calibration"], "known");
    let ents = v["entities"].as_array().unwrap();
    assert_eq!(ents.len(), 4);
    assert_eq!(ents[0]["layer"], "WALLS");
    assert_eq!(ents[1]["start_mdeg"], 350_000);
    assert_eq!(ents[1]["sweep_mdeg"], 30_000);
    assert_eq!(ents[2]["layer"], "FURN");
    assert_eq!(ents[3]["text"], "ROOM");
    assert_eq!(dir_names(&dir), vec!["plan.dxf", "plan.sensed.json"]);

    // Second run with options and the same output path: byte-identical, atomically replaced.
    let o = run(&["dxf", &in_s, &out_s, "--paper", "297x210", "--units", "cm"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let bytes2 = fs::read(&output).unwrap();
    assert_ne!(bytes1, bytes2);
    let v2: Value = serde_json::from_slice(&bytes2).unwrap();
    assert_eq!(v2["paper"]["width_um"], 297_000);
    assert_eq!(v2["paper"]["height_um"], 210_000);
    assert_eq!(v2["entities"][0]["a_um"], serde_json::json!([0, 0]));
    assert_eq!(v2["entities"][0]["b_um"], serde_json::json!([1_000_000, 500_000]));
    assert!(v2["paper"]["note"].as_str().unwrap().contains("declared cm"));
    let o = run(&["dxf", &in_s, &out_s, "--paper", "297x210", "--units", "cm"]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(fs::read(&output).unwrap(), bytes2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dxf_cli_warns_on_unsupported_entities_and_keeps_json() {
    let dir = temp_dir("dxfskip");
    let input = dir.join("mixed.dxf");
    let output = dir.join("mixed.sensed.json");
    let mixed = "\
0
SECTION
2
ENTITIES
0
INSERT
8
BLOCK
2
DOOR
10
5
20
5
0
HATCH
8
0
0
LINE
8
0
10
0
20
0
11
10
21
0
0
HATCH
8
0
0
ENDSEC
0
EOF
";
    fs::write(&input, mixed).unwrap();
    let in_s = input.to_string_lossy().into_owned();
    let out_s = output.to_string_lossy().into_owned();
    let o = run(&["dxf", &in_s, &out_s]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(stdout(&o).is_empty());
    assert_eq!(
        stderr(&o),
        "scarpa-sense: skipped 3 unsupported entities (HATCH=2, INSERT=1)\n"
    );
    let bytes = fs::read(&output).unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["schema"], "scarpa.sensed/1");
    let ents = v["entities"].as_array().unwrap();
    assert_eq!(ents.len(), 1);
    assert_eq!(ents[0]["kind"], "line");
    // Same input and command: warning and JSON bytes are identical.
    let o2 = run(&["dxf", &in_s, &out_s]);
    assert_eq!(o2.status.code(), Some(0));
    assert_eq!(stderr(&o2), stderr(&o));
    assert_eq!(fs::read(&output).unwrap(), bytes);
    assert_eq!(dir_names(&dir), vec!["mixed.dxf", "mixed.sensed.json"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dxf_cli_failure_is_typed_and_leaves_no_partial_output() {
    let dir = temp_dir("dxffail");
    let bad = dir.join("bad.dxf");
    let out = dir.join("out.json");
    fs::write(&bad, b"AutoCAD Binary DXF\r\n\x1a\0\x01\x02\x03").unwrap();
    let bad_s = bad.to_string_lossy().into_owned();
    let out_s = out.to_string_lossy().into_owned();

    let o = run(&["dxf", &bad_s, &out_s]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    let err = stderr(&o);
    assert!(err.starts_with(&format!("scarpa-sense for {bad_s}: dxf: ")), "{err}");
    assert!(err.contains("binary DXF"), "{err}");
    assert!(!out.exists());
    assert_eq!(dir_names(&dir), vec!["bad.dxf"]);

    // An existing output file must survive a failed run untouched.
    fs::write(&out, b"KEEP").unwrap();
    let o = run(&["dxf", &bad_s, &out_s]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(fs::read(&out).unwrap(), b"KEEP");
    assert_eq!(dir_names(&dir), vec!["bad.dxf", "out.json"]);

    // Missing input file.
    let missing = dir.join("missing.dxf");
    let missing_s = missing.to_string_lossy().into_owned();
    let o = run(&["dxf", &missing_s, &out_s]);
    assert_eq!(o.status.code(), Some(1));
    let err = stderr(&o);
    assert!(err.starts_with(&format!("scarpa-sense for {missing_s}: io: ")), "{err}");
    assert_eq!(fs::read(&out).unwrap(), b"KEEP");

    // Output directory does not exist: typed failure, no file.
    let good = dir.join("good.dxf");
    fs::write(&good, SAMPLE_DXF).unwrap();
    let good_s = good.to_string_lossy().into_owned();
    let nodir_out = dir.join("no_such_dir").join("out.json");
    let nodir_s = nodir_out.to_string_lossy().into_owned();
    let o = run(&["dxf", &good_s, &nodir_s]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    let err = stderr(&o);
    assert!(err.starts_with(&format!("scarpa-sense for {nodir_s}: io: ")), "{err}");
    assert!(!nodir_out.exists());
    assert_eq!(dir_names(&dir), vec!["bad.dxf", "good.dxf", "out.json"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn synthetic_cli_writes_png_and_truth() {
    let dir = temp_dir("synth");
    let png = dir.join("sheet.png");
    let truth = dir.join("sheet.truth.json");
    let png_s = png.to_string_lossy().into_owned();
    let truth_s = truth.to_string_lossy().into_owned();

    let o = run(&["synthetic", &png_s, &truth_s, "--skew", "-5", "--noise", "60", "--paper", "297x210"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(stdout(&o).is_empty() && stderr(&o).is_empty());
    let png_bytes = fs::read(&png).unwrap();
    assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");
    let truth_bytes = fs::read(&truth).unwrap();
    let v: Value = serde_json::from_slice(&truth_bytes).unwrap();
    assert_eq!(v["schema"], "scarpa.sensed/1");
    assert_eq!(v["source"]["kind"], "synthetic");
    assert_eq!(v["source"]["name"], "sheet.png");
    assert_eq!(v["source"]["sha256"], scarpa_sense::sha256_hex(&png_bytes));
    assert_eq!(v["paper"]["width_um"], 297_000);
    assert_eq!(v["paper"]["height_um"], 210_000);
    assert_eq!(v["paper"]["calibration"], "known");
    assert_eq!(v["entities"].as_array().unwrap().len(), 9);
    for e in v["entities"].as_array().unwrap() {
        assert_eq!(e["residual_um"], 0.0);
        assert_eq!(e["confidence"], 1.0);
    }
    assert_eq!(dir_names(&dir), vec!["sheet.png", "sheet.truth.json"]);

    // Determinism through the CLI: the same command produces byte-identical files.
    let png2 = dir.join("again.png");
    let truth2 = dir.join("again.truth.json");
    let png2_s = png2.to_string_lossy().into_owned();
    let truth2_s = truth2.to_string_lossy().into_owned();
    // Second run uses the named `--out-png/--out-truth` form: same bytes for the PNG.
    let o = run(&[
        "synthetic", "--out-png", &png2_s, "--out-truth", &truth2_s, "--skew", "-5", "--noise", "60",
        "--paper", "297x210",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(fs::read(&png2).unwrap(), png_bytes);
    // Truth differs only in source.name; compare with name normalised.
    let v2: Value = serde_json::from_slice(&fs::read(&truth2).unwrap()).unwrap();
    assert_eq!(v2["source"]["name"], "again.png");
    let mut v_norm = v.clone();
    v_norm["source"]["name"] = Value::from("again.png");
    assert_eq!(v2, v_norm);

    // Failure: the truth path is a directory. Nothing new is left behind and a pre-existing
    // PNG target is restored from its backup; no temp or backup file survives.
    let blocked_png = dir.join("blocked.png");
    let truth_dir = dir.join("truth_is_dir");
    fs::create_dir_all(&truth_dir).unwrap();
    let blocked_png_s = blocked_png.to_string_lossy().into_owned();
    let truth_dir_s = truth_dir.to_string_lossy().into_owned();
    let o = run(&["synthetic", &blocked_png_s, &truth_dir_s]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    let err = stderr(&o);
    assert!(err.starts_with(&format!("scarpa-sense for {truth_dir_s}: io: ")), "{err}");
    assert!(stdout(&o).is_empty());
    assert!(!blocked_png.exists(), "new PNG must be rolled back");
    assert!(truth_dir.is_dir());
    assert_eq!(dir_names(&truth_dir), Vec::<String>::new());
    assert_eq!(
        dir_names(&dir),
        vec!["again.png", "again.truth.json", "sheet.png", "sheet.truth.json", "truth_is_dir"]
    );

    // Same failure with an existing PNG target: its old bytes are restored.
    fs::write(&blocked_png, b"OLD_PNG").unwrap();
    let o = run(&["synthetic", &blocked_png_s, &truth_dir_s]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    assert_eq!(fs::read(&blocked_png).unwrap(), b"OLD_PNG");
    assert!(truth_dir.is_dir());
    assert_eq!(dir_names(&truth_dir), Vec::<String>::new());
    assert_eq!(
        dir_names(&dir),
        vec![
            "again.png",
            "again.truth.json",
            "blocked.png",
            "sheet.png",
            "sheet.truth.json",
            "truth_is_dir"
        ]
    );
    fs::remove_file(&blocked_png).unwrap();
    fs::remove_dir_all(&truth_dir).unwrap();

    // Failure: output directory missing, nothing written, no temp files anywhere.
    let bad_png = dir.join("nope").join("x.png");
    let bad_truth = dir.join("nope").join("x.json");
    let bad_png_s = bad_png.to_string_lossy().into_owned();
    let bad_truth_s = bad_truth.to_string_lossy().into_owned();
    let o = run(&["synthetic", &bad_png_s, &bad_truth_s]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    let err = stderr(&o);
    assert!(err.starts_with(&format!("scarpa-sense for {bad_png_s}: io: ")), "{err}");
    assert!(!bad_png.exists() && !bad_truth.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dxf_cli_curves_emit_extended_schema_deterministically() {
    let dir = temp_dir("dxfcurves");
    let input = dir.join("curves.dxf");
    let output = dir.join("curves.sensed.json");
    let fixture = "\
0
SECTION
2
ENTITIES
0
LWPOLYLINE
8
CURVES
90
2
70
0
10
0
20
0
42
1
10
10
20
0
0
ELLIPSE
8
CURVES
10
50
20
50
11
30
21
40
40
0.5
0
SPLINE
8
CURVES
70
0
71
3
72
8
73
4
40
0
40
0
40
0
40
0
40
1
40
1
40
1
40
1
10
0
20
0
10
10
20
10
10
20
20
0
10
30
20
10
0
ENDSEC
0
EOF
";
    fs::write(&input, fixture).unwrap();
    let in_s = input.to_string_lossy().into_owned();
    let out_s = output.to_string_lossy().into_owned();

    let o = run(&["dxf", &in_s, &out_s]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(stdout(&o).is_empty());
    assert!(stderr(&o).is_empty(), "supported curves must be silent: {}", stderr(&o));
    let bytes = fs::read(&output).unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    let ents = v["entities"].as_array().unwrap();
    assert_eq!(ents.len(), 3);
    assert_eq!(ents[0]["kind"], "polyline");
    assert_eq!(ents[0]["points_um"], serde_json::json!([[0, 0], [10_000, 0]]));
    assert_eq!(ents[0]["bulges_mdeg"], serde_json::json!([180_000, 0]));
    assert_eq!(ents[1]["kind"], "ellipse");
    assert_eq!(ents[1]["major_radius_um"], 50_000);
    assert_eq!(ents[1]["minor_radius_um"], 25_000);
    assert_eq!(ents[1]["rotation_mdeg"], 53_130);
    assert_eq!(ents[1]["start_mdeg"], 0);
    assert_eq!(ents[1]["sweep_mdeg"], 360_000);
    assert_eq!(ents[2]["kind"], "spline");
    assert_eq!(ents[2]["degree"], 3);
    assert_eq!(ents[2]["closed"], false);
    assert_eq!(
        ents[2]["control_points_um"],
        serde_json::json!([[0, 0], [10_000, 10_000], [20_000, 0], [30_000, 10_000]])
    );

    // Determinism through the CLI: byte-identical JSON and warning silence on re-run.
    let o2 = run(&["dxf", &in_s, &out_s]);
    assert_eq!(o2.status.code(), Some(0), "{}", stderr(&o2));
    assert!(stderr(&o2).is_empty());
    assert_eq!(fs::read(&output).unwrap(), bytes);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dxf_cli_warns_on_approximated_and_skipped_splines() {
    let dir = temp_dir("dxfsplinewarn");
    let input = dir.join("splines.dxf");
    let output = dir.join("splines.sensed.json");
    let fixture = "\
0
SECTION
2
ENTITIES
0
POINT
10
1
20
1
0
SPLINE
8
CURVES
70
0
71
3
72
0
73
0
74
1
11
0
21
0
0
SPLINE
8
CURVES
70
0
71
3
72
9
73
5
40
0
40
0
40
0
40
0
40
0.3
40
1
40
1
40
1
40
1
10
0
20
0
10
10
20
10
10
20
20
0
10
30
20
10
10
40
20
0
0
ENDSEC
0
EOF
";
    fs::write(&input, fixture).unwrap();
    let in_s = input.to_string_lossy().into_owned();
    let out_s = output.to_string_lossy().into_owned();
    let o = run(&["dxf", &in_s, &out_s]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(stdout(&o).is_empty());
    assert_eq!(
        stderr(&o),
        concat!(
            "scarpa-sense: skipped 1 unsupported entities (POINT=1)\n",
            "scarpa-sense: skipped SPLINE (no control points)\n",
            "scarpa-sense: approximated SPLINE (non-uniform knots) as polyline\n"
        )
    );
    let bytes = fs::read(&output).unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    let ents = v["entities"].as_array().unwrap();
    assert_eq!(ents.len(), 1);
    assert_eq!(ents[0]["kind"], "polyline");
    assert_eq!(ents[0]["residual_um"], 0.0);
    assert_eq!(ents[0]["confidence"], 1.0);
    assert!(ents[0].get("bulges_mdeg").is_none());

    // Same input and command: warning and JSON bytes are identical.
    let o2 = run(&["dxf", &in_s, &out_s]);
    assert_eq!(o2.status.code(), Some(0));
    assert_eq!(stderr(&o2), stderr(&o));
    assert_eq!(fs::read(&output).unwrap(), bytes);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dxf_cli_keeps_closed_clamped_spline_open_with_warning() {
    let dir = temp_dir("dxfclosedspline");
    let input = dir.join("closed.dxf");
    let output = dir.join("closed.sensed.json");
    let fixture = "\
0
SECTION
2
ENTITIES
0
SPLINE
8
CURVES
70
1
71
3
72
8
73
4
40
0
40
0
40
0
40
0
40
1
40
1
40
1
40
1
10
0
20
0
10
10
20
0
10
10
20
10
10
0
20
10
0
ENDSEC
0
EOF
";
    fs::write(&input, fixture).unwrap();
    let in_s = input.to_string_lossy().into_owned();
    let out_s = output.to_string_lossy().into_owned();
    let o = run(&["dxf", &in_s, &out_s]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(stdout(&o).is_empty());
    assert_eq!(
        stderr(&o),
        "scarpa-sense: imported SPLINE (closed clamped spline kept open)\n"
    );
    let bytes = fs::read(&output).unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    let ents = v["entities"].as_array().unwrap();
    assert_eq!(ents.len(), 1);
    assert_eq!(ents[0]["kind"], "spline");
    assert_eq!(ents[0]["closed"], false);
    assert_eq!(ents[0]["degree"], 3);
    assert_eq!(
        ents[0]["control_points_um"],
        serde_json::json!([[0, 0], [10_000, 0], [10_000, 10_000], [0, 10_000]])
    );

    // Same input and command: byte-identical JSON and warning.
    let o2 = run(&["dxf", &in_s, &out_s]);
    assert_eq!(o2.status.code(), Some(0));
    assert_eq!(stderr(&o2), stderr(&o));
    assert_eq!(fs::read(&output).unwrap(), bytes);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn image_cli_end_to_end() {
    let dir = temp_dir("image");
    let png = dir.join("sheet.png");
    let truth = dir.join("sheet.truth.json");
    let png_s = png.to_string_lossy().into_owned();
    let truth_s = truth.to_string_lossy().into_owned();
    let o = run(&["synthetic", &png_s, &truth_s]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));

    // Declared paper → calibration known.
    let out = dir.join("sheet.sensed.json");
    let out_s = out.to_string_lossy().into_owned();
    let o = run(&["image", &png_s, "--paper", "297x210", "--out", &out_s]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let bytes = fs::read(&out).unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["schema"], "scarpa.sensed/1");
    assert_eq!(v["source"]["kind"], "image");
    assert_eq!(v["source"]["name"], "sheet.png");
    assert_eq!(v["source"]["sha256"], scarpa_sense::sha256_hex(&fs::read(&png).unwrap()));
    assert_eq!(v["paper"]["width_um"], 297_000);
    assert_eq!(v["paper"]["height_um"], 210_000);
    assert_eq!(v["paper"]["calibration"], "known");
    let ents = v["entities"].as_array().unwrap();
    assert_eq!(ents.len(), 9);
    let lines = ents.iter().filter(|e| e["kind"] == "line").count();
    assert_eq!(lines, 6);
    for e in ents {
        assert!(e["residual_um"].as_f64().unwrap() > 0.0);
        let c = e["confidence"].as_f64().unwrap();
        assert!(c > 0.0 && c <= 1.0);
        assert_eq!(e["layer"], "0");
    }

    // A separate run to a different output path produces byte-identical JSON.
    let out_other = dir.join("sheet.other.json");
    let out_other_s = out_other.to_string_lossy().into_owned();
    let o = run(&["image", &png_s, "--paper", "297x210", "--out", &out_other_s]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(fs::read(&out_other).unwrap(), bytes);

    // Re-run over the existing output is byte-identical too.
    let o = run(&["image", &png_s, "--paper", "297x210", "--out", &out_s]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(fs::read(&out).unwrap(), bytes);

    // No declared paper → calibration unclaimed, with the basis in the note.
    let out2 = dir.join("unclaimed.json");
    let out2_s = out2.to_string_lossy().into_owned();
    let o = run(&["image", &png_s, "--out", &out2_s]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let v2: Value = serde_json::from_slice(&fs::read(&out2).unwrap()).unwrap();
    assert_eq!(v2["paper"]["calibration"], "unclaimed");
    assert!(v2["paper"]["note"].as_str().unwrap().contains("no paper size declared"));
    assert!(!v2["entities"].as_array().unwrap().is_empty());

    // Malformed PNG: exit 1, typed error naming the input, existing output preserved.
    let bad = dir.join("bad.png");
    fs::write(&bad, b"not a png").unwrap();
    let bad_s = bad.to_string_lossy().into_owned();
    let keep = dir.join("keep.json");
    let keep_s = keep.to_string_lossy().into_owned();
    fs::write(&keep, b"KEEP").unwrap();
    let o = run(&["image", &bad_s, "--paper", "297x210", "--out", &keep_s]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    let err = stderr(&o);
    assert!(err.starts_with(&format!("scarpa-sense for {bad_s}: png: ")), "{err}");
    assert_eq!(fs::read(&keep).unwrap(), b"KEEP");
    let _ = fs::remove_dir_all(&dir);
}
