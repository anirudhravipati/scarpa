//! `scarpa.eval/1` report schema and totals.
//!
//! The report is deterministic in structure and ordering: fixed field order,
//! scenario order = registration order, step order = execution order, no
//! timestamps, hostnames or random ids. `duration_ms` is measured wall time.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const SCHEMA: &str = "scarpa.eval/1";

/// Generous per-scenario sanity ceiling, reported only (never a flaky timing
/// gate). Team-process target: all v0 scenarios warm < 30 s total.
pub const SANITY_CEILING_MS: u64 = 30_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepResult {
    pub name: String,
    pub duration_ms: u64,
    pub ok: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub name: String,
    pub ok: bool,
    pub duration_ms: u64,
    pub steps: Vec<StepResult>,
    pub failures: Vec<String>,
    /// Deterministic per-scenario metrics map (`BTreeMap` keeps JSON key order
    /// stable: sorted by key). Empty for scenarios that report no metrics; the
    /// `perf_budgets` scenario records timing/budget measurements here
    /// (wall-clock values differ between runs; structure/keys do not).
    #[serde(default)]
    pub metrics: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub scenarios: usize,
    pub passed: usize,
    pub failed: usize,
    pub steps: usize,
    pub duration_ms: u64,
    pub sanity_ceiling_ms: u64,
    pub within_sanity_ceiling: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalReport {
    pub schema: String,
    pub ok: bool,
    pub scenarios: Vec<ScenarioResult>,
    pub totals: Totals,
}

impl Totals {
    pub fn from_scenarios(scenarios: &[ScenarioResult]) -> Totals {
        let passed = scenarios.iter().filter(|s| s.ok).count();
        let failed = scenarios.len() - passed;
        let steps = scenarios.iter().map(|s| s.steps.len()).sum();
        let duration_ms = scenarios.iter().map(|s| s.duration_ms).sum();
        let within_sanity_ceiling = scenarios
            .iter()
            .all(|s| s.duration_ms <= SANITY_CEILING_MS);
        Totals {
            scenarios: scenarios.len(),
            passed,
            failed,
            steps,
            duration_ms,
            sanity_ceiling_ms: SANITY_CEILING_MS,
            within_sanity_ceiling,
        }
    }
}

impl EvalReport {
    pub fn new(scenarios: Vec<ScenarioResult>) -> EvalReport {
        let ok = scenarios.iter().all(|s| s.ok);
        let totals = Totals::from_scenarios(&scenarios);
        EvalReport {
            schema: SCHEMA.to_string(),
            ok,
            scenarios,
            totals,
        }
    }

    pub fn to_deterministic_json(&self) -> Result<String, String> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| format!("cannot serialize eval report: {}", e))?;
        text.push('\n');
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn sample() -> EvalReport {
        let mut metrics = BTreeMap::new();
        metrics.insert("render_500_ms".to_string(), serde_json::json!(47));
        metrics.insert("within_render".to_string(), serde_json::json!(true));
        EvalReport::new(vec![
            ScenarioResult {
                name: "alpha".into(),
                ok: true,
                duration_ms: 120,
                steps: vec![
                    StepResult {
                        name: "step.one".into(),
                        duration_ms: 100,
                        ok: true,
                    },
                    StepResult {
                        name: "step.two".into(),
                        duration_ms: 20,
                        ok: true,
                    },
                ],
                failures: vec![],
                metrics,
            },
            ScenarioResult {
                name: "beta".into(),
                ok: false,
                duration_ms: 5,
                steps: vec![StepResult {
                    name: "step.one".into(),
                    duration_ms: 5,
                    ok: false,
                }],
                failures: vec!["step.one: boom".into()],
                metrics: BTreeMap::new(),
            },
        ])
    }

    #[test]
    fn schema_keys_and_totals_are_stable() {
        let r = sample();
        assert_eq!(r.schema, "scarpa.eval/1");
        assert!(!r.ok);
        assert_eq!(r.totals.scenarios, 2);
        assert_eq!(r.totals.passed, 1);
        assert_eq!(r.totals.failed, 1);
        assert_eq!(r.totals.steps, 3);
        assert_eq!(r.totals.duration_ms, 125);
        assert_eq!(r.totals.sanity_ceiling_ms, SANITY_CEILING_MS);
        assert!(r.totals.within_sanity_ceiling);

        let text = r.to_deterministic_json().unwrap();
        assert!(text.ends_with("\n"));
        let v: Value = serde_json::from_str(&text).unwrap();
        let mut top: Vec<&str> = v.as_object().unwrap().keys().map(|s| s.as_str()).collect();
        top.sort_unstable();
        assert_eq!(top, vec!["ok", "scenarios", "schema", "totals"]);
        let sc = &v["scenarios"][0];
        let mut keys: Vec<&str> = sc.as_object().unwrap().keys().map(|s| s.as_str()).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec!["duration_ms", "failures", "metrics", "name", "ok", "steps"]
        );
        // Metrics map is deterministic: BTreeMap serialises keys in sorted order.
        assert_eq!(
            sc["metrics"],
            serde_json::json!({"render_500_ms": 47, "within_render": true})
        );
        let metrics_text = sc["metrics"].to_string();
        let irender = metrics_text.find("render_500_ms").unwrap();
        let iwithin = metrics_text.find("within_render").unwrap();
        assert!(irender < iwithin);
        // Empty metrics map is present for scenarios without metrics.
        assert_eq!(v["scenarios"][1]["metrics"], serde_json::json!({}));
        let step = &sc["steps"][0];
        let mut keys: Vec<&str> = step.as_object().unwrap().keys().map(|s| s.as_str()).collect();
        keys.sort_unstable();
        assert_eq!(keys, vec!["duration_ms", "name", "ok"]);
        // Serialized field order follows the declared struct order.
        let ischema = text.find("\"schema\"").unwrap();
        let iok = text.find("\"ok\"").unwrap();
        let iscen = text.find("\"scenarios\"").unwrap();
        let itot = text.find("\"totals\"").unwrap();
        assert!(ischema < iok && iok < iscen && iscen < itot);
    }

    #[test]
    fn report_roundtrips_and_is_reproducible() {
        let r = sample();
        let a = r.to_deterministic_json().unwrap();
        let b = r.to_deterministic_json().unwrap();
        assert_eq!(a, b);
        let back: EvalReport = serde_json::from_str(&a).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn metrics_key_order_is_sorted_regardless_of_insertion_order() {
        let mut m1 = BTreeMap::new();
        m1.insert("zeta".to_string(), serde_json::json!(1));
        m1.insert("alpha".to_string(), serde_json::json!(2));
        m1.insert("mid".to_string(), serde_json::json!(true));
        let mut m2 = BTreeMap::new();
        m2.insert("mid".to_string(), serde_json::json!(true));
        m2.insert("alpha".to_string(), serde_json::json!(2));
        m2.insert("zeta".to_string(), serde_json::json!(1));
        let mk = |metrics: BTreeMap<String, Value>| {
            EvalReport::new(vec![ScenarioResult {
                name: "m".into(),
                ok: true,
                duration_ms: 1,
                steps: vec![],
                failures: vec![],
                metrics,
            }])
        };
        let a = mk(m1).to_deterministic_json().unwrap();
        let b = mk(m2).to_deterministic_json().unwrap();
        assert_eq!(a, b);
        let ia = a.find("\"alpha\"").unwrap();
        let im = a.find("\"mid\"").unwrap();
        let iz = a.find("\"zeta\"").unwrap();
        assert!(ia < im && im < iz);
    }

    #[test]
    fn overhead_ceiling_is_reported_not_gating() {
        let r = EvalReport::new(vec![ScenarioResult {
            name: "slow".into(),
            ok: true,
            duration_ms: SANITY_CEILING_MS + 1,
            steps: vec![],
            failures: vec![],
            metrics: BTreeMap::new(),
        }]);
        assert!(r.ok);
        assert!(!r.totals.within_sanity_ceiling);
    }
}
