//! Append-only JSONL audit log.
//!
//! Every tool call, preview, proposal, auto-commit, script execution and proposal decision is
//! recorded with `session`, `seq`, `actor`, `tool`/command name, `args`, optional preview,
//! `proposal_id` and timestamp. The default location is
//! `<workspace>/.scarpa-agent/audit.jsonl` (or `--audit PATH`). The log is only ever appended to.

use crate::error::{codes, AgentError, AgentResult};
use crate::util::rfc3339_now;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const AUDIT_SCHEMA: &str = "scarpa.agent.audit/1";

/// One line of the audit log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditRecord {
    pub schema: String,
    pub ts: String,
    pub session: String,
    pub seq: u64,
    pub actor: String,
    pub event: String,
    pub tool: String,
    pub args: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<AgentError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approver: Option<String>,
}

/// Fields supplied by a caller before the log fills in schema/ts/seq.
#[derive(Debug, Clone)]
pub struct AuditDraft {
    pub session: String,
    pub actor: String,
    pub event: String,
    pub tool: String,
    pub args: Value,
    pub preview: Option<Value>,
    pub proposal_id: Option<String>,
    pub script: Option<String>,
    pub ok: Option<bool>,
    pub error: Option<AgentError>,
    pub detail: Option<Value>,
    pub approver: Option<String>,
}

impl AuditDraft {
    pub fn new(session: &str, actor: &str, event: &str) -> Self {
        AuditDraft {
            session: session.to_string(),
            actor: actor.to_string(),
            event: event.to_string(),
            tool: String::new(),
            args: Value::Null,
            preview: None,
            proposal_id: None,
            script: None,
            ok: None,
            error: None,
            detail: None,
            approver: None,
        }
    }

    pub fn tool(mut self, tool: &str) -> Self {
        self.tool = tool.to_string();
        self
    }

    pub fn args(mut self, args: Value) -> Self {
        self.args = args;
        self
    }

    pub fn preview(mut self, preview: Value) -> Self {
        self.preview = Some(preview);
        self
    }

    pub fn proposal_id(mut self, id: &str) -> Self {
        self.proposal_id = Some(id.to_string());
        self
    }

    pub fn script(mut self, script: &str) -> Self {
        self.script = Some(script.to_string());
        self
    }

    pub fn ok(mut self, ok: bool) -> Self {
        self.ok = Some(ok);
        self
    }

    pub fn error(mut self, error: &AgentError) -> Self {
        self.error = Some(error.clone());
        self
    }

    pub fn detail(mut self, detail: Value) -> Self {
        self.detail = Some(detail);
        self
    }

    pub fn approver(mut self, approver: &str) -> Self {
        self.approver = Some(approver.to_string());
        self
    }
}

struct AuditInner {
    path: PathBuf,
    next_seq: HashMap<String, u64>,
}

/// Cloneable handle to an append-only audit log. Cheap to share with tool/script closures.
#[derive(Clone)]
pub struct AuditLog {
    inner: Arc<Mutex<AuditInner>>,
}

impl std::fmt::Debug for AuditLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuditLog").field("path", &self.path()).finish()
    }
}

