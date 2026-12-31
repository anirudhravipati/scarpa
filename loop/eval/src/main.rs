//! `scarpa-eval` CLI: runs the paper-loop eval/E2E scenarios and writes
//! `build/eval-report.json` (`scarpa.eval/1`).
//!
//! Exit codes: 0 all scenarios pass, 1 scenario/build failure (including
//! missing binaries), 2 usage error.

use scarpa_eval::eval_report::{EvalReport, ScenarioResult, SANITY_CEILING_MS};
use scarpa_eval::runner::{build_binaries, find_repo_root, locate_binaries, Binaries};
use scarpa_eval::scenarios::{
    dir_display, finalize_scenario, scenario_names, ScenarioCtx, ScenarioDef, Tool, SCENARIOS,
};
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

#[derive(Debug, Clone, Default)]
struct Cli {
    build: bool,
    keep: bool,
    only: Vec<String>,
}

enum CliAction {
    Run(Cli),
    Help,
}

fn usage() -> String {
    format!(
        "scarpa-eval — Scarpa paper-loop eval/E2E harness (Rust)\n\
         \n\
         usage: scarpa-eval [--build] [--keep] [--only <scenario>[,<scenario>...]]\n\
         \n\
         options:\n\
         \x20 --build   build scarpa-sense (cargo build --release in loop/sense) and\n\
         \x20           scarpa-loop (blood build in loop/) before running scenarios\n\
         \x20 --keep    keep scenario artifacts under build/eval/<scenario>/\n\
         \x20           (without --keep, artifacts of passing scenarios are removed;\n\
         \x20           failing scenarios always keep their artifacts)\n\
         \x20 --only    run only the named scenario(s), comma-separated or repeated\n\
         \x20 --help    show this help\n\
         \n\
         scenarios: {}\n\
         \n\
         binaries: env SCARPA_LOOP_EXE / SCARPA_SENSE_EXE override discovery;\n\
         \x20 otherwise build/scarpa-loop.exe, build/scarpa-sense.exe, and cached\n\
         \x20 cargo-target release binaries for scarpa-sense.\n\
         \n\
         output: build/eval-report.json (scarpa.eval/1); scenario artifacts under build/eval/<scenario>/\n\
         exit codes: 0 all pass, 1 failures, 2 usage error",
        scenario_names().join(", ")
    )
}

fn push_only(out: &mut Vec<String>, value: &str) -> Result<(), String> {
    let mut any = false;
    for part in value.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        any = true;
        if !out.iter().any(|x| x == p) {
            out.push(p.to_string());
        }
    }
    if !any {
        return Err("--only requires a non-empty scenario name".to_string());
    }
    Ok(())
}

fn parse_cli(args: &[String]) -> Result<CliAction, String> {
    let mut cli = Cli::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--build" => cli.build = true,
            "--keep" => cli.keep = true,
            "--help" | "-h" => return Ok(CliAction::Help),
            "--only" => {
                i += 1;
                if i >= args.len() {
                    return Err("--only requires a scenario name".to_string());
                }
                push_only(&mut cli.only, &args[i])?;
            }
            other if other.starts_with("--only=") => {
                push_only(&mut cli.only, &other["--only=".len()..])?;
            }
            other => return Err(format!("unknown argument `{}`", other)),
        }
        i += 1;
    }
    let known = scenario_names();
    for name in &cli.only {
        if !known.iter().any(|k| k == name) {
            return Err(format!(
                "unknown scenario `{}` (known: {})",
                name,
                known.join(", ")
            ));
        }
    }
    Ok(CliAction::Run(cli))
}

fn print_binary_status(label: &str, res: &Result<std::path::PathBuf, String>) {
    match res {
        Ok(p) => println!("  {}: {}", label, p.display()),
        Err(e) => println!("  {}: {}", label, e),
    }
}

fn missing_tools(def: &ScenarioDef, binaries: &Binaries) -> Vec<String> {
    let mut missing: Vec<String> = Vec::new();
    for tool in def.tools {
        let res = match tool {
            Tool::Loop => &binaries.loop_exe,
            Tool::Sense => &binaries.sense_exe,
        };
        if let Err(e) = res {
            if !missing.contains(e) {
                missing.push(e.clone());
            }
        }
    }
    missing
}

