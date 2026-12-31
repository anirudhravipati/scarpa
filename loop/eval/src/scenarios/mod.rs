//! Scenario engine: shared context, step timing, and the three v0 scenarios.

pub mod calibration;
pub mod command_envelope;
pub mod curves;
pub mod dxf;
pub mod kernel;
pub mod perf;
pub mod sheets;
pub mod synthetic;
pub mod synthetic_skew;

use crate::eval_report::{ScenarioResult, StepResult};
use crate::model::{parse_plan_file, parse_plan_str, validate_plan_doc, PlanDoc};
use crate::report::{
    check_register, parse_report, validate_report_consistency, IntersectionInfo, PlanReport,
};
use crate::runner::{run_command, one_line_preview, CmdOutput};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Loop,
    Sense,
}

impl Tool {
    pub fn binary_name(self) -> &'static str {
        match self {
            Tool::Loop => "scarpa-loop",
            Tool::Sense => "scarpa-sense",
        }
    }
}

pub struct ScenarioCtx {
    pub name: &'static str,
    pub dir: PathBuf,
    pub repo_root: PathBuf,
    pub loop_exe: PathBuf,
    pub sense_exe: Option<PathBuf>,
    pub transcript: String,
    pub steps: Vec<StepResult>,
    pub failures: Vec<String>,
    pub notes: Vec<String>,
    pub metrics: BTreeMap<String, Value>,
    failed: bool,
}

impl ScenarioCtx {
    pub fn new(
        name: &'static str,
        dir: PathBuf,
        repo_root: PathBuf,
        loop_exe: PathBuf,
        sense_exe: Option<PathBuf>,
    ) -> ScenarioCtx {
        ScenarioCtx {
            name,
            dir,
            repo_root,
            loop_exe,
            sense_exe,
            transcript: String::new(),
            steps: Vec::new(),
            failures: Vec::new(),
            notes: Vec::new(),
            metrics: BTreeMap::new(),
            failed: false,
        }
    }

    pub fn set_metric(&mut self, key: &str, value: Value) {
        self.metrics.insert(key.to_string(), value);
    }

    pub fn is_failed(&self) -> bool {
        self.failed
    }

    /// Run one timed step. A failing step records its failure and stops the
    /// scenario (dependent later steps are not executed).
    pub fn run_step<F>(&mut self, name: &str, f: F)
    where
        F: FnOnce(&mut ScenarioCtx) -> Result<(), String>,
    {
        if self.failed {
            return;
        }
        let started = Instant::now();
        let result = f(self);
        let duration_ms = started.elapsed().as_millis() as u64;
        match result {
            Ok(()) => self.steps.push(StepResult {
                name: name.to_string(),
                duration_ms,
                ok: true,
            }),
            Err(message) => {
                self.steps.push(StepResult {
                    name: name.to_string(),
                    duration_ms,
                    ok: false,
                });
                let failure = format!("{}: {}", name, message);
                self.transcript.push_str(&format!("FAIL {}\n", failure));
                self.failures.push(failure);
                self.failed = true;
            }
        }
    }

    pub fn note(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.transcript.push_str(&format!("note: {}\n", message));
        self.notes.push(message);
    }

    pub fn run_cli(&mut self, tool: Tool, args: &[&str]) -> Result<CmdOutput, String> {
        let exe = match tool {
            Tool::Loop => self.loop_exe.clone(),
            Tool::Sense => self
                .sense_exe
                .clone()
                .ok_or_else(|| "scarpa-sense binary is not available".to_string())?,
        };
        self.transcript.push_str(&format!(
            "$ {} {}\n",
            tool.binary_name(),
            args.join(" ")
        ));
        let out = run_command(&exe, args, &self.dir)?;
        self.transcript.push_str(&format!(
            "exit={} duration_ms={}\n",
            out.exit_description(),
            out.duration_ms
        ));
        if !out.stdout.is_empty() {
            self.transcript.push_str("--- stdout ---\n");
            self.transcript.push_str(&out.stdout);
            if !out.stdout.ends_with('\n') {
                self.transcript.push('\n');
            }
        }
        if !out.stderr.is_empty() {
            self.transcript.push_str("--- stderr ---\n");
            self.transcript.push_str(&out.stderr);
            if !out.stderr.ends_with('\n') {
                self.transcript.push('\n');
            }
        }
        Ok(out)
    }