impl AuditLog {
    /// Open (or prepare) the audit log at `path`, scanning existing records so `seq` continues
    /// per session after any records already present.
    pub fn open(path: &Path) -> AgentResult<AuditLog> {
        let mut next_seq = HashMap::new();
        if path.exists() {
            if path.is_dir() {
                return Err(AgentError::new(
                    codes::IO,
                    format!("audit path '{}' is a directory", path.display()),
                ));
            }
            let text = fs::read_to_string(path).map_err(|e| {
                AgentError::new(
                    codes::IO,
                    format!("cannot read audit log '{}': {e}", path.display()),
                )
            })?;
            for line in text.lines() {
                if line.trim().is_empty() {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<Value>(line) {
                    let session = v.get("session").and_then(Value::as_str).unwrap_or("");
                    let seq = v.get("seq").and_then(Value::as_u64).unwrap_or(0);
                    let entry = next_seq.entry(session.to_string()).or_insert(1);
                    if seq >= *entry {
                        *entry = seq + 1;
                    }
                }
            }
        }
        Ok(AuditLog {
            inner: Arc::new(Mutex::new(AuditInner {
                path: path.to_path_buf(),
                next_seq,
            })),
        })
    }

    pub fn path(&self) -> PathBuf {
        self.inner.lock().expect("audit lock").path.clone()
    }

    /// Append one record. Fails typed if the file cannot be written; callers surface the error.
    pub fn log(&self, draft: AuditDraft) -> AgentResult<AuditRecord> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| AgentError::new(codes::IO, "audit log lock poisoned"))?;
        let seq = *inner
            .next_seq
            .entry(draft.session.clone())
            .or_insert(1);
        *inner.next_seq.get_mut(&draft.session).expect("inserted") = seq + 1;
        let record = AuditRecord {
            schema: AUDIT_SCHEMA.to_string(),
            ts: rfc3339_now(),
            session: draft.session,
            seq,
            actor: draft.actor,
            event: draft.event,
            tool: draft.tool,
            args: draft.args,
            preview: draft.preview,
            proposal_id: draft.proposal_id,
            script: draft.script,
            ok: draft.ok,
            error: draft.error,
            detail: draft.detail,
            approver: draft.approver,
        };
        if let Some(parent) = inner.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    AgentError::new(
                        codes::IO,
                        format!("cannot create audit directory '{}': {e}", parent.display()),
                    )
                })?;
            }
        }
        let line = serde_json::to_string(&record)
            .map_err(|e| AgentError::new(codes::IO, format!("cannot encode audit record: {e}")))?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&inner.path)
            .map_err(|e| {
                AgentError::new(
                    codes::IO,
                    format!("cannot open audit log '{}': {e}", inner.path.display()),
                )
            })?;
        file.write_all(line.as_bytes())
            .and_then(|_| file.write_all(b"\n"))
            .and_then(|_| file.flush())
            .map_err(|e| {
                AgentError::new(
                    codes::IO,
                    format!("cannot append to audit log '{}': {e}", inner.path.display()),
                )
            })?;
        Ok(record)
    }
}

/// Read every valid JSONL record from an audit file (for tests, UI and `proposals` tooling).
pub fn read_audit_records(path: &Path) -> AgentResult<Vec<Value>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path).map_err(|e| {
        AgentError::new(
            codes::IO,
            format!("cannot read audit log '{}': {e}", path.display()),
        )
    })?;
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let v: Value = serde_json::from_str(line).map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("audit log '{}' line {} is not JSON: {e}", path.display(), i + 1),
            )
        })?;
        out.push(v);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_and_continues_sequence_per_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".scarpa-agent").join("audit.jsonl");
        let log = AuditLog::open(&path).unwrap();
        let r1 = log
            .log(
                AuditDraft::new("s1", "agent:drafter", "tool_call")
                    .tool("report")
                    .args(serde_json::json!({}))
                    .ok(true),
            )
            .unwrap();
        let r2 = log
            .log(AuditDraft::new("s1", "agent:drafter", "preview").tool("drawing.line.create"))
            .unwrap();
        let r3 = log
            .log(AuditDraft::new("s2", "agent:checker", "tool_call").tool("report"))
            .unwrap();
        assert_eq!((r1.seq, r2.seq, r3.seq), (1, 2, 1));
        assert_eq!(r1.schema, AUDIT_SCHEMA);

        // A fresh handle continues the same session sequence (append-only across processes).
        let log2 = AuditLog::open(&path).unwrap();
        let r4 = log2
            .log(AuditDraft::new("s1", "agent:drafter", "proposal").tool("proposals"))
            .unwrap();
        assert_eq!(r4.seq, 3);
        let records = read_audit_records(&path).unwrap();
        assert_eq!(records.len(), 4);
        assert_eq!(records[0]["session"], "s1");
        assert_eq!(records[0]["seq"], 1);
        assert_eq!(records[0]["actor"], "agent:drafter");
        assert_eq!(records[0]["tool"], "report");
        assert_eq!(records[0]["args"], serde_json::json!({}));
        assert_eq!(records[1]["seq"], 2);
        assert!(records[1]["args"].is_null());
    }
}
