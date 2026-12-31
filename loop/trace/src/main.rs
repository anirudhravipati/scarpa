//! `scarpa-trace` command line interface.
//!
//! Exit codes: 0 operation succeeded (for `check`: within tolerance); 1 typed failure
//! (`scarpa-trace for <path>: <reason>` on stderr, no outputs) or `ok:false` / out-of-
//! tolerance result written to `DIR/result.json`; 2 usage error.

use std::fs;
use std::path::{Path, PathBuf};

use scarpa_trace::atomic::write_atomic_many;
use scarpa_trace::ops::{run_check, run_fit, RunOutput};
use scarpa_trace::spec::{load_spec, Op};
use scarpa_trace::TraceError;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
scarpa-trace - deterministic curve trace/fit/check sensor for the paper loop (scarpa.trace/1)

USAGE:
  scarpa-trace fit   --spec SPEC.json --out DIR
  scarpa-trace check --spec SPEC.json --out DIR
  scarpa-trace --help
  scarpa-trace --version

OPERATIONS:
  fit    Extract ink pixels in image.roi_px, keep those near the model seed, fit the
         requested model (line|circle|arc|ellipse|bezier|bspline) deterministically and
         write DIR/result.json (ok:true + drawing.*.create command + statistics) and
         DIR/overlay.png. Too little ink/support or a failed fit yields ok:false with a
         typed reason and no command.
  check  Take an authored Scarpa curve (command args, command object or entity JSON) in
         paper coordinates and measure it against the ink in the ROI: support, coverage,
         ink-to-curve residuals, within_tolerance, overlay.

SPEC (scarpa.trace/1):
  schema, op, image {path, roi_px:[x0,y0,x1,y1]},
  calibration {kind:\"pixel\", px_per_mm, origin_px:[x,y]}
            | {kind:\"paper_rect\", px:[x0,y0,x1,y1], paper_um:[x0,y0,x1,y1]},
  model, layer? (default \"0\"), seed {...} (fit), entity {...} (check),
  options {sagitta_um (50), max_residual_px (2.0), min_support_px (40),
           assoc_radius_px (max(3 px, 0.5 mm)), min_coverage (0.8),
           ink_threshold (Otsu)}
  A missing calibration is refused with the typed error \"calibration required\";
  coordinates are never guessed in pixel space. image.path is resolved relative to the
  spec file. PNG is required; JPEG and TIFF are decoded when available.

OUTPUT (DIR):
  result.json   scarpa.trace.result/1 (schema, op, ok, model, reason?, command?,
                statistics, overlay?, notes)
  overlay.png   ROI crop in grayscale, curve green when within tolerance else red,
                residual whiskers (magenta), ROI frame (blue), dashed seed (orange),
                legend with verdict and statistics

EXIT CODES:
  0  success: fit produced ok:true (verdict is in statistics.within_tolerance);
     check completed with within_tolerance:true
  1  typed failure (no outputs written) OR result.json written with fit ok:false /
     check within_tolerance:false (or check ok:false)
  2  usage error
";

fn usage_fail(msg: &str) -> i32 {
    eprintln!("scarpa-trace for usage: {msg}");
    2
}

fn parse_args(args: &[String]) -> Result<Option<(Op, PathBuf, PathBuf)>, String> {
    if args.is_empty() {
        return Err("missing subcommand (fit|check) or --help".to_string());
    }
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h" || args[0] == "help") {
        return Ok(None);
    }
    let op = match args[0].as_str() {
        "fit" => Op::Fit,
        "check" => Op::Check,
        "--help" | "-h" | "--version" | "-V" => {
            return Err(format!("unexpected argument {:?} (use it alone)", args[0]))
        }
        other => {
            return Err(format!(
                "unknown subcommand {other:?} (expected \"fit\" or \"check\")"
            ))
        }
    };
    let mut spec: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        let (flag, inline) = match a.split_once('=') {
            Some((f, v)) if f == "--spec" || f == "--out" => (f, Some(v.to_string())),
            _ => (a, None),
        };
        let val = match flag {
            "--spec" | "--out" => match inline {
                Some(v) => v,
                None => {
                    i += 1;
                    if i >= args.len() {
                        return Err(format!("{flag} requires a value"));
                    }
                    args[i].clone()
                }
            },
            other => {
                return Err(format!(
                    "unknown argument {other:?} (expected --spec PATH or --out DIR)"
                ))
            }
        };
        if val.is_empty() {
            return Err(format!("{flag} must not be empty"));
        }
        let slot = if flag == "--spec" { &mut spec } else { &mut out };
        if slot.is_some() {
            return Err(format!("{flag} given more than once"));
        }
        *slot = Some(PathBuf::from(val));
        i += 1;
    }
    let spec = spec.ok_or_else(|| "missing --spec SPEC.json".to_string())?;
    let out = out.ok_or_else(|| "missing --out DIR".to_string())?;
    Ok(Some((op, spec, out)))
}

fn write_outputs(out_dir: &Path, run: &RunOutput) -> Result<(), TraceError> {
    fs::create_dir_all(out_dir).map_err(|e| {
        TraceError::Io(format!(
            "cannot create output directory {}: {e}",
            out_dir.display()
        ))
    })?;
    let result_path = out_dir.join("result.json");
    let overlay_path = out_dir.join("overlay.png");
    write_atomic_many(&[
        (result_path, run.result.to_json_bytes()),
        (overlay_path, run.overlay_png.clone()),
    ])
}

fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() == 1 && (args[0] == "--version" || args[0] == "-V") {
        println!("scarpa-trace {VERSION}");
        return 0;
    }
    let parsed = match parse_args(&args) {
        Ok(p) => p,
        Err(msg) => return usage_fail(&msg),
    };
    let Some((op, spec_path, out_dir)) = parsed else {
        println!("{HELP}");
        return 0;
    };
    let spec_display = spec_path.display().to_string();
    let spec = match load_spec(&spec_path, op) {
        Ok(s) => s,
        Err(msg) => {
            let err = TraceError::Spec(msg);
            eprintln!("scarpa-trace for {spec_display}: {err}");
            return err.exit_code();
        }
    };
    let run_result = match op {
        Op::Fit => run_fit(&spec),
        Op::Check => run_check(&spec),
    };
    let run = match run_result {
        Ok(r) => r,
        Err(err) => {
            eprintln!("scarpa-trace for {spec_display}: {err}");
            return err.exit_code();
        }
    };
    if let Err(err) = write_outputs(&out_dir, &run) {
        eprintln!("scarpa-trace for {}: {err}", out_dir.display());
        return err.exit_code();
    }
    if !run.result.ok {
        if let Some(reason) = &run.result.reason {
            eprintln!(
                "scarpa-trace: {op} refused: {reason} (see {})",
                out_dir.join("result.json").display(),
                op = op.name()
            );
        }
    } else if op == Op::Check && !run.result.statistics.within_tolerance {
        eprintln!(
            "scarpa-trace: check outside tolerance (see {})",
            out_dir.join("result.json").display()
        );
    }
    run.result.exit_code()
}

fn main() {
    std::process::exit(run());
}
