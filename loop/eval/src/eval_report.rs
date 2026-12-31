//! `scarpa.eval/1` report schema and totals.
//!
//! The report is deterministic in structure and ordering: fixed field order,
//! scenario order = registration order, step order = execution order, no
//! timestamps, hostnames or random ids. `duration_ms` is measured wall time.

use serde::{Deserialize, Serialize};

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
        assert_eq!(keys, vec!["duration_ms", "failures", "name", "ok", "steps"]);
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
    fn overhead_ceiling_is_reported_not_gating() {
        let r = EvalReport::new(vec![ScenarioResult {
            name: "slow".into(),
            ok: true,
            duration_ms: SANITY_CEILING_MS + 1,
            steps: vec![],
            failures: vec![],
        }]);
        assert!(r.ok);
        assert!(!r.totals.within_sanity_ceiling);
    }
}
