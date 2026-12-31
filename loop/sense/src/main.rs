//! `scarpa-sense` command line interface.
//!
//! Exit codes: 0 success; 1 typed failure (`scarpa-sense for <path>: <reason>` on stderr,
//! no output written); 2 usage error.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use scarpa_sense::dxf::{parse_dxf, DxfOptions, DxfUnits};
use scarpa_sense::image::{sense_png, ImageOptions, MAX_MAX_RES, MIN_MAX_RES};
use scarpa_sense::synthetic::{generate, SyntheticOptions, MAX_SKEW_DEG};
use scarpa_sense::SenseError;

const HELP: &str = "\
scarpa-sense — deterministic paper-loop sensor (scarpa.sensed/1, integer micrometre paper coordinates)

USAGE:
  scarpa-sense dxf IN.dxf OUT.json [--paper WxH_MM] [--units mm|cm|m]
  scarpa-sense synthetic OUT.png OUT.truth.json [--skew DEG] [--noise N] [--paper WxH]
  scarpa-sense synthetic --out-png OUT.png --out-truth OUT.truth.json [options]
  scarpa-sense image IN.png --out OUT.json [--paper WxH_MM] [--max-res PX]
  scarpa-sense --help

COMMANDS:
  dxf        Parse an ASCII DXF (LINE, LWPOLYLINE, ARC, CIRCLE, TEXT, MTEXT, layer code 8)
             into scarpa.sensed/1 JSON. Paper defaults to 420x297 mm (A3 landscape).
  synthetic  Render the built-in A4 landscape test sheet (297x210 mm) as a PNG and write its
             exact ground truth as scarpa.sensed/1 JSON.
  image      Sense a PNG sheet: paper corner detection -> homography -> rectified paper ->
             ink threshold -> thinning -> stroke tracing -> line/polyline fit -> residual.

