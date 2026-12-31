//! Seeded property tests for `scarpa-trace` (`proptest`) through the real `scarpa-trace`
//! CLI binary:
//!
//! * random line / circle / full ellipse / cubic Bezier truths are rasterised with an
//!   independent 3 px anti-aliased stroke rasteriser into a PNG with a known pixel
//!   calibration; `fit` from a nearby seed must return `ok: true`, `within_tolerance: true`
//!   and command args within the contract tolerances of the truth;
//! * `overlay.png` exists, is non-empty and decodes; `result.json` and `overlay.png` are
//!   byte-identical across two runs;
//! * `check` passes for the true entity (exit 0) and fails for a badly perturbed entity
//!   (exit 1, `result.json` exists with `ok: true`, `within_tolerance: false`);
//! * a spec without calibration is refused (exit 1, typed stderr, no command / no outputs).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use proptest::prelude::*;
use serde_json::{json, Value};

/// Image frame: 460x400 px, 4 px/mm, paper origin (0, 0) at pixel (230, 200).
const W: usize = 460;
const H: usize = 400;
const PPM: f64 = 4.0;
const OX: f64 = 230.0;
const OY: f64 = 200.0;
const ROI: [i64; 4] = [0, 0, W as i64, H as i64];
const UM_PER_PX: f64 = 1000.0 / PPM; // 250 um per pixel

fn cfg(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x7ACE_9001),
        ..ProptestConfig::default()
    }
}

static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Unique per-case temp directory under the system temp dir, removed on drop.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        let n = DIR_COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "scarpa-trace-prop-{}-{}-{}",
            std::process::id(),
            prefix,
            n
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create test temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

// ---------------------------------------------------------------------------------------
// Independent rasteriser (png crate) + calibration
// ---------------------------------------------------------------------------------------

fn px_from_um(p: [f64; 2]) -> (f64, f64) {
    (
        OX + (p[0] / 1000.0) * PPM,
        OY - (p[1] / 1000.0) * PPM,
    )
}

fn seg_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let vx = b.0 - a.0;
    let vy = b.1 - a.1;
    let len2 = vx * vx + vy * vy;
    if len2 <= 1e-18 {
        return (p.0 - a.0).hypot(p.1 - a.1);
    }
    let t = (((p.0 - a.0) * vx + (p.1 - a.1) * vy) / len2).clamp(0.0, 1.0);
    let qx = a.0 + t * vx;
    let qy = a.1 + t * vy;
    (p.0 - qx).hypot(p.1 - qy)
}

fn encode_gray_png(luma: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width as u32, height as u32);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        writer.write_image_data(luma).expect("png data");
    }
    out
}