    /// Run a CLI verb and require exit code 0, with stdout/stderr in the error.
    pub fn run_cli_ok(&mut self, tool: Tool, args: &[&str]) -> Result<CmdOutput, String> {
        let label = format!("{} {}", tool.binary_name(), args.join(" "));
        let out = self.run_cli(tool, args)?;
        if out.ok() {
            Ok(out)
        } else {
            Err(format!(
                "`{}` failed ({}); stderr: {}; stdout: {}",
                label,
                out.exit_description(),
                one_line_preview(&out.stderr),
                one_line_preview(&out.stdout)
            ))
        }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn read_text(&self, name: &str) -> Result<String, String> {
        fs::read_to_string(self.path(name))
            .map_err(|e| format!("cannot read artifact `{}`: {}", name, e))
    }

    pub fn read_bytes(&self, name: &str) -> Result<Vec<u8>, String> {
        fs::read(self.path(name)).map_err(|e| format!("cannot read artifact `{}`: {}", name, e))
    }

    pub fn write_text(&self, name: &str, contents: &str) -> Result<(), String> {
        fs::write(self.path(name), contents)
            .map_err(|e| format!("cannot write artifact `{}`: {}", name, e))
    }

    pub fn write_bytes(&self, name: &str, contents: &[u8]) -> Result<(), String> {
        fs::write(self.path(name), contents)
            .map_err(|e| format!("cannot write artifact `{}`: {}", name, e))
    }
}

// ---------------------------------------------------------------------------
// Shared check helpers
// ---------------------------------------------------------------------------

pub(crate) fn ensure(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

pub(crate) fn require_file(ctx: &ScenarioCtx, name: &str) -> Result<(), String> {
    let p = ctx.path(name);
    let meta = fs::metadata(&p)
        .map_err(|e| format!("expected artifact `{}` was not created: {}", name, e))?;
    if !meta.is_file() {
        return Err(format!("artifact `{}` is not a regular file", name));
    }
    if meta.len() == 0 {
        return Err(format!("artifact `{}` is empty", name));
    }
    Ok(())
}

/// Parse a `scarpa.plan/1` JSON file. In the binary `.scarpa` world this is
/// always a debug export produced by `scarpa-loop export-json`, never a plan
/// input to a verb.
pub(crate) fn parse_plan_checked(ctx: &ScenarioCtx, name: &str) -> Result<PlanDoc, String> {
    let plan = parse_plan_file(&ctx.path(name))?;
    validate_plan_doc(&plan)?;
    Ok(plan)
}

/// Run `scarpa-loop export-json PLAN.scarpa OUT.json` twice and require the
/// two exports to be byte-identical, then parse `OUT.json` with the strict
/// `scarpa.plan/1` parser. The second export is removed on success.
pub(crate) fn export_plan_json(
    ctx: &mut ScenarioCtx,
    plan_scarpa: &str,
    out_json: &str,
) -> Result<PlanDoc, String> {
    ctx.run_cli_ok(Tool::Loop, &["export-json", plan_scarpa, out_json])?;
    let first = ctx.read_bytes(out_json)?;
    let reexport = format!("reexport-{}", out_json);
    ctx.run_cli_ok(
        Tool::Loop,
        &["export-json", plan_scarpa, reexport.as_str()],
    )?;
    let second = ctx.read_bytes(&reexport)?;
    ensure(
        first == second,
        format!(
            "export-json is not byte-identical on re-run for {}: {} ({} bytes) vs {} ({} bytes)",
            plan_scarpa,
            out_json,
            first.len(),
            reexport,
            second.len()
        ),
    )?;
    let _ = fs::remove_file(ctx.path(&reexport));
    let text = String::from_utf8(first)
        .map_err(|e| format!("export-json {} is not valid UTF-8: {}", out_json, e))?;
    let plan = parse_plan_str(&text).map_err(|e| format!("{}: {}", out_json, e))?;
    validate_plan_doc(&plan)?;
    Ok(plan)
}

/// Build the re-run argument list for an authored verb: identical verb and
/// inputs, with only the trailing output path replaced by `rerun_out`.
pub(crate) fn rerun_args(args: &[&str], rerun_out: &str) -> Vec<String> {
    let mut v: Vec<String> = args[..args.len().saturating_sub(1)]
        .iter()
        .map(|s| s.to_string())
        .collect();
    v.push(rerun_out.to_string());
    v
}

/// Run an authored plan verb that writes a `.scarpa` file, then re-run the
/// same verb on the same input to `rerun_out` and require byte-identical
/// `.scarpa` output. The re-run file is removed on success (kept on failure).
pub(crate) fn run_plan_verb(
    ctx: &mut ScenarioCtx,
    args: &[&str],
    out_file: &str,
    rerun_out: &str,
) -> Result<(), String> {
    ensure(
        args.len() >= 2,
        format!("internal: plan verb args too short: {:?}", args),
    )?;
    ctx.run_cli_ok(Tool::Loop, args)?;
    let rerun = rerun_args(args, rerun_out);
    let rerun_refs: Vec<&str> = rerun.iter().map(|s| s.as_str()).collect();
    ctx.run_cli_ok(Tool::Loop, &rerun_refs)?;
    let first = ctx.read_bytes(out_file)?;
    let second = ctx.read_bytes(rerun_out)?;
    ensure(
        !first.is_empty(),
        format!("{} is empty after `scarpa-loop {}`", out_file, args.join(" ")),
    )?;
    ensure(
        first == second,
        format!(
            "re-running `scarpa-loop {}` is not byte-identical: {} ({} bytes) vs {} ({} bytes)",
            args.join(" "),
            out_file,
            first.len(),
            rerun_out,
            second.len()
        ),
    )?;
    let _ = fs::remove_file(ctx.path(rerun_out));
    Ok(())
}

/// Return a copy of `bytes` with one byte flipped (byte at `index % len`).
/// Used by the corrupted-`.scarpa` negative test.
pub(crate) fn flip_byte_copy(bytes: &[u8], index: usize) -> Vec<u8> {
    let mut v = bytes.to_vec();
    if !v.is_empty() {
        let i = index % v.len();
        v[i] ^= 0xFF;
    }
    v
}

/// Read the SCMB header fields from plan bytes without checking schema.
pub(crate) fn scmb_schema_version(bytes: &[u8]) -> Option<u16> {
    if bytes.len() < 32 || !bytes.starts_with(b"SCMB") {
        return None;
    }
    Some(u16::from_le_bytes([bytes[6], bytes[7]]))
}

/// Read a `.scarpa` file and check the normative SCMB v1 plan header
/// (`docs/paper-loop/schema10-modelspace-sheets.md`, schema slice 10): magic
/// `SCMB`, format_version 1, schema_version 10, flags 0, header_size 32,
/// 8 sections, file_length equals the actual byte length. Returns the bytes.
pub(crate) fn read_scarpa_checked(ctx: &ScenarioCtx, name: &str) -> Result<Vec<u8>, String> {
    let bytes = ctx.read_bytes(name)?;
    if bytes.len() < 32 || !bytes.starts_with(b"SCMB") {
        return Err(format!(
            "{} is not an SCMB v1 binary plan file ({} bytes, prefix {:?})",
            name,
            bytes.len(),
            &bytes[..bytes.len().min(8)]
        ));
    }
    let format_version = u16::from_le_bytes([bytes[4], bytes[5]]);
    let schema_version = u16::from_le_bytes([bytes[6], bytes[7]]);
    let flags = u16::from_le_bytes([bytes[8], bytes[9]]);
    let header_size = u16::from_le_bytes([bytes[10], bytes[11]]);
    let section_count = u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    let file_length = u64::from_le_bytes([
        bytes[24], bytes[25], bytes[26], bytes[27], bytes[28], bytes[29], bytes[30], bytes[31],
    ]);
    ensure(
        format_version == 1
            && schema_version == 10
            && flags == 0
            && header_size == 32
            && section_count == 8
            && file_length == bytes.len() as u64,
        format!(
            "{} has invalid SCMB plan header: format_version={} schema_version={} flags={} header_size={} section_count={} file_length={} actual_len={}",
            name, format_version, schema_version, flags, header_size, section_count, file_length, bytes.len()
        ),
    )?;
    Ok(bytes)
}

/// Run `scarpa-loop report PLAN`, parse it, and check internal consistency.
pub(crate) fn report_of(ctx: &mut ScenarioCtx, plan_file: &str) -> Result<PlanReport, String> {
    let out = ctx.run_cli_ok(Tool::Loop, &["report", plan_file])?;
    let rep = parse_report(&out.stdout).map_err(|e| {
        format!(
            "report {}: {}\n--- stdout ---\n{}",
            plan_file, e, out.stdout
        )
    })?;
    validate_report_consistency(&rep).map_err(|e| format!("report {}: {}", plan_file, e))?;
    Ok(rep)
}

pub(crate) struct ExpectIntersection<'a> {
    pub a: &'a str,
    pub b: &'a str,
    pub kind: &'a str,
    pub at: Option<(f64, f64)>,
}

pub(crate) const INTERSECTION_TOL_UM: f64 = 0.01;

fn fmt_intersection(i: &IntersectionInfo) -> String {
    format!(
        "({}~{}, {:.3}, {:.3}, {})",
        i.a, i.b, i.x_um, i.y_um, i.kind
    )
}

fn describe_intersections(list: &[IntersectionInfo]) -> String {
    if list.is_empty() {
        "none".to_string()
    } else {
        list.iter().map(fmt_intersection).collect::<Vec<_>>().join("; ")
    }
}

/// Require the report's intersection list to be exactly `expected`
/// (un-ordered, one-to-one; coordinates within 0.01 µm when specified).
pub(crate) fn expect_intersections(
    rep: &PlanReport,
    expected: &[ExpectIntersection<'_>],
) -> Result<(), String> {
    if rep.intersections_count != expected.len() as i64
        || rep.intersections.len() != expected.len()
    {
        return Err(format!(
            "expected {} intersections, report has count={} lines={}: {}",
            expected.len(),
            rep.intersections_count,
            rep.intersections.len(),
            describe_intersections(&rep.intersections)
        ));
    }
    let mut remaining: Vec<&IntersectionInfo> = rep.intersections.iter().collect();
    for exp in expected {
        let pos = remaining
            .iter()
            .position(|i| {
                i.has_pair(exp.a, exp.b)
                    && i.kind == exp.kind
                    && match exp.at {
                        Some((x, y)) => {
                            (i.x_um - x).abs() <= INTERSECTION_TOL_UM
                                && (i.y_um - y).abs() <= INTERSECTION_TOL_UM
                        }
                        None => true,
                    }
            })
            .ok_or_else(|| {
                format!(
                    "missing expected intersection {}~{} kind={} {} ; report has: {}",
                    exp.a,
                    exp.b,
                    exp.kind,
                    match exp.at {
                        Some((x, y)) => format!("at ({:.3}, {:.3})", x, y),
                        None => String::new(),
                    },
                    describe_intersections(&rep.intersections)
                )
            })?;
        remaining.remove(pos);
    }
    if !remaining.is_empty() {
        let extra = remaining
            .iter()
            .map(|i| fmt_intersection(i))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("unexpected extra intersections: {}", extra));
    }
    Ok(())
}

pub(crate) fn check_intersection_kinds(
    rep: &PlanReport,
    proper: usize,
    endpoint: usize,
    overlap: usize,
) -> Result<(), String> {
    let p = rep.kind_count("proper");
    let e = rep.kind_count("endpoint");
    let o = rep.kind_count("overlap");
    ensure(
        p == proper && e == endpoint && o == overlap,
        format!(
            "intersection kinds proper={} endpoint={} overlap={}, expected proper={} endpoint={} overlap={}",
            p, e, o, proper, endpoint, overlap
        ),
    )
}

pub(crate) fn check_register_for_plan(rep: &PlanReport, expected_proposed: i64) -> Result<(), String> {
    check_register(rep, expected_proposed)
}

// ---------------------------------------------------------------------------
// Scenario registry
// ---------------------------------------------------------------------------

pub struct ScenarioDef {
    pub name: &'static str,
    pub run: fn(&mut ScenarioCtx),
    pub tools: &'static [Tool],
}

const LOOP_ONLY: &[Tool] = &[Tool::Loop];
const LOOP_AND_SENSE: &[Tool] = &[Tool::Loop, Tool::Sense];

pub const SCENARIOS: &[ScenarioDef] = &[
    ScenarioDef {
        name: "synthetic_image_loop",
        run: synthetic::run,
        tools: LOOP_AND_SENSE,
    },
    ScenarioDef {
        name: "synthetic_skew_noise_loop",
        run: synthetic_skew::run,
        tools: LOOP_AND_SENSE,
    },
    ScenarioDef {
        name: "dxf_vector_loop",
        run: dxf::run,
        tools: LOOP_AND_SENSE,
    },
    ScenarioDef {
        name: "kernel_invariants",
        run: kernel::run,
        tools: LOOP_ONLY,
    },
    ScenarioDef {
        name: "calibration_and_sensor_edges",
        run: calibration::run,
        tools: LOOP_AND_SENSE,
    },
    ScenarioDef {
        name: "perf_budgets",
        run: perf::run,
        tools: LOOP_ONLY,
    },
    ScenarioDef {
        name: "command_envelope_loop",
        run: command_envelope::run,
        tools: LOOP_ONLY,
    },
    ScenarioDef {
        name: "curves_loop",
        run: curves::run,
        tools: LOOP_ONLY,
    },
    ScenarioDef {
        name: "sheets_loop",
        run: sheets::run,
        tools: LOOP_ONLY,
    },
];

pub fn scenario_names() -> Vec<&'static str> {
    SCENARIOS.iter().map(|s| s.name).collect()
}