OPTIONS:
  --paper WxH   Paper size in millimetres. dxf default 420x297 (assumed); synthetic default
                297x210; image: declared paper size (omitted -> calibration \"unclaimed\").
  --units U     DXF drawing units: mm (default), cm or m.
  --skew DEG    Synthetic rotation plus slight perspective, |DEG| <= 10 (default 0).
  --noise N     Synthetic deterministic speckle density 0..255 (default 0).
  --out PATH    Output path for the image subcommand (required).
  --out-png PATH / --out-truth PATH
                Alternative named outputs for the synthetic subcommand (use together).
  --max-res PX  Rectified paper width in pixels for image sensing, 200..4000 (default 1200).
  --help        Print this help.

OUTPUT:
  JSON follows scarpa.sensed/1: schema, source {kind,name,sha256}, paper {width_um,height_um,
  calibration,note}, entities [{sensed_id,kind,layer,...,residual_um,confidence}].
  Outputs are written atomically (temp file + rename) only on success. Same input -> byte-
  identical output. No clocks, randomness (except fixed-seed synthetic speckle), network or
  cloud calls.

EXIT CODES:
  0  success
  1  typed failure: stderr `scarpa-sense for <path>: <reason>`, no output file
  2  usage error:    stderr `scarpa-sense for usage: <reason>`
";

fn usage_fail(msg: &str) -> i32 {
    eprintln!("scarpa-sense for usage: {msg}");
    2
}

fn fail(path: &str, err: &SenseError) -> i32 {
    if let SenseError::Usage(msg) = err {
        return usage_fail(msg);
    }
    eprintln!("scarpa-sense for {path}: {err}");
    err.exit_code()
}

fn source_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

fn parse_paper(s: &str) -> Result<(f64, f64), String> {
    let (a, b) = s
        .split_once(['x', 'X'])
        .ok_or_else(|| format!("--paper expects WxH in millimetres, got {s:?}"))?;
    let w: f64 = a
        .trim()
        .parse()
        .map_err(|_| format!("--paper width is not a number: {a:?}"))?;
    let h: f64 = b
        .trim()
        .parse()
        .map_err(|_| format!("--paper height is not a number: {b:?}"))?;
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 || w > 100_000.0 || h > 100_000.0 {
        return Err(format!(
            "--paper must be positive millimetres (at most 100000), got {s:?}"
        ));
    }
    Ok((w, h))
}

fn paper_um(w_mm: f64, h_mm: f64) -> (i64, i64) {
    ((w_mm * 1000.0).round() as i64, (h_mm * 1000.0).round() as i64)
}

/// Write all `(path, bytes)` pairs atomically: every byte goes to a temp file next to its
/// target first; targets are replaced by rename only after all temp writes succeeded.
fn write_atomic_many(files: &[(PathBuf, Vec<u8>)]) -> Result<(), (PathBuf, SenseError)> {
    let cleanup = |tmps: &[(PathBuf, PathBuf)]| {
        for (tmp, _) in tmps {
            let _ = fs::remove_file(tmp);
        }
    };
    let mut tmps: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(files.len());
    for (path, data) in files {
        let Some(file_name) = path.file_name() else {
            cleanup(&tmps);
            return Err((
                path.clone(),
                SenseError::Io(format!("output path has no file name: {}", path.display())),
            ));
        };
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if !parent.is_dir() {
            cleanup(&tmps);
            return Err((
                path.clone(),
                SenseError::Io(format!("output directory does not exist: {}", parent.display())),
            ));
        }
        let tmp = parent.join(format!(
            ".{}.{}.tmp",
            file_name.to_string_lossy(),
            std::process::id()
        ));
        let write_res = (|| -> std::io::Result<()> {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(data)?;
            f.flush()?;
            f.sync_all()?;
            Ok(())
        })();
        if let Err(e) = write_res {
            let _ = fs::remove_file(&tmp);
            cleanup(&tmps);
            return Err((
                path.clone(),
                SenseError::Io(format!("cannot write {}: {e}", path.display())),
            ));
        }
        tmps.push((tmp, path.clone()));
    }
    for i in 0..tmps.len() {
        let (tmp, path) = &tmps[i];
        if let Err(e) = fs::rename(tmp, path) {
            let _ = fs::remove_file(tmp);
            for (rest, _) in &tmps[i + 1..] {
                let _ = fs::remove_file(rest);
            }
            return Err((
                path.clone(),
                SenseError::Io(format!("cannot replace {}: {e}", path.display())),
            ));
        }
    }
    Ok(())
}

fn write_one(path: &str, bytes: Vec<u8>) -> Result<(), (PathBuf, SenseError)> {
    write_atomic_many(&[(PathBuf::from(path), bytes)])
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run(&args);
    std::process::exit(code);
}

fn run(args: &[String]) -> i32 {
    if args.is_empty() {
        return usage_fail("missing command (expected dxf, synthetic, image or --help)");
    }
    match args[0].as_str() {
        "--help" | "-h" | "help" => {
            print!("{HELP}");
            0
        }
        "dxf" => cmd_dxf(&args[1..]),
        "synthetic" => cmd_synthetic(&args[1..]),
        "image" => cmd_image(&args[1..]),
        other => usage_fail(&format!("unknown command or option: {other} (run scarpa-sense --help)")),
    }
}

fn wants_help(args: &[String]) -> bool {
    args.iter().any(|a| a == "--help" || a == "-h")
}

fn cmd_dxf(args: &[String]) -> i32 {
    if wants_help(args) {
        print!("{HELP}");
        return 0;
    }
    let mut pos: Vec<String> = Vec::new();
    let mut paper: Option<String> = None;
    let mut units: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--paper" || a == "--units" {
            let Some(v) = args.get(i + 1) else {
                return usage_fail(&format!("option {a} requires a value"));
            };
            if v.starts_with("--") {
                return usage_fail(&format!("option {a} requires a value"));
            }
            let slot = if a == "--paper" { &mut paper } else { &mut units };
            if slot.is_some() {
                return usage_fail(&format!("duplicate option {a}"));
            }
            *slot = Some(v.clone());
            i += 2;
        } else if a.starts_with("--") {
            return usage_fail(&format!("unknown option for dxf: {a}"));
        } else {
            pos.push(a.to_string());
            i += 1;
        }
    }
    if pos.len() != 2 {
        return usage_fail("usage: scarpa-sense dxf IN.dxf OUT.json [--paper WxH_MM] [--units mm|cm|m]");
    }
    let (input, output) = (&pos[0], &pos[1]);
    let paper_um_opt = match &paper {
        Some(s) => match parse_paper(s) {
            Ok((w, h)) => Some(paper_um(w, h)),
            Err(e) => return usage_fail(&e),
        },
        None => None,
    };
    let units = match units.as_deref() {
        None => DxfUnits::Mm,
        Some(u) if u.eq_ignore_ascii_case("mm") => DxfUnits::Mm,
        Some(u) if u.eq_ignore_ascii_case("cm") => DxfUnits::Cm,
        Some(u) if u.eq_ignore_ascii_case("m") => DxfUnits::M,
        Some(u) => return usage_fail(&format!("--units must be mm, cm or m, got {u:?}")),
    };
    let bytes = match fs::read(input) {
        Ok(b) => b,
        Err(e) => return fail(input, &SenseError::Io(format!("cannot read {input}: {e}"))),
    };
    let opts = DxfOptions { units, paper_um: paper_um_opt };
    let drawing = match parse_dxf(&bytes, &source_name(input), &opts) {
        Ok(d) => d,
        Err(e) => return fail(input, &e),
    };
    let json = match drawing.to_json() {
        Ok(j) => j,
        Err(e) => return fail(output, &SenseError::Io(format!("cannot serialise JSON: {e}"))),
    };
    if let Err((path, e)) = write_one(output, json.into_bytes()) {
        return fail(&path.display().to_string(), &e);
    }
    0
}