/// Anti-aliased 3 px polyline stroke on a light background; independent of the product's
/// synthetic rasteriser so the fitter is tested against a separately drawn image.
fn stroke_polyline_px(
    luma: &mut [u8],
    pts_px: &[(f64, f64)],
    closed: bool,
    width_px: f64,
    ink: u8,
) {
    assert!(pts_px.len() >= 2, "stroke needs at least two points");
    let half = width_px * 0.5;
    let mut cov = vec![0.0f32; W * H];
    let n = pts_px.len();
    let segments = if closed { n } else { n - 1 };
    for i in 0..segments {
        let a = pts_px[i];
        let b = pts_px[(i + 1) % n];
        let pad = half + 1.0;
        let x0 = ((a.0.min(b.0) - pad).floor() as i64).clamp(0, W as i64 - 1) as usize;
        let y0 = ((a.1.min(b.1) - pad).floor() as i64).clamp(0, H as i64 - 1) as usize;
        let x1 = ((a.0.max(b.0) + pad).ceil() as i64).clamp(0, W as i64 - 1) as usize;
        let y1 = ((a.1.max(b.1) + pad).ceil() as i64).clamp(0, H as i64 - 1) as usize;
        for row in y0..=y1 {
            for col in x0..=x1 {
                let p = (col as f64 + 0.5, row as f64 + 0.5);
                let d = seg_distance(p, a, b);
                let c = (half + 0.5 - d).clamp(0.0, 1.0) as f32;
                let idx = row * W + col;
                if c > cov[idx] {
                    cov[idx] = c;
                }
            }
        }
    }
    for (i, &c) in cov.iter().enumerate() {
        if c > 0.0 {
            let v = luma[i] as f64 * (1.0 - c as f64) + ink as f64 * c as f64;
            luma[i] = v.round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn render_png(dir: &Path, samples_um: &[[f64; 2]], closed: bool) {
    let mut luma = vec![245u8; W * H];
    let pts_px: Vec<(f64, f64)> = samples_um.iter().map(|p| px_from_um(*p)).collect();
    stroke_polyline_px(&mut luma, &pts_px, closed, 3.0, 25);
    fs::write(dir.join("crop.png"), encode_gray_png(&luma, W, H)).expect("write fixture png");
}

// ---------------------------------------------------------------------------------------
// CLI helpers
// ---------------------------------------------------------------------------------------

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-trace")
}

fn run_trace(args: &[&str]) -> Output {
    Command::new(bin())
        .args(args)
        .output()
        .expect("spawn scarpa-trace")
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn write_json(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_string_pretty(value).unwrap()).expect("write spec json");
}

fn read_result(dir: &Path) -> Value {
    let text = fs::read_to_string(dir.join("result.json")).unwrap_or_else(|e| {
        panic!(
            "result.json missing in {}: {e} (dir entries: {:?})",
            dir.display(),
            fs::read_dir(dir)
                .map(|it| it.filter_map(|e| e.ok().map(|e| e.file_name())).collect::<Vec<_>>())
                .unwrap_or_default()
        )
    });
    serde_json::from_str(&text).expect("result.json is valid JSON")
}

fn assert_overlay_valid(out_dir: &Path, desc: &str) {
    let path = out_dir.join("overlay.png");
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("{desc}: overlay.png missing: {e}"));
    assert!(!bytes.is_empty(), "{desc}: overlay.png is empty");
    assert!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "{desc}: overlay.png lacks the PNG signature"
    );
    let img = image::load_from_memory(&bytes).expect("overlay.png decodes");
    assert!(
        img.width() > 0 && img.height() > 0,
        "{desc}: overlay.png has zero dimensions"
    );
}