/// Finalize a finished scenario: write `transcript.txt`, remove the artifact
/// directory on success unless `--keep` (failure artifacts are always kept).
pub fn finalize_scenario(
    ctx: &ScenarioCtx,
    ok: bool,
    duration_ms: u64,
    keep: bool,
) -> ScenarioResult {
    // Persist the transcript while the directory still exists.
    let _ = fs::write(ctx.path("transcript.txt"), ctx.transcript.as_bytes());
    let kept = keep || !ok;
    if !kept {
        let _ = fs::remove_dir_all(&ctx.dir);
    }
    ScenarioResult {
        name: ctx.name.to_string(),
        ok,
        duration_ms,
        steps: ctx.steps.clone(),
        failures: ctx.failures.clone(),
        metrics: ctx.metrics.clone(),
    }
}

pub fn dir_display(dir: &Path, repo_root: &Path) -> String {
    match dir.strip_prefix(repo_root) {
        Ok(rel) => rel.display().to_string(),
        Err(_) => dir.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rerun_args_replaces_only_the_trailing_output() {
        let args = ["accept", "plan.scarpa", "--all", "confirmed.scarpa"];
        let rerun = rerun_args(&args, "confirmed.rerun.scarpa");
        assert_eq!(
            rerun,
            vec![
                "accept",
                "plan.scarpa",
                "--all",
                "confirmed.rerun.scarpa"
            ]
        );
        let move_args = ["move", "confirmed.scarpa", "e1", "5000", "-3000", "moved.scarpa"];
        let rerun = rerun_args(&move_args, "moved.rerun.scarpa");
        assert_eq!(
            rerun,
            vec![
                "move",
                "confirmed.scarpa",
                "e1",
                "5000",
                "-3000",
                "moved.rerun.scarpa"
            ]
        );
        // Every authored plan verb ends with the output path, so the re-run
        // keeps all inputs/steps identical.
        let import_args = ["import-sensed", "sensed.json", "plan.scarpa"];
        assert_eq!(
            rerun_args(&import_args, "plan.rerun.scarpa"),
            vec!["import-sensed", "sensed.json", "plan.rerun.scarpa"]
        );
        let add_args = [
            "add-line",
            "confirmed.scarpa",
            "WALLS",
            "10000",
            "50000",
            "110000",
            "50000",
            "added.scarpa",
        ];
        let rerun = rerun_args(&add_args, "added.rerun.scarpa");
        assert_eq!(rerun.len(), add_args.len());
        assert_eq!(rerun[0], "add-line");
        assert_eq!(rerun[1], "confirmed.scarpa");
        assert_eq!(rerun[rerun.len() - 1], "added.rerun.scarpa");
    }

    #[test]
    fn flip_byte_copy_changes_exactly_one_byte() {
        let original = vec![1u8, 2, 3, 4, 5];
        let flipped = flip_byte_copy(&original, 3);
        assert_eq!(flipped.len(), original.len());
        let diffs: Vec<usize> = original
            .iter()
            .zip(flipped.iter())
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(diffs, vec![3]);
        assert_eq!(flipped[3], 4u8 ^ 0xFF);
        // Index wraps (len / 2 is what the scenario uses).
        let wrapped = flip_byte_copy(&[9u8, 8, 7], 5);
        assert_eq!(wrapped, vec![9, 8, 7u8 ^ 0xFF]);
        assert_eq!(flip_byte_copy(&[9u8, 8, 7], 7)[1], 8u8 ^ 0xFF);
        assert!(flip_byte_copy(&[], 0).is_empty());
    }
}