fn cmd_synthetic(args: &[String]) -> i32 {
    if wants_help(args) {
        print!("{HELP}");
        return 0;
    }
    let mut pos: Vec<String> = Vec::new();
    let mut paper: Option<String> = None;
    let mut skew: Option<String> = None;
    let mut noise: Option<String> = None;
    let mut out_png_opt: Option<String> = None;
    let mut out_truth_opt: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if matches!(a, "--paper" | "--skew" | "--noise" | "--out-png" | "--out-truth") {
            let Some(v) = args.get(i + 1) else {
                return usage_fail(&format!("option {a} requires a value"));
            };
            if v.starts_with("--") {
                return usage_fail(&format!("option {a} requires a value"));
            }
            let slot = match a {
                "--paper" => &mut paper,
                "--skew" => &mut skew,
                "--noise" => &mut noise,
                "--out-png" => &mut out_png_opt,
                _ => &mut out_truth_opt,
            };
            if slot.is_some() {
                return usage_fail(&format!("duplicate option {a}"));
            }
            *slot = Some(v.clone());
            i += 2;
        } else if a.starts_with("--") {
            return usage_fail(&format!("unknown option for synthetic: {a}"));
        } else {
            pos.push(a.to_string());
            i += 1;
        }
    }
    let usage = "usage: scarpa-sense synthetic OUT.png OUT.truth.json [--skew DEG] [--noise N] [--paper WxH] (or --out-png PATH --out-truth PATH)";
    let via_flags = out_png_opt.is_some() || out_truth_opt.is_some();
    let (out_png, out_truth) = if via_flags {
        if !pos.is_empty() {
            return usage_fail("give either two positional outputs or --out-png/--out-truth, not both");
        }
        match (out_png_opt, out_truth_opt) {
            (Some(p), Some(t)) => (p, t),
            _ => return usage_fail("--out-png and --out-truth must be given together"),
        }
    } else if pos.len() == 2 {
        (pos[0].clone(), pos[1].clone())
    } else {
        return usage_fail(usage);
    };
    let (out_png, out_truth) = (out_png.as_str(), out_truth.as_str());
    if Path::new(out_png) == Path::new(out_truth) {
        return usage_fail("OUT.png and OUT.truth.json must be different paths");
    }
    let mut opts = SyntheticOptions::default();
    if let Some(s) = &paper {
        match parse_paper(s) {
            Ok((w, h)) => {
                opts.paper_w_mm = w;
                opts.paper_h_mm = h;
            }
            Err(e) => return usage_fail(&e),
        }
    }
    if let Some(s) = &skew {
        match s.parse::<f64>() {
            Ok(v) if v.is_finite() && v.abs() <= MAX_SKEW_DEG => opts.skew_deg = v,
            Ok(v) if v.is_finite() => {
                return usage_fail(&format!(
                    "--skew must be within -{MAX_SKEW_DEG}..{MAX_SKEW_DEG} degrees, got {v}"
                ))
            }
            _ => return usage_fail(&format!("--skew expects a number of degrees, got {s:?}")),
        }
    }
    if let Some(s) = &noise {
        match s.parse::<i64>() {
            Ok(v) if (0..=255).contains(&v) => opts.noise = v as u8,
            _ => return usage_fail(&format!("--noise expects an integer 0..255, got {s:?}")),
        }
    }
    let out = match generate(&opts, &source_name(out_png)) {
        Ok(o) => o,
        Err(e) => return fail(out_png, &e),
    };
    let files = vec![
        (PathBuf::from(out_png), out.png_bytes),
        (PathBuf::from(out_truth), out.truth_json.into_bytes()),
    ];
    if let Err((path, e)) = write_atomic_many(&files) {
        return fail(&path.display().to_string(), &e);
    }
    0
}