fn dist2(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn arg_point(args: &Value, key: &str) -> (f64, f64) {
    let a = args[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key} is not an array in {args}"));
    assert_eq!(a.len(), 2, "{key} must have two coordinates in {args}");
    (
        a[0].as_f64().unwrap_or_else(|| panic!("{key}[0] not a number")),
        a[1].as_f64().unwrap_or_else(|| panic!("{key}[1] not a number")),
    )
}

fn arg_i64(args: &Value, key: &str) -> i64 {
    args[key]
        .as_i64()
        .unwrap_or_else(|| panic!("{key} is not an integer in {args}"))
}

fn angle_diff_mdeg(a: f64, b: f64, period: f64) -> f64 {
    let d = (a - b).rem_euclid(period);
    d.min(period - d)
}

fn pixel_spec(image: &str, op: &str) -> Value {
    json!({
        "schema": "scarpa.trace/1",
        "op": op,
        "image": {"path": image, "roi_px": ROI},
        "calibration": {"kind": "pixel", "px_per_mm": PPM, "origin_px": [OX, OY]},
    })
}

/// Core fit -> check -> perturbed-check -> determinism exercise for one generated case.
fn exercise_fit_and_check(
    prefix: &str,
    samples_um: &[[f64; 2]],
    closed: bool,
    model: &str,
    seed: Value,
    truth_args: Value,
    command_name: &str,
    fit_model: &str,
    check_model: &str,
    perturbed_args: Value,
    desc: &str,
    verify_fitted_args: &dyn Fn(&Value),
) {
    let dir = TempDir::new(prefix);
    render_png(dir.path(), samples_um, closed);

    // ---- fit -> ok true, within tolerance, command args verified, overlay valid ----
    let mut fit_spec = pixel_spec("crop.png", "fit");
    fit_spec["model"] = json!(model);
    fit_spec["seed"] = seed;
    let fit_spec_file = dir.join("fit.spec.json");
    write_json(&fit_spec_file, &fit_spec);

    let out1 = dir.join("out1");
    let o1 = run_trace(&[
        "fit",
        "--spec",
        &path_str(&fit_spec_file),
        "--out",
        &path_str(&out1),
    ]);
    assert_eq!(
        o1.status.code(),
        Some(0),
        "{desc}: fit exit code (stderr: {})",
        String::from_utf8_lossy(&o1.stderr)
    );
    assert!(
        o1.stdout.is_empty(),
        "{desc}: fit must be silent on stdout, got {:?}",
        String::from_utf8_lossy(&o1.stdout)
    );
    assert!(
        o1.stderr.is_empty(),
        "{desc}: fit within tolerance must be silent on stderr, got {:?}",
        String::from_utf8_lossy(&o1.stderr)
    );
    let r1 = read_result(&out1);
    assert_eq!(r1["schema"], "scarpa.trace.result/1", "{desc}");
    assert_eq!(r1["op"], "fit", "{desc}");
    assert_eq!(r1["model"], fit_model, "{desc}: fit model");
    assert_eq!(
        r1["ok"], true,
        "{desc}: fit should succeed: {r1}"
    );
    assert!(r1.get("reason").is_none(), "{desc}: no reason on ok fit");
    assert_eq!(
        r1["command"]["name"], command_name,
        "{desc}: command name: {r1}"
    );
    assert_eq!(r1["command"]["version"], 1, "{desc}");
    let fitted_args = r1["command"]["args"].clone();
    assert_eq!(fitted_args["layer"], "0", "{desc}: default layer");
    assert_eq!(
        r1["statistics"]["within_tolerance"], true,
        "{desc}: fit should be within tolerance, stats: {}, command: {}, notes: {}",
        r1["statistics"],
        r1["command"],
        r1["notes"]
    );
    let ink_points = r1["statistics"]["ink_points"].as_u64().unwrap();
    let support_points = r1["statistics"]["support_points"].as_u64().unwrap();
    let coverage = r1["statistics"]["coverage"].as_f64().unwrap();
    assert!(ink_points > 100, "{desc}: too little ink ({ink_points})");
    assert!(
        support_points >= 40,
        "{desc}: support {support_points} below default min_support_px"
    );
    assert!(coverage >= 0.8, "{desc}: coverage {coverage} below default 0.8");
    assert_overlay_valid(&out1, desc);
    verify_fitted_args(&fitted_args);

    // ---- check with the true entity -> exit 0, ok true, within tolerance true ----
    let mut check_true = pixel_spec("crop.png", "check");
    check_true["entity"] = json!({
        "name": command_name,
        "version": 1,
        "args": truth_args,
    });
    let check_true_file = dir.join("check_true.spec.json");
    write_json(&check_true_file, &check_true);
    let out_true = dir.join("out-check-true");
    let o_true = run_trace(&[
        "check",
        "--spec",
        &path_str(&check_true_file),
        "--out",
        &path_str(&out_true),
    ]);
    assert_eq!(
        o_true.status.code(),
        Some(0),
        "{desc}: check true exit code (stderr: {})",
        String::from_utf8_lossy(&o_true.stderr)
    );
    let r_true = read_result(&out_true);
    assert_eq!(r_true["op"], "check", "{desc}");
    assert_eq!(r_true["model"], check_model, "{desc}: check model");
    assert_eq!(r_true["ok"], true, "{desc}: check true result: {r_true}");
    assert!(r_true.get("reason").is_none(), "{desc}: check true has no reason");
    assert!(
        r_true.get("command").is_none(),
        "{desc}: check must not emit a command"
    );
    assert_eq!(
        r_true["statistics"]["within_tolerance"], true,
        "{desc}: true entity rejected: {}",
        r_true["statistics"]
    );
    assert_overlay_valid(&out_true, &format!("{desc} (check true)"));

    // ---- check with a badly perturbed entity -> exit 1, result.json exists ok true ----
    let mut check_bad = pixel_spec("crop.png", "check");
    check_bad["entity"] = json!({
        "name": command_name,
        "version": 1,
        "args": perturbed_args,
    });
    let check_bad_file = dir.join("check_bad.spec.json");
    write_json(&check_bad_file, &check_bad);
    let out_bad = dir.join("out-check-bad");
    let o_bad = run_trace(&[
        "check",
        "--spec",
        &path_str(&check_bad_file),
        "--out",
        &path_str(&out_bad),
    ]);
    assert_eq!(
        o_bad.status.code(),
        Some(1),
        "{desc}: perturbed check should exit 1 (stderr: {})",
        String::from_utf8_lossy(&o_bad.stderr)
    );
    let r_bad = read_result(&out_bad);
    assert_eq!(r_bad["op"], "check", "{desc}");
    assert_eq!(
        r_bad["ok"], true,
        "{desc}: perturbed check still ran ok: true: {r_bad}"
    );
    assert!(r_bad.get("reason").is_none(), "{desc}: check ok has no reason");
    assert!(
        r_bad.get("command").is_none(),
        "{desc}: check must not emit a command"
    );
    assert_eq!(
        r_bad["statistics"]["within_tolerance"], false,
        "{desc}: badly perturbed entity should be out of tolerance: {}",
        r_bad["statistics"]
    );
    assert_overlay_valid(&out_bad, &format!("{desc} (check bad)"));

    // ---- determinism: second fit -> byte-identical result.json and overlay.png ----
    let out2 = dir.join("out2");
    let o2 = run_trace(&[
        "fit",
        "--spec",
        &path_str(&fit_spec_file),
        "--out",
        &path_str(&out2),
    ]);
    assert_eq!(
        o2.status.code(),
        Some(0),
        "{desc}: second fit exit code (stderr: {})",
        String::from_utf8_lossy(&o2.stderr)
    );
    let result1 = fs::read(out1.join("result.json")).unwrap();
    let result2 = fs::read(out2.join("result.json")).unwrap();
    assert_eq!(
        result1, result2,
        "{desc}: result.json is not deterministic across two runs"
    );
    let overlay1 = fs::read(out1.join("overlay.png")).unwrap();
    let overlay2 = fs::read(out2.join("overlay.png")).unwrap();
    assert_eq!(
        overlay1, overlay2,
        "{desc}: overlay.png is not deterministic across two runs"
    );
}

// ---------------------------------------------------------------------------------------
// Random case strategies and truth builders
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct LineCase {
    a: [f64; 2],
    b: [f64; 2],
    seed_a: [i64; 2],
    seed_b: [i64; 2],
}

fn line_case() -> impl Strategy<Value = LineCase> {
    (
        (-40_000i64..=-15_000i64, -25_000i64..=25_000i64),
        (15_000i64..=40_000i64, -25_000i64..=25_000i64),
        (-300i64..=300i64, -300i64..=300i64),
        (-300i64..=300i64, -300i64..=300i64),
    )
        .prop_map(|(a, b, ja, jb)| LineCase {
            a: [a.0 as f64, a.1 as f64],
            b: [b.0 as f64, b.1 as f64],
            seed_a: [a.0 + ja.0, a.1 + ja.1],
            seed_b: [b.0 + jb.0, b.1 + jb.1],
        })
}

fn line_samples(c: &LineCase) -> Vec<[f64; 2]> {
    vec![c.a, c.b]
}

fn line_truth_args(c: &LineCase) -> Value {
    json!({
        "layer": "0",
        "a_um": [c.a[0] as i64, c.a[1] as i64],
        "b_um": [c.b[0] as i64, c.b[1] as i64],
    })
}

#[derive(Clone, Debug)]
struct CircleCase {
    center: [f64; 2],
    radius: f64,
    seed_center: [i64; 2],
    seed_radius: i64,
}

fn circle_case() -> impl Strategy<Value = CircleCase> {
    (
        (-8_000i64..=8_000i64, -8_000i64..=8_000i64),
        12_000i64..=33_000i64,
        (-200i64..=200i64, -200i64..=200i64),
        -200i64..=200i64,
    )
        .prop_map(|(center, radius, jitter_center, jitter_radius)| CircleCase {
            center: [center.0 as f64, center.1 as f64],
            radius: radius as f64,
            seed_center: [center.0 + jitter_center.0, center.1 + jitter_center.1],
            seed_radius: radius + jitter_radius,
        })
}

fn circle_samples(c: &CircleCase) -> Vec<[f64; 2]> {
    (0..256)
        .map(|i| {
            let t = i as f64 / 256.0 * std::f64::consts::TAU;
            [
                c.center[0] + c.radius * t.cos(),
                c.center[1] + c.radius * t.sin(),
            ]
        })
        .collect()
}

fn circle_truth_args(c: &CircleCase) -> Value {
    json!({
        "layer": "0",
        "center_um": [c.center[0] as i64, c.center[1] as i64],
        "radius_um": c.radius as i64,
    })
}

#[derive(Clone, Debug)]
struct EllipseCase {
    center: [f64; 2],
    major: i64,
    minor: i64,
    rotation_mdeg: i64,
    seed_center: [i64; 2],
    seed_major: i64,
    seed_minor: i64,
    seed_rotation_mdeg: i64,
}

fn ellipse_case() -> impl Strategy<Value = EllipseCase> {
    (
        (-4_000i64..=4_000i64, -4_000i64..=4_000i64),
        20_000i64..=33_000i64,
        400i64..=750i64, // minor/major ratio in 0.4..=0.75
        0i64..180_000i64,
        (-150i64..=150i64, -150i64..=150i64),
        -150i64..=150i64,
        -150i64..=150i64,
        -300i64..=300i64,
    )
        .prop_map(|(center, major, ratio_permille, rotation_mdeg, jc, ja, jb, jr)| {
            let minor = major * ratio_permille / 1000;
            EllipseCase {
                center: [center.0 as f64, center.1 as f64],
                major,
                minor,
                rotation_mdeg,
                seed_center: [center.0 + jc.0, center.1 + jc.1],
                seed_major: major + ja,
                seed_minor: minor + jb,
                seed_rotation_mdeg: (rotation_mdeg + jr).rem_euclid(180_000),
            }
        })
}

fn ellipse_samples(c: &EllipseCase) -> Vec<[f64; 2]> {
    let rot = (c.rotation_mdeg as f64).to_radians() / 1000.0;
    let (sr, cr) = (rot.sin(), rot.cos());
    (0..360)
        .map(|i| {
            let t = i as f64 / 360.0 * std::f64::consts::TAU;
            let x = c.major as f64 * t.cos();
            let y = c.minor as f64 * t.sin();
            [
                c.center[0] + x * cr - y * sr,
                c.center[1] + x * sr + y * cr,
            ]
        })
        .collect()
}

fn ellipse_truth_args(c: &EllipseCase) -> Value {
    json!({
        "layer": "0",
        "center_um": [c.center[0] as i64, c.center[1] as i64],
        "major_radius_um": c.major,
        "minor_radius_um": c.minor,
        "rotation_mdeg": c.rotation_mdeg,
        "start_mdeg": 0,
        "sweep_mdeg": 360_000,
    })
}

#[derive(Clone, Debug)]
struct BezierCase {
    ctrl: [[f64; 2]; 4],
    seed_ctrl: [[i64; 2]; 4],
}

/// Moderate cubic Bézier controls: x monotonic with generous spacing, interior controls
/// near a raised mid height (arch / gentle S shapes, control turns bounded, no loops).
fn bezier_case() -> impl Strategy<Value = BezierCase> {
    (
        -40_000i64..=-32_000i64,
        15_000i64..=22_000i64,
        15_000i64..=22_000i64,
        15_000i64..=22_000i64,
        -18_000i64..=8_000i64,
        -18_000i64..=8_000i64,
        4_000i64..=16_000i64,
        -4_000i64..=4_000i64,
        -4_000i64..=4_000i64,
        prop::collection::vec((-150i64..=150i64, -150i64..=150i64), 4..=4),
    )
        .prop_map(
            |(x0, g1, g2, g3, y0, y3, y_mid, d1, d2, jitter)| {
                let xs = [x0, x0 + g1, x0 + g1 + g2, x0 + g1 + g2 + g3];
                let ys = [y0, y_mid + d1, y_mid + d2, y3];
                let ctrl = std::array::from_fn(|i| [xs[i] as f64, ys[i] as f64]);
                let seed_ctrl = std::array::from_fn(|i| {
                    [xs[i] + jitter[i].0, ys[i] + jitter[i].1]
                });
                BezierCase { ctrl, seed_ctrl }
            },
        )
}

fn bezier_samples(c: &BezierCase) -> Vec<[f64; 2]> {
    (0..=320)
        .map(|i| {
            let t = i as f64 / 320.0;
            let mt = 1.0 - t;
            let w = [
                mt * mt * mt,
                3.0 * mt * mt * t,
                3.0 * mt * t * t,
                t * t * t,
            ];
            let mut p = [0.0f64, 0.0f64];
            for k in 0..4 {
                p[0] += w[k] * c.ctrl[k][0];
                p[1] += w[k] * c.ctrl[k][1];
            }
            p
        })
        .collect()
}

fn bezier_truth_args(c: &BezierCase) -> Value {
    let pts: Vec<[i64; 2]> = c
        .ctrl
        .iter()
        .map(|p| [p[0] as i64, p[1] as i64])
        .collect();
    json!({
        "layer": "0",
        "control_points_um": pts,
        "degree": 3,
        "closed": false,
    })
}

fn bezier_point(ctrl: &[(f64, f64); 4], t: f64) -> (f64, f64) {
    let mt = 1.0 - t;
    let w = [
        mt * mt * mt,
        3.0 * mt * mt * t,
        3.0 * mt * t * t,
        t * t * t,
    ];
    let mut p = (0.0f64, 0.0f64);
    for k in 0..4 {
        p.0 += w[k] * ctrl[k].0;
        p.1 += w[k] * ctrl[k].1;
    }
    p
}

/// Unsigned geometric deviation from samples `a` to the polyline `b` (um).
fn max_distance_to_polyline(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    let mut worst = 0.0f64;
    for p in a {
        let mut best = f64::INFINITY;
        for w in b.windows(2) {
            let d = seg_distance(*p, w[0], w[1]);
            if d < best {
                best = d;
            }
        }
        if best > worst {
            worst = best;
        }
    }
    worst
}

// ---------------------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------------------

proptest! {
    #![proptest_config(cfg(8))]

    #[test]
    fn line_fit_check_roundtrip(c in line_case()) {
        let desc = format!("line case {c:?}");
        let seed = json!({"a_um": c.seed_a, "b_um": c.seed_b});
        let truth = line_truth_args(&c);
        let perturbed = {
            let mut args = truth.clone();
            args["a_um"][1] = json!(c.a[1] as i64 + 2500);
            args["b_um"][1] = json!(c.b[1] as i64 + 2500);
            args
        };
        let verify = |args: &Value| {
            let a = arg_point(args, "a_um");
            let b = arg_point(args, "b_um");
            let tol_um = 3.0 * UM_PER_PX; // 3 px
            let da = dist2(a, (c.a[0], c.a[1]));
            let db = dist2(b, (c.b[0], c.b[1]));
            assert!(da <= tol_um, "{desc}: fitted a {a:?} is {da} um from truth (tol {tol_um})");
            assert!(db <= tol_um, "{desc}: fitted b {b:?} is {db} um from truth (tol {tol_um})");
        };
        exercise_fit_and_check(
            "line",
            &line_samples(&c),
            false,
            "line",
            seed,
            truth,
            "drawing.line.create",
            "line",
            "line",
            perturbed,
            &desc,
            &verify,
        );
    }
}

proptest! {
    #![proptest_config(cfg(6))]

    #[test]
    fn circle_fit_check_roundtrip(c in circle_case()) {
        let desc = format!("circle case {c:?}");
        let seed = json!({"center_um": c.seed_center, "radius_um": c.seed_radius});
        let truth = circle_truth_args(&c);
        let perturbed = {
            let mut args = truth.clone();
            args["radius_um"] = json!(c.radius as i64 + 2500);
            args
        };
        let verify = |args: &Value| {
            let center = arg_point(args, "center_um");
            let radius = arg_i64(args, "radius_um") as f64;
            let tol_um = 2.0 * UM_PER_PX; // 2 px
            let dc = dist2(center, (c.center[0], c.center[1]));
            let dr = (radius - c.radius).abs();
            assert!(dc <= tol_um, "{desc}: fitted center {center:?} is {dc} um from truth (tol {tol_um})");
            assert!(dr <= tol_um, "{desc}: fitted radius {radius} is {dr} um from truth (tol {tol_um})");
        };
        exercise_fit_and_check(
            "circle",
            &circle_samples(&c),
            true,
            "circle",
            seed,
            truth,
            "drawing.circle.create",
            "circle",
            "circle",
            perturbed,
            &desc,
            &verify,
        );
    }
}

proptest! {
    #![proptest_config(cfg(6))]

    #[test]
    fn ellipse_fit_check_roundtrip(c in ellipse_case()) {
        let desc = format!("ellipse case {c:?}");
        let seed = json!({
            "center_um": c.seed_center,
            "major_radius_um": c.seed_major,
            "minor_radius_um": c.seed_minor,
            "rotation_mdeg": c.seed_rotation_mdeg,
        });
        let truth = ellipse_truth_args(&c);
        let perturbed = {
            let mut args = truth.clone();
            args["major_radius_um"] = json!(c.major + 2500);
            args["minor_radius_um"] = json!(c.minor + 2500);
            args
        };
        let verify = |args: &Value| {
            let center = arg_point(args, "center_um");
            let major = arg_i64(args, "major_radius_um") as f64;
            let minor = arg_i64(args, "minor_radius_um") as f64;
            let rotation = arg_i64(args, "rotation_mdeg") as f64;
            let start = arg_i64(args, "start_mdeg");
            let sweep = arg_i64(args, "sweep_mdeg");
            let tol_um = 3.0 * UM_PER_PX; // 3 px
            let dc = dist2(center, (c.center[0], c.center[1]));
            let dmaj = (major - c.major as f64).abs();
            let dmin = (minor - c.minor as f64).abs();
            assert!(dc <= tol_um, "{desc}: fitted center {center:?} is {dc} um from truth (tol {tol_um})");
            assert!(dmaj <= tol_um, "{desc}: fitted major {major} is {dmaj} um from truth (tol {tol_um})");
            assert!(dmin <= tol_um, "{desc}: fitted minor {minor} is {dmin} um from truth (tol {tol_um})");
            assert!(minor <= major, "{desc}: fitted minor {minor} > major {major}");
            assert!(
                angle_diff_mdeg(rotation, c.rotation_mdeg as f64, 180_000.0) <= 2_000.0,
                "{desc}: fitted rotation {rotation} mdeg vs truth {} (mod 180000)",
                c.rotation_mdeg
            );
            assert!(rotation >= 0.0 && rotation < 180_000.0, "{desc}: rotation {rotation} not canonical");
            assert_eq!(start, 0, "{desc}: full ellipse canonical start must be 0");
            assert_eq!(sweep, 360_000, "{desc}: full ellipse canonical sweep must be 360000");
        };
        exercise_fit_and_check(
            "ellipse",
            &ellipse_samples(&c),
            true,
            "ellipse",
            seed,
            truth,
            "drawing.ellipse.create",
            "ellipse",
            "ellipse",
            perturbed,
            &desc,
            &verify,
        );
    }
}

proptest! {
    #![proptest_config(cfg(5))]

    #[test]
    fn bezier_fit_check_roundtrip(c in bezier_case()) {
        let desc = format!("bezier case {c:?}");
        let seed = json!({"control_points_um": c.seed_ctrl});
        let truth = bezier_truth_args(&c);
        let truth_samples = bezier_samples(&c);
        // A badly perturbed spline: a small cubic in the blank bottom strip of the sheet
        // (all truth ink has y >= -20.4 mm; this curve lives at y <= -38 mm).
        let perturbed = json!({
            "layer": "0",
            "control_points_um": [[-20_000, -42_000], [-9_000, -38_000], [2_000, -44_500], [10_000, -40_000]],
            "degree": 3,
            "closed": false,
        });
        let verify = |args: &Value| {
            assert_eq!(args["degree"], 3, "{desc}: bezier emits degree 3");
            assert_eq!(args["closed"], false, "{desc}: bezier emits open spline");
            let pts = args["control_points_um"]
                .as_array()
                .unwrap_or_else(|| panic!("{desc}: control_points_um missing"));
            assert_eq!(pts.len(), 4, "{desc}: bezier emits 4 control points");
            let fitted: Vec<(f64, f64)> = pts
                .iter()
                .map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap()))
                .collect();
            let fctrl: [(f64, f64); 4] = [
                fitted[0], fitted[1], fitted[2], fitted[3],
            ];
            // Anchors follow the ink extent: endpoints within 3 px of the truth controls.
            let tol_end_um = 3.0 * UM_PER_PX; // 3 px
            for k in [0usize, 3] {
                let d = dist2(fitted[k], (c.ctrl[k][0], c.ctrl[k][1]));
                assert!(
                    d <= tol_end_um,
                    "{desc}: fitted endpoint P{k} {:?} is {d} um from truth (tol {tol_end_um})",
                    fitted[k]
                );
            }
            // The curve is what the command draws (README honesty note: control points of a
            // cubic are sensitive to reparameterisation even when the curve lies on the ink),
            // so require the fitted cubic curve itself to stay on the truth centerline: max
            // deviation <= 3 px (750 um) over dense samples in both directions.
            let fitted_samples: Vec<(f64, f64)> = (0..=400)
                .map(|i| bezier_point(&fctrl, i as f64 / 400.0))
                .collect();
            let truth_pts: Vec<(f64, f64)> =
                truth_samples.iter().map(|p| (p[0], p[1])).collect();
            let dev_truth_to_fit = max_distance_to_polyline(&truth_pts, &fitted_samples);
            let dev_fit_to_truth = max_distance_to_polyline(&fitted_samples, &truth_pts);
            let dev = dev_truth_to_fit.max(dev_fit_to_truth);
            assert!(
                dev <= 750.0,
                "{desc}: fitted curve deviates {dev} um ({} px) from the truth curve (tol 750 um); fitted P0..P3 {:?}",
                dev / UM_PER_PX,
                fitted
            );
        };
        exercise_fit_and_check(
            "bezier",
            &truth_samples,
            false,
            "bezier",
            seed,
            truth,
            "drawing.spline.create",
            "bezier",
            "spline",
            perturbed,
            &desc,
            &verify,
        );
    }
}

