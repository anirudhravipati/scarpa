//! Scenario 6 — `perf_budgets`:
//! generate 100-line and 500-line binary `.scarpa` plans via harness-written
//! `scarpa.sensed/1` → `import-sensed` → `accept`, record the median of three
//! process-wall samples for `report` (100 entities) and `render` (500
//! entities), and publish a deterministic `metrics` map in the eval report.
//!
//! Timing never fails correctness: over-budget measurements set
//! `within_report`/`within_render`/`within` false and emit a WARNING note, but
//! the scenario still passes as long as the commands themselves succeed and
//! their outputs are correct.

use super::{
    ensure, export_plan_json, read_scarpa_checked, require_file, ScenarioCtx, Tool,
};
use crate::model::{
    check_accept_only, check_import_matches_sensed, parse_sensed_str, validate_sensed_doc,
};
use crate::report::{parse_report, validate_report_consistency};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Performance budgets (v0 targets, `docs/paper-loop/team-process.md`).
pub const BUDGET_REPORT_100_MS: u64 = 50;
pub const BUDGET_RENDER_500_MS: u64 = 100;
pub const LINES_100: usize = 100;
pub const LINES_500: usize = 500;

/// Median of three wall-clock samples in milliseconds.
pub fn median_of_three(samples: [u64; 3]) -> u64 {
    let mut s = samples;
    s.sort_unstable();
    s[1]
}

/// Budget evaluation plus deterministic metrics map and warning notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfBudget {
    pub report_100_ms: u64,
    pub render_500_ms: u64,
    pub budget_report_ms: u64,
    pub budget_render_ms: u64,
    pub within_report: bool,
    pub within_render: bool,
    pub within: bool,
}

impl PerfBudget {
    pub fn evaluate(report_100_ms: u64, render_500_ms: u64) -> PerfBudget {
        let budget_report_ms = BUDGET_REPORT_100_MS;
        let budget_render_ms = BUDGET_RENDER_500_MS;
        let within_report = report_100_ms <= budget_report_ms;
        let within_render = render_500_ms <= budget_render_ms;
        PerfBudget {
            report_100_ms,
            render_500_ms,
            budget_report_ms,
            budget_render_ms,
            within_report,
            within_render,
            within: within_report && within_render,
        }
    }

    /// Deterministic metrics map for `scenario.metrics`: keys are inserted
    /// into a `BTreeMap` so JSON serialisation is lexicographically sorted.
    pub fn metrics(&self, entities_100: usize, entities_500: usize) -> BTreeMap<String, Value> {
        let mut m = BTreeMap::new();
        m.insert(
            "report_100_ms".to_string(),
            json!(self.report_100_ms),
        );
        m.insert(
            "render_500_ms".to_string(),
            json!(self.render_500_ms),
        );
        m.insert(
            "budget_report_ms".to_string(),
            json!(self.budget_report_ms),
        );
        m.insert(
            "budget_render_ms".to_string(),
            json!(self.budget_render_ms),
        );
        m.insert("within_report".to_string(), json!(self.within_report));
        m.insert("within_render".to_string(), json!(self.within_render));
        m.insert("within".to_string(), json!(self.within));
        m.insert("entities_100".to_string(), json!(entities_100));
        m.insert("entities_500".to_string(), json!(entities_500));
        m
    }

    /// Notes to emit: measured summary plus a WARNING for each over-budget
    /// measurement (never an error; timing does not fail correctness).
    pub fn notes(&self) -> Vec<String> {
        let mut notes = vec![format!(
            "perf budgets: report_100_ms={} (budget {} within_report={}) render_500_ms={} (budget {} within_render={}) within={}",
            self.report_100_ms,
            self.budget_report_ms,
            self.within_report,
            self.render_500_ms,
            self.budget_render_ms,
            self.within_render,
            self.within
        )];
        if !self.within_report {
            notes.push(format!(
                "WARNING perf over budget: report_100_ms={} exceeds budget_report_ms={}",
                self.report_100_ms, self.budget_report_ms
            ));
        }
        if !self.within_render {
            notes.push(format!(
                "WARNING perf over budget: render_500_ms={} exceeds budget_render_ms={}",
                self.render_500_ms, self.budget_render_ms
            ));
        }
        notes
    }
}

