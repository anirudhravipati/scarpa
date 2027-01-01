//! Bridge append-only JSONL audit (`.scarpa-bridge/audit.jsonl` or `--audit PATH`).
//!
//! Records intents processed, agent turns, proposal decisions (id/approver), ASR/TTS
//! errors and relay transitions. Audio bytes are never written. Transcript text
//! (prompts, replies, raw/cleaned speech) is written only when `--audit-transcripts` is
//! enabled; otherwise only character counts are recorded.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::error::{codes, BridgeError, BridgeResult};

pub const AUDIT_SCHEMA: &str = "scarpa.bridge.audit/1";

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// UTC timestamp `YYYY-MM-DDTHH:MM:SSZ`.
pub fn now_iso8601() -> String {
    let secs = now_unix();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!(
        "{year:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

pub struct BridgeAudit {
    path: PathBuf,
    seq: u64,
    include_transcripts: bool,
}

impl BridgeAudit {
    /// Open (or prepare) the audit file, continuing the line sequence after existing records.
    /// The file itself is created lazily on the first write.
    pub fn open(path: &Path, include_transcripts: bool) -> BridgeResult<Self> {
        let mut seq = 0u64;
        if path.exists() {
            if path.is_dir() {
                return Err(BridgeError::new(
                    codes::IO,
                    format!("audit path '{}' is a directory", path.display()),
                )
                .with_subject(path.display().to_string()));
            }
            let text = fs::read_to_string(path).map_err(|e| {
                BridgeError::new(
                    codes::IO,
                    format!("cannot read audit log '{}': {e}", path.display()),
                )
                .with_subject(path.display().to_string())
            })?;
            for line in text.lines() {
                if let Ok(v) = serde_json::from_str::<Value>(line) {
                    if let Some(s) = v.get("seq").and_then(Value::as_u64) {
                        if s > seq {
                            seq = s;
                        }
                    }
                }
            }
        }
        Ok(BridgeAudit {
            path: path.to_path_buf(),
            seq,
            include_transcripts,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn include_transcripts(&self) -> bool {
        self.include_transcripts
    }

    /// Append one audit record. `fields` is merged into the top-level JSON object (an `event`
    /// key inside fields is overwritten by the `event` argument).
    pub fn log(&mut self, event: &str, fields: Map<String, Value>) -> BridgeResult<()> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    BridgeError::new(
                        codes::IO,
                        format!(
                            "cannot create audit directory '{}': {e}",
                            parent.display()
                        ),
                    )
                    .with_subject(self.path.display().to_string())
                })?;
            }
        }
        self.seq = self.seq.saturating_add(1);
        let mut obj = fields;
        obj.insert("schema".into(), json!(AUDIT_SCHEMA));
        obj.insert("ts".into(), json!(now_iso8601()));
        obj.insert("seq".into(), json!(self.seq));
        obj.insert("event".into(), json!(event));
        let line = serde_json::to_string(&Value::Object(obj))
            .map_err(|e| BridgeError::new(codes::IO, format!("cannot encode audit record: {e}")))?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| {
                BridgeError::new(
                    codes::IO,
                    format!("cannot open audit log '{}': {e}", self.path.display()),
                )
                .with_subject(self.path.display().to_string())
            })?;
        file.write_all(line.as_bytes())
            .and_then(|_| file.write_all(b"\n"))
            .and_then(|_| file.flush())
            .map_err(|e| {
                BridgeError::new(
                    codes::IO,
                    format!("cannot write audit log '{}': {e}", self.path.display()),
                )
                .with_subject(self.path.display().to_string())
            })?;
        Ok(())
    }

    /// Convenience: log with a JSON object literal body.
    pub fn log_json(&mut self, event: &str, fields: Value) -> BridgeResult<()> {
        let map = fields.as_object().cloned().unwrap_or_default();
        self.log(event, map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_lines_and_continues_seq_after_reopen() {
        let dir = std::env::temp_dir().join(format!(
            "scarpa-bridge-audit-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let path = dir.join(".scarpa-bridge").join("audit.jsonl");
        let mut a = BridgeAudit::open(&path, false).unwrap();
        a.log("intent", Map::new()).unwrap();
        let mut b = BridgeAudit::open(&path, false).unwrap();
        b.log("agent_turn", Map::new()).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["schema"], AUDIT_SCHEMA);
        assert_eq!(lines[0]["seq"], 1);
        assert_eq!(lines[1]["seq"], 2);
        assert_eq!(lines[1]["event"], "agent_turn");
        assert!(lines[0]["ts"].as_str().unwrap().ends_with('Z'));
        let _ = fs::remove_dir_all(&dir);
    }
}