fn cmd_image(args: &[String]) -> i32 {
    if wants_help(args) {
        print!("{HELP}");
        return 0;
    }
    let mut pos: Vec<String> = Vec::new();
    let mut out: Option<String> = None;
    let mut paper: Option<String> = None;
    let mut max_res: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--out" || a == "--paper" || a == "--max-res" {
            let Some(v) = args.get(i + 1) else {
                return usage_fail(&format!("option {a} requires a value"));
            };
            if v.starts_with("--") {
                return usage_fail(&format!("option {a} requires a value"));
            }
            let slot = match a {
                "--out" => &mut out,
                "--paper" => &mut paper,
                _ => &mut max_res,
            };
            if slot.is_some() {
                return usage_fail(&format!("duplicate option {a}"));
            }
            *slot = Some(v.clone());
            i += 2;
        } else if a.starts_with("--") {
            return usage_fail(&format!("unknown option for image: {a}"));
        } else {
            pos.push(a.to_string());
            i += 1;
        }
    }
    if pos.len() != 1 {
        return usage_fail(
            "usage: scarpa-sense image IN.png --out OUT.json [--paper WxH_MM] [--max-res PX]",
        );
    }
    let input = &pos[0];
    let Some(output) = out.as_deref() else {
        return usage_fail("image requires --out OUT.json");
    };
    let paper_um_opt = match &paper {
        Some(s) => match parse_paper(s) {
            Ok((w, h)) => Some(paper_um(w, h)),
            Err(e) => return usage_fail(&e),
        },
        None => None,
    };
    let max_res_opt = match &max_res {
        Some(s) => match s.parse::<u32>() {
            Ok(v) if (MIN_MAX_RES..=MAX_MAX_RES).contains(&v) => Some(v),
            _ => {
                return usage_fail(&format!(
                    "--max-res expects an integer within {MIN_MAX_RES}..={MAX_MAX_RES}, got {s:?}"
                ))
            }
        },
        None => None,
    };
    let bytes = match fs::read(input) {
        Ok(b) => b,
        Err(e) => return fail(input, &SenseError::Io(format!("cannot read {input}: {e}"))),
    };
    let opts = ImageOptions { paper_um: paper_um_opt, max_res: max_res_opt };
    let drawing = match sense_png(&bytes, &source_name(input), &opts) {
        Ok(d) => d,
        Err(e) => return fail(input, &e),
    };
    let json = match drawing.to_json() {
        Ok(j) => j,
        Err(e) => return fail(output, &SenseError::Io(format!("cannot serialise JSON: {e}"))),
    };
    if let Err((path, e)) = write_one(output, json.into_bytes()) {
        return fail(&path.display().to_string(), &e);
    }
    0
}