/// Generate `rows * cols` distinct, parallel, non-overlapping horizontal lines
/// inside the A3 paper (0..420000 x 0..297000 µm) on layer "0".
fn plan_lines(
    count: usize,
    cols: usize,
    x0: i64,
    dx: i64,
    seg_len: i64,
    y0: i64,
    dy: i64,
) -> Vec<((i64, i64), (i64, i64))> {
    assert_eq!(count % cols, 0, "count must be a multiple of cols");
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let row = (i / cols) as i64;
        let col = (i % cols) as i64;
        let x = x0 + col * dx;
        let y = y0 + row * dy;
        out.push(((x, y), (x + seg_len, y)));
    }
    out
}

fn lines_100() -> Vec<((i64, i64), (i64, i64))> {
    // 10 rows x 10 columns: x in 20000..380000, y in 20000..245000.
    plan_lines(LINES_100, 10, 20_000, 38_000, 18_000, 20_000, 25_000)
}

fn lines_500() -> Vec<((i64, i64), (i64, i64))> {
    // 20 rows x 25 columns: x in 10000..404000, y in 10000..276000.
    plan_lines(LINES_500, 25, 10_000, 16_000, 10_000, 10_000, 14_000)
}

/// Harness-written `scarpa.sensed/1` document with `lines` on layer "0",
/// A3 paper, residual 0, confidence 1 (declared harness fixture).
fn sensed_doc(name: &str, lines: &[((i64, i64), (i64, i64))]) -> String {
    let entities: Vec<Value> = lines
        .iter()
        .enumerate()
        .map(|(i, (a, b))| {
            json!({
                "sensed_id": format!("{}_{}", name, i + 1),
                "kind": "line",
                "layer": "0",
                "a_um": [a.0, a.1],
                "b_um": [b.0, b.1],
                "residual_um": 0.0,
                "confidence": 1.0
            })
        })
        .collect();
    let doc = json!({
        "schema": "scarpa.sensed/1",
        "source": { "kind": "synthetic", "name": name, "sha256": "" },
        "paper": {
            "width_um": 420000,
            "height_um": 297000,
            "calibration": "known",
            "note": "harness-declared A3 paper for perf budgets"
        },
        "entities": entities
    });
    serde_json::to_string_pretty(&doc).expect("serialize perf sensed fixture")
}

fn build_confirmed_plan(
    ctx: &mut ScenarioCtx,
    tag: &str,
    lines: &[((i64, i64), (i64, i64))],
) -> Result<usize, String> {
    let sensed_text = sensed_doc(tag, lines);
    let sensed_file = format!("{}.sensed.json", tag);
    ctx.write_text(&sensed_file, &sensed_text)?;
    let sensed = parse_sensed_str(&sensed_text)?;
    validate_sensed_doc(&sensed)?;
    let plan_scarpa = format!("{}.plan.scarpa", tag);
    let plan_json = format!("{}.plan.json", tag);
    let confirmed_scarpa = format!("{}.confirmed.scarpa", tag);
    let confirmed_json = format!("{}.confirmed.json", tag);

    ctx.run_cli_ok(Tool::Loop, &["import-sensed", &sensed_file, &plan_scarpa])?;
    let plan = export_plan_json(ctx, &plan_scarpa, &plan_json)?;
    read_scarpa_checked(ctx, &plan_scarpa)?;
    check_import_matches_sensed(&plan, &sensed)?;
    ensure(
        plan.entities.len() == lines.len()
            && plan.entities.iter().all(|e| e.state == "proposed"),
        format!(
            "{} imported plan should have {} proposed entities, got {}",
            tag,
            lines.len(),
            plan.entities.len()
        ),
    )?;

    ctx.run_cli_ok(
        Tool::Loop,
        &["accept", &plan_scarpa, "--all", &confirmed_scarpa],
    )?;
    let confirmed = export_plan_json(ctx, &confirmed_scarpa, &confirmed_json)?;
    read_scarpa_checked(ctx, &confirmed_scarpa)?;
    check_accept_only(&plan, &confirmed)?;
    let counts = confirmed.counts();
    ensure(
        confirmed.entities.len() == lines.len()
            && confirmed.entities.iter().all(|e| e.state == "confirmed")
            && counts.lines == lines.len() as i64
            && counts.confirmed == lines.len() as i64
            && counts.proposed == 0,
        format!(
            "{} confirmed plan counts mismatch: total={} confirmed={} proposed={} lines={} (expected {})",
            tag,
            counts.total,
            counts.confirmed,
            counts.proposed,
            counts.lines,
            lines.len()
        ),
    )?;
    Ok(confirmed.entities.len())
}

