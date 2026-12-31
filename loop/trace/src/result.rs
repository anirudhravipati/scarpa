//! Result document (`scarpa.trace.result/1`).

use serde::Serialize;
use serde_json::Value;

use crate::stats::Statistics;

pub const RESULT_SCHEMA: &str = "scarpa.trace.result/1";

/// A Scarpa command ready to be committed through `scarpa-loop exec`.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Command {
    pub name: String,
    pub version: u32,
    pub args: Value,
}

/// `DIR/result.json`.
#[derive(Clone, Debug, Serialize)]
pub struct TraceResult {
    pub schema: &'static str,
    pub op: &'static str,
    pub ok: bool,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<Command>,
    pub statistics: Statistics,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay: Option<String>,
    pub notes: Vec<String>,
}

impl TraceResult {
    /// Deterministic pretty JSON with a trailing newline. Never panics: if serialisation
    /// somehow fails, a typed `ok:false` document describing the serialisation error is
    /// emitted instead.
    pub fn to_json_bytes(&self) -> Vec<u8> {
        let mut s = match serde_json::to_string_pretty(self) {
            Ok(s) => s,
            Err(e) => {
                let fallback = serde_json::json!({
                    "schema": RESULT_SCHEMA,
                    "op": self.op,
                    "ok": false,
                    "model": self.model,
                    "reason": "serialisation_error",
                    "statistics": Statistics::zero(0),
                    "notes": [format!("result serialisation failed: {e}")],
                });
                serde_json::to_string_pretty(&fallback).unwrap_or_else(|_| "{}".to_string())
            }
        };
        s.push('\n');
        s.into_bytes()
    }

    /// CLI exit code for a produced result: 0 when the operation succeeded and, for
    /// `check`, the curve is within tolerance; 1 otherwise.
    pub fn exit_code(&self) -> i32 {
        let pass = self.ok && (self.op != "check" || self.statistics.within_tolerance);
        if pass {
            0
        } else {
            1
        }
    }
}
