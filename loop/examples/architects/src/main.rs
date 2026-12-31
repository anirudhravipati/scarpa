//! Generate the six architect studies through the built `scarpa-loop` CLI.
//!
//! Pipeline per study (all geometry comes from the library, the CLI does the
//! plan building, confirmation and plotting):
//!
//! 1. write `examples/architects/sensed/<slug>.sensed.json`
//! 2. `scarpa-loop import-sensed SENSED.json TMP.scarpa`
//! 3. `scarpa-loop accept TMP.scarpa --all examples/architects/<slug>.scarpa`
//! 4. `scarpa-loop report examples/architects/<slug>.scarpa` (read DERIVED)
//! 5. `scarpa-loop render examples/architects/<slug>.scarpa examples/architects/<slug>.svg`
//!
//! The sheet's own register line prints the DERIVED count, so the generator
//! runs a short fixed-point loop: build with the last count, let `report`
//! supply the real count, rebuild until the two agree (text never changes
//! geometry, so it settles in two passes). Nothing in the register is typed
//! by hand.

use serde_json::Value;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use scarpa_architect_studies::{studies, Study, SENSED_NOTE};

struct Summary {
    slug: String,
    output: String,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .canonicalize()
        .expect("repository root")
}

fn run(loop_exe: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new(loop_exe)
        .args(args)
        .output()
        .map_err(|e| format!("failed to start {}: {e}", loop_exe.display()))?;
    if !out.status.success() {
        return Err(format!(
            "scarpa-loop {} failed ({}): {}",
            args.first().copied().unwrap_or(""),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Parse the DERIVED count out of the deterministic `report` register line.
fn parse_derived(report: &str) -> Result<u64, String> {
    let marker = "DERIVED ";
    let line = report
        .lines()
        .find(|l| l.starts_with("register FACTS 0 / DERIVED "))
        .ok_or_else(|| "report has no register line".to_string())?;
    let rest = line
        .split_once(marker)
        .map(|(_, r)| r)
        .ok_or_else(|| "register line has no DERIVED count".to_string())?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits
        .parse::<u64>()
        .map_err(|_| format!("cannot parse DERIVED count from: {line}"))
}

/// Build one study into `out_dir`, writing sensed JSON to `sensed_dir`.
fn build_study(
    study: &Study,
    loop_exe: &Path,
    sensed_dir: &Path,
    out_dir: &Path,
    tmp_dir: &Path,
) -> Result<Summary, String> {
    fs::create_dir_all(sensed_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(tmp_dir).map_err(|e| e.to_string())?;

    let sensed_path = sensed_dir.join(format!("{}.sensed.json", study.slug));
    let import_path = tmp_dir.join(format!("{}.import.scarpa", study.slug));
    let plan_path = out_dir.join(format!("{}.scarpa", study.slug));
    let svg_path = out_dir.join(format!("{}.svg", study.slug));

    let mut derived: u64 = 0;
    for _attempt in 0..4 {
        let sheet = (study.build)(Some(derived));
        let doc: Value = sheet.to_sensed_json(SENSED_NOTE);
        let mut text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
        text.push('\n');
        fs::write(&sensed_path, text).map_err(|e| e.to_string())?;

        run(
            loop_exe,
            &[
                "import-sensed",
                sensed_path.to_str().unwrap(),
                import_path.to_str().unwrap(),
            ],
        )?;
        run(
            loop_exe,
            &[
                "accept",
                import_path.to_str().unwrap(),
                "--all",
                plan_path.to_str().unwrap(),
            ],
        )?;
        let report = run(loop_exe, &["report", plan_path.to_str().unwrap()])?;
        let found = parse_derived(&report)?;
        if found == derived {
            run(
                loop_exe,
                &[
                    "render",
                    plan_path.to_str().unwrap(),
                    svg_path.to_str().unwrap(),
                ],
            )?;
            let entities = report
                .lines()
                .find(|l| l.starts_with("entities "))
                .unwrap_or("")
                .to_string();
            let hits = report
                .lines()
                .find(|l| l.starts_with("intersections "))
                .unwrap_or("")
                .to_string();
            let out = format!(
                "{}\n{}\nregister: {}\nplan {} bytes · svg {} bytes",
                entities,
                hits,
                format!(
                    "FACTS 0 / DERIVED {found} / ESTIMATES 0 / PROPOSED 0"
                ),
                fs::metadata(&plan_path).map(|m| m.len()).unwrap_or(0),
                fs::metadata(&svg_path).map(|m| m.len()).unwrap_or(0)
            );
            return Ok(Summary {
                slug: study.slug.to_string(),
                output: out,
            });
        }
        derived = found;
    }
    Err(format!(
        "{}: register DERIVED count did not settle",
        study.slug
    ))
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut check = false;
    let mut loop_exe = repo_root().join("build").join("scarpa-loop.exe");
    let mut out_dir = repo_root().join("examples").join("architects");
    let mut only: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => check = true,
            "--loop" => {
                i += 1;
                loop_exe = PathBuf::from(args.get(i).expect("--loop needs a path"));
            }
            "--out" => {
                i += 1;
                out_dir = PathBuf::from(args.get(i).expect("--out needs a directory"));
            }
            "--only" => {
                i += 1;
                only = Some(args.get(i).expect("--only needs a slug").clone());
            }
            other => {
                eprintln!("unknown argument: {other}");
                eprintln!("usage: scarpa-architect-studies [--check] [--only SLUG] [--loop PATH] [--out DIR]");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    if !loop_exe.is_file() {
        eprintln!("scarpa-loop binary not found: {}", loop_exe.display());
        eprintln!("build it first (see BUILD.md), then re-run the generator");
        std::process::exit(1);
    }

    let tmp_dir = env::temp_dir().join("scarpa-architect-studies");
    let sensed_dir = out_dir.join("sensed");
    let selected: Vec<Study> = studies()
        .into_iter()
        .filter(|s| only.as_deref().map_or(true, |o| o == s.slug))
        .collect();
    if selected.is_empty() {
        eprintln!("no study matches --only {:?}", only);
        std::process::exit(2);
    }

    if check {
        // Regenerate everything into a temporary directory and compare bytes
        // with the checked-in artifacts.
        let verify_dir = tmp_dir.join("verify");
        if verify_dir.exists() {
            fs::remove_dir_all(&verify_dir).expect("clean verify dir");
        }
        let mut failed = false;
        for study in &selected {
            match build_study(study, &loop_exe, &verify_dir.join("sensed"), &verify_dir, &tmp_dir.join("work")) {
                Ok(_) => {
                    for name in [
                        format!("{}.scarpa", study.slug),
                        format!("{}.svg", study.slug),
                        format!("sensed/{}.sensed.json", study.slug),
                    ] {
                        let fresh = fs::read(verify_dir.join(&name)).expect("fresh artifact");
                        let existing = fs::read(out_dir.join(&name)).unwrap_or_default();
                        if fresh != existing {
                            println!("DIFF {} :: {}", study.slug, name);
                            failed = true;
                        } else {
                            println!("same {} :: {} ({} bytes)", study.slug, name, fresh.len());
                        }
                    }
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    failed = true;
                }
            }
        }
        if failed {
            eprintln!("determinism check failed");
            std::process::exit(1);
        }
        println!("determinism check OK: regenerated artifacts are byte-identical");
        return;
    }

    let mut failures = 0;
    for study in &selected {
        match build_study(study, &loop_exe, &sensed_dir, &out_dir, &tmp_dir.join("work")) {
            Ok(summary) => {
                println!("== {} ({}) ==", summary.slug, study.architect);
                println!("{}", summary.output);
            }
            Err(e) => {
                eprintln!("error: {e}");
                failures += 1;
            }
        }
    }
    if failures > 0 {
        std::process::exit(1);
    }
}