pub fn run(ctx: &mut ScenarioCtx) {
    let mut entities_100: usize = 0;
    let mut entities_500: usize = 0;
    let mut report_samples: [u64; 3] = [0; 3];
    let mut render_samples: [u64; 3] = [0; 3];

    // 1. Build 100-line confirmed binary plan via import-sensed + accept.
    ctx.run_step("perf.build_plan_100", |ctx| {
        entities_100 = build_confirmed_plan(ctx, "p100", &lines_100())?;
        ensure(
            entities_100 == LINES_100,
            format!("expected 100 entities, got {}", entities_100),
        )?;
        ctx.note(format!(
            "perf plan 100: {} confirmed lines via import-sensed/accept",
            entities_100
        ));
        Ok(())
    });

    // 2. Build 500-line confirmed binary plan via import-sensed + accept.
    ctx.run_step("perf.build_plan_500", |ctx| {
        entities_500 = build_confirmed_plan(ctx, "p500", &lines_500())?;
        ensure(
            entities_500 == LINES_500,
            format!("expected 500 entities, got {}", entities_500),
        )?;
        ctx.note(format!(
            "perf plan 500: {} confirmed lines via import-sensed/accept",
            entities_500
        ));
        Ok(())
    });

    // 3. Report on the 100-line plan: median of 3 process-wall samples.
    ctx.run_step("perf.report_100", |ctx| {
        for (i, sample) in report_samples.iter_mut().enumerate() {
            let out = ctx.run_cli_ok(Tool::Loop, &["report", "p100.confirmed.scarpa"])?;
            *sample = out.duration_ms;
            let rep = parse_report(&out.stdout)
                .map_err(|e| format!("report sample {}: {}", i + 1, e))?;
            validate_report_consistency(&rep)
                .map_err(|e| format!("report sample {}: {}", i + 1, e))?;
            ensure(
                rep.entities.total == LINES_100 as i64
                    && rep.entities.confirmed == LINES_100 as i64
                    && rep.entities.proposed == 0
                    && rep.entities.lines == LINES_100 as i64,
                format!(
                    "report sample {} counts mismatch: total={} confirmed={} proposed={} lines={} (expected {})",
                    i + 1,
                    rep.entities.total,
                    rep.entities.confirmed,
                    rep.entities.proposed,
                    rep.entities.lines,
                    LINES_100
                ),
            )?;
        }
        let median = median_of_three(report_samples);
        ctx.note(format!(
            "perf report-100 samples_ms={:?} median={} ms",
            report_samples, median
        ));
        Ok(())
    });

    // 4. Render the 500-line plan: median of 3 process-wall samples.
    ctx.run_step("perf.render_500", |ctx| {
        let outputs = ["p500.a.svg", "p500.b.svg", "p500.c.svg"];
        for (i, sample) in render_samples.iter_mut().enumerate() {
            let out = ctx.run_cli_ok(
                Tool::Loop,
                &["render", "p500.confirmed.scarpa", outputs[i]],
            )?;
            *sample = out.duration_ms;
            require_file(ctx, outputs[i])?;
        }
        let a = ctx.read_bytes(outputs[0])?;
        let b = ctx.read_bytes(outputs[1])?;
        let c = ctx.read_bytes(outputs[2])?;
        ensure(
            a == b && b == c,
            format!(
                "perf render samples are not byte-identical: {} / {} / {} bytes",
                a.len(),
                b.len(),
                c.len()
            ),
        )?;
        ensure(
            a.starts_with(b"<?xml") || a.windows(4).any(|w| w == b"<svg"),
            "perf render output lacks an SVG root",
        )?;
        let median = median_of_three(render_samples);
        ctx.note(format!(
            "perf render-500 samples_ms={:?} median={} ms",
            render_samples, median
        ));
        Ok(())
    });

    // 5. Publish metrics map + budget verdict. Timing never fails correctness:
    //    over-budget only sets within=false and emits a WARNING note.
    ctx.run_step("perf.metrics", |ctx| {
        let budget = PerfBudget::evaluate(
            median_of_three(report_samples),
            median_of_three(render_samples),
        );
        for (k, v) in budget.metrics(entities_100, entities_500) {
            ctx.set_metric(&k, v);
        }
        for note in budget.notes() {
            ctx.note(note);
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_of_three_is_middle_sorted_value() {
        assert_eq!(median_of_three([3, 1, 2]), 2);
        assert_eq!(median_of_three([15, 14, 16]), 15);
        assert_eq!(median_of_three([7, 7, 7]), 7);
        assert_eq!(median_of_three([u64::MAX, 0, 5]), 5);
    }

    #[test]
    fn budget_boundaries_are_inclusive_and_over_budget_flags_false() {
        let at = PerfBudget::evaluate(50, 100);
        assert!(at.within_report && at.within_render && at.within);
        assert!(at.notes().iter().all(|n| !n.contains("WARNING")));

        let report_over = PerfBudget::evaluate(51, 100);
        assert!(!report_over.within_report);
        assert!(report_over.within_render);
        assert!(!report_over.within);
        let notes = report_over.notes();
        assert!(notes.iter().any(|n| n.contains("WARNING") && n.contains("report_100_ms")));
        assert!(!notes.iter().any(|n| n.contains("render_500_ms") && n.contains("WARNING")));

        let render_over = PerfBudget::evaluate(50, 101);
        assert!(render_over.within_report);
        assert!(!render_over.within_render);
        assert!(!render_over.within);
        let notes = render_over.notes();
        assert!(notes.iter().any(|n| n.contains("WARNING") && n.contains("render_500_ms")));

        let both_over = PerfBudget::evaluate(51, 101);
        assert!(!both_over.within);
        assert_eq!(
            both_over
                .notes()
                .iter()
                .filter(|n| n.contains("WARNING"))
                .count(),
            2
        );
    }

    #[test]
    fn metrics_map_has_all_required_keys_and_deterministic_order() {
        let budget = PerfBudget::evaluate(15, 47);
        let metrics = budget.metrics(100, 500);
        let expected_keys = [
            "budget_render_ms",
            "budget_report_ms",
            "entities_100",
            "entities_500",
            "render_500_ms",
            "report_100_ms",
            "within",
            "within_render",
            "within_report",
        ];
        let keys: Vec<&str> = metrics.keys().map(|k| k.as_str()).collect();
        assert_eq!(keys, expected_keys.to_vec());
        assert_eq!(metrics["report_100_ms"], json!(15));
        assert_eq!(metrics["render_500_ms"], json!(47));
        assert_eq!(metrics["budget_report_ms"], json!(50));
        assert_eq!(metrics["budget_render_ms"], json!(100));
        assert_eq!(metrics["within_report"], json!(true));
        assert_eq!(metrics["within_render"], json!(true));
        assert_eq!(metrics["within"], json!(true));
        assert_eq!(metrics["entities_100"], json!(100));
        assert_eq!(metrics["entities_500"], json!(500));
        // Same inputs -> identical serialization regardless of insertion history.
        let a = serde_json::to_string(&budget.metrics(100, 500)).unwrap();
        let b = serde_json::to_string(&metrics).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn generated_plans_have_expected_counts_and_stay_inside_a3() {
        for (lines, count) in [(lines_100(), LINES_100), (lines_500(), LINES_500)] {
            assert_eq!(lines.len(), count);
            let mut seen = std::collections::BTreeSet::new();
            for (a, b) in &lines {
                assert!(a.0 >= 0 && a.0 < 420_000 && a.1 >= 0 && a.1 < 297_000, "{:?}", a);
                assert!(b.0 > a.0 && b.0 <= 420_000 && b.1 >= 0 && b.1 < 297_000, "{:?}", b);
                assert!(seen.insert((*a, *b)), "duplicate line {:?}-{:?}", a, b);
            }
            let doc = parse_sensed_str(&sensed_doc("t", &lines)).unwrap();
            validate_sensed_doc(&doc).unwrap();
            assert_eq!(doc.entities.len(), count);
        }
    }
}