proptest! {
    #![proptest_config(cfg(3))]

    #[test]
    fn missing_calibration_is_refused_with_no_command_or_outputs(
        c in line_case(),
        variant in 0u8..=2,
    ) {
        let desc = format!("missing calibration case {c:?} variant {variant}");
        let dir = TempDir::new("nocal");
        render_png(dir.path(), &line_samples(&c), false);
        let mut spec = json!({
            "schema": "scarpa.trace/1",
            "op": "fit",
            "image": {"path": "crop.png", "roi_px": ROI},
            "model": "line",
            "seed": {"a_um": c.seed_a, "b_um": c.seed_b},
        });
        match variant {
            0 => {} // calibration key missing
            1 => spec["calibration"] = Value::Null,
            _ => spec["calibration"] = json!({"px_per_mm": PPM, "origin_px": [OX, OY]}), // kind-less
        }
        let spec_file = dir.join("spec.json");
        write_json(&spec_file, &spec);
        let out_dir = dir.join("out");
        let o = run_trace(&[
            "fit",
            "--spec",
            &path_str(&spec_file),
            "--out",
            &path_str(&out_dir),
        ]);
        prop_assert_eq!(
            o.status.code(),
            Some(1),
            "{}: exit code (stderr: {})",
            desc,
            String::from_utf8_lossy(&o.stderr)
        );
        let stderr = String::from_utf8_lossy(&o.stderr);
        prop_assert!(
            stderr.contains("calibration required"),
            "{}: stderr should carry the typed refusal, got {:?}",
            desc,
            stderr
        );
        prop_assert!(
            !out_dir.join("result.json").exists(),
            "{}: no result.json (hence no command) may be written on calibration refusal",
            desc
        );
        prop_assert!(
            !out_dir.join("overlay.png").exists(),
            "{}: no overlay.png may be written on calibration refusal",
            desc
        );
        if out_dir.exists() {
            let entries: Vec<_> = fs::read_dir(&out_dir)
                .unwrap()
                .filter_map(|e| e.ok().map(|e| e.file_name()))
                .collect();
            prop_assert!(entries.is_empty(), "{}: no outputs may be written, found {:?}", desc, entries);
        }
    }
}