fn run(cli: Cli) -> ExitCode {
    let repo_root = find_repo_root();

    if cli.build {
        if let Err(e) = build_binaries(&repo_root) {
            eprintln!("scarpa-eval: build failed: {}", e);
            return ExitCode::from(1);
        }
    }

    let binaries = locate_binaries(&repo_root);
    println!(
        "scarpa-eval: schema=scarpa.eval/1 root={} build={} keep={}",
        repo_root.display(),
        cli.build,
        cli.keep
    );
    print_binary_status("scarpa-loop", &binaries.loop_exe);
    print_binary_status("scarpa-sense", &binaries.sense_exe);

    let selected: Vec<&ScenarioDef> = SCENARIOS
        .iter()
        .filter(|s| cli.only.is_empty() || cli.only.iter().any(|n| n == s.name))
        .collect();
    let eval_root = repo_root.join("build").join("eval");

    let mut results: Vec<ScenarioResult> = Vec::new();
    let mut notes_per_result: Vec<Vec<String>> = Vec::new();
    let mut artifacts_present: Vec<bool> = Vec::new();

    for def in selected {
        let started = Instant::now();
        let missing = missing_tools(def, &binaries);
        if !missing.is_empty() {
            results.push(ScenarioResult {
                name: def.name.to_string(),
                ok: false,
                duration_ms: started.elapsed().as_millis() as u64,
                steps: Vec::new(),
                failures: missing,
                metrics: Default::default(),
            });
            notes_per_result.push(Vec::new());
            artifacts_present.push(false);
            continue;
        }
        let loop_exe = match binaries.loop_path() {
            Ok(p) => p.clone(),
            Err(e) => {
                results.push(ScenarioResult {
                    name: def.name.to_string(),
                    ok: false,
                    duration_ms: 0,
                    steps: Vec::new(),
                    failures: vec![e],
                    metrics: Default::default(),
                });
                notes_per_result.push(Vec::new());
                artifacts_present.push(false);
                continue;
            }
        };
        let sense_exe = binaries.sense_path().ok().cloned();
        let dir = eval_root.join(def.name);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        if let Err(e) = fs::create_dir_all(&dir) {
            results.push(ScenarioResult {
                name: def.name.to_string(),
                ok: false,
                duration_ms: started.elapsed().as_millis() as u64,
                steps: Vec::new(),
                failures: vec![format!(
                    "cannot create scenario directory {}: {}",
                    dir.display(),
                    e
                )],
                metrics: Default::default(),
            });
            notes_per_result.push(Vec::new());
            artifacts_present.push(false);
            continue;
        }
        let mut ctx = ScenarioCtx::new(def.name, dir, repo_root.clone(), loop_exe, sense_exe);
        (def.run)(&mut ctx);
        let duration_ms = started.elapsed().as_millis() as u64;
        let ok = !ctx.is_failed();
        let result = finalize_scenario(&ctx, ok, duration_ms, cli.keep);
        let notes = ctx.notes.clone();
        results.push(result);
        notes_per_result.push(notes);
        artifacts_present.push(true);
    }

    let report = EvalReport::new(results);
    let report_path = repo_root.join("build").join("eval-report.json");
    if let Some(parent) = report_path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            eprintln!(
                "scarpa-eval: cannot create {}: {}",
                parent.display(),
                e
            );
            return ExitCode::from(1);
        }
    }
    let json = match report.to_deterministic_json() {
        Ok(j) => j,
        Err(e) => {
            eprintln!("scarpa-eval: {}", e);
            return ExitCode::from(1);
        }
    };
    if let Err(e) = fs::write(&report_path, json.as_bytes()) {
        eprintln!(
            "scarpa-eval: cannot write {}: {}",
            report_path.display(),
            e
        );
        return ExitCode::from(1);
    }

    println!();
    for (i, sc) in report.scenarios.iter().enumerate() {
        let status = if sc.ok { "PASS" } else { "FAIL" };
        println!(
            "{} {}  {} ms (sanity ceiling {} ms, {} steps)",
            status,
            sc.name,
            sc.duration_ms,
            SANITY_CEILING_MS,
            sc.steps.len()
        );
        if let Some(notes) = notes_per_result.get(i) {
            for note in notes {
                println!("    note: {}", note);
            }
        }
        for step in &sc.steps {
            if !step.ok {
                println!("    FAILED STEP {}  {} ms", step.name, step.duration_ms);
            }
        }
        for failure in &sc.failures {
            println!("    failure: {}", failure.replace('\n', "\n             "));
        }
        if artifacts_present.get(i).copied().unwrap_or(false) && (cli.keep || !sc.ok) {
            let dir = eval_root.join(&sc.name);
            println!("    artifacts: {}", dir_display(&dir, &repo_root));
        }
    }
    println!();
    println!(
        "TOTAL {} scenarios: {} passed, {} failed; {} steps; {} ms (sanity ceiling {} ms per scenario, within={})",
        report.totals.scenarios,
        report.totals.passed,
        report.totals.failed,
        report.totals.steps,
        report.totals.duration_ms,
        report.totals.sanity_ceiling_ms,
        report.totals.within_sanity_ceiling
    );
    let rel_report = match Path::new(&report_path).strip_prefix(&repo_root) {
        Ok(p) => p.display().to_string(),
        Err(_) => report_path.display().to_string(),
    };
    println!("report: {}", rel_report);
    if report.ok {
        println!("RESULT: PASS");
        ExitCode::SUCCESS
    } else {
        println!("RESULT: FAIL");
        ExitCode::from(1)
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let cli = match parse_cli(&args) {
        Ok(CliAction::Help) => {
            println!("{}", usage());
            return ExitCode::SUCCESS;
        }
        Ok(CliAction::Run(c)) => c,
        Err(e) => {
            eprintln!("scarpa-eval: {}\n\n{}", e, usage());
            return ExitCode::from(2);
        }
    };
    run(cli)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parses_flags_and_only() {
        let cli = match parse_cli(&s(&["--build", "--keep", "--only", "kernel_invariants"]))
            .unwrap()
        {
            CliAction::Run(c) => c,
            CliAction::Help => panic!("expected run"),
        };
        assert!(cli.build);
        assert!(cli.keep);
        assert_eq!(cli.only, vec!["kernel_invariants"]);

        let cli = match parse_cli(&s(&["--only=dxf_vector_loop,synthetic_image_loop"]))
            .unwrap()
        {
            CliAction::Run(c) => c,
            CliAction::Help => panic!("expected run"),
        };
        assert_eq!(cli.only, vec!["dxf_vector_loop", "synthetic_image_loop"]);
        // Repeated --only deduplicates.
        let cli = match parse_cli(&s(&[
            "--only",
            "kernel_invariants",
            "--only=kernel_invariants,dxf_vector_loop",
        ]))
        .unwrap()
        {
            CliAction::Run(c) => c,
            CliAction::Help => panic!("expected run"),
        };
        assert_eq!(cli.only, vec!["kernel_invariants", "dxf_vector_loop"]);
    }

    #[test]
    fn rejects_unknown_args_and_scenarios() {
        assert!(parse_cli(&s(&["--nope"])).is_err());
        assert!(parse_cli(&s(&["--only"])).is_err());
        assert!(parse_cli(&s(&["--only", "no_such_scenario"])).is_err());
        assert!(parse_cli(&s(&["--only=,"])).is_err());
        assert!(matches!(parse_cli(&s(&["--help"])).unwrap(), CliAction::Help));
    }

    #[test]
    fn scenario_registry_is_stable() {
        assert_eq!(
            scenario_names(),
            vec![
                "synthetic_image_loop",
                "synthetic_skew_noise_loop",
                "dxf_vector_loop",
                "kernel_invariants",
                "calibration_and_sensor_edges",
                "perf_budgets",
                "command_envelope_loop",
                "curves_loop",
                "sheets_loop"
            ]
        );
    }
}
