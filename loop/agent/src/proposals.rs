//! Proposals — the approval loop between an agent and the architect.
//!
//! Under the default `commit: "confirm"` policy the agent never writes the plan file: every
//! mutating action becomes a `Proposal` record with the commands, the zero-side-effect preview,
//! the plan's base SHA-256 and state `pending`. A human accepts (the batch executes through
//! `scarpa-loop exec-batch` with actor `agent:<id>` and is moved over the plan atomically, with
//! approver provenance recorded in the proposal and the audit log) or rejects (discarded).
//!
//! `commit: "never"` agents cannot create proposals. `commit: "auto"` executes directly only
//! commands matching `commit_command_allow`; destructive commands are refused at spec load.

use crate::audit::{AuditDraft, AuditLog};
use crate::error::{codes, AgentError, AgentResult};
use crate::loop_cli::{Actor, BatchCommand, LoopCli};
use crate::util::{rfc3339_now, sha256_file, unique_suffix, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const PROPOSALS_SCHEMA: &str = "scarpa.agent.proposals/1";

/// The default per-workspace agent state directory: `<workspace>/.scarpa-agent`.
pub fn agent_state_dir(workspace: &Path) -> PathBuf {
    workspace.join(".scarpa-agent")
}

/// Default append-only audit log: `<workspace>/.scarpa-agent/audit.jsonl`.
pub fn default_audit_path(workspace: &Path) -> PathBuf {
    agent_state_dir(workspace).join("audit.jsonl")
}

/// Default proposal store: `<workspace>/.scarpa-agent/proposals.json`.
pub fn default_proposals_path(workspace: &Path) -> PathBuf {
    agent_state_dir(workspace).join("proposals.json")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProposalState {
    Pending,
    Accepted,
    Rejected,
}

impl ProposalState {
    pub fn as_str(self) -> &'static str {
        match self {
            ProposalState::Pending => "pending",
            ProposalState::Accepted => "accepted",
            ProposalState::Rejected => "rejected",
        }
    }
}

/// One command queued in a proposal (actor/mode are attached by the gate when executed).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposedCommand {
    pub name: String,
    pub version: u32,
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Acceptance {
    pub approver: String,
    pub accepted_at: String,
    pub before_sha256: String,
    pub after_sha256: String,
    pub affected_ids: Vec<String>,
    pub register: String,
    /// The full `scarpa.command.batch.result/1` returned by the commit.
    pub result: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rejection {
    pub rejected_at: String,
    pub approver: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The `Proposal` record. Fields required by the SDK contract come first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub id: String,
    pub agent_id: String,
    pub session: String,
    pub seq: u64,
    pub created_at: String,
    /// Human-readable actor label: `agent:<id>` or `script:<name>`.
    pub actor: String,
    /// Envelope actor kind (`agent` or `script`) used when the batch executes.
    pub actor_kind: String,
    /// Canonical plan path at creation; `accept` uses it unless `--plan` overrides.
    pub plan: String,
    /// Where the proposal came from: `command` (single command tool), `tool`, or `script`.
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    pub commands: Vec<ProposedCommand>,
    /// Zero-side-effect preview: `{ok, result, change, affected_ids, register}` plus hashes.
    pub preview: Value,
    pub base_sha256: String,
    pub state: ProposalState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepted: Option<Acceptance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rejected: Option<Rejection>,
}

/// Compact proposal summary returned to models/scripts and printed by the CLI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposalSummary {
    pub id: String,
    pub agent_id: String,
    pub session: String,
    pub seq: u64,
    pub state: ProposalState,
    pub actor: String,
    pub created_at: String,
    pub command_count: usize,
    pub commands: Vec<String>,
    pub affected_ids: Vec<String>,
    pub register: String,
    pub base_sha256: String,
    pub source: String,
}

impl Proposal {
    pub fn summary(&self) -> ProposalSummary {
        let affected = self
            .preview
            .get("affected_ids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let register = self
            .preview
            .get("register")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        ProposalSummary {
            id: self.id.clone(),
            agent_id: self.agent_id.clone(),
            session: self.session.clone(),
            seq: self.seq,
            state: self.state,
            actor: self.actor.clone(),
            created_at: self.created_at.clone(),
            command_count: self.commands.len(),
            commands: self.commands.iter().map(|c| c.name.clone()).collect(),
            affected_ids: affected,
            register,
            base_sha256: self.base_sha256.clone(),
            source: self.source.clone(),
        }
    }

    /// Build the batch commands for execution.
    pub fn batch_commands(&self) -> Vec<BatchCommand> {
        self.commands
            .iter()
            .map(|c| BatchCommand {
                name: c.name.clone(),
                version: c.version,
                args: c.args.clone(),
            })
            .collect()
    }

    /// The envelope actor for this proposal (`{kind: agent|script, id: <token>}`).
    pub fn envelope_actor(&self) -> Actor {
        Actor {
            kind: self.actor_kind.clone(),
            id: self.agent_id.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProposalsFile {
    schema: String,
    next_seq: u64,
    proposals: Vec<Proposal>,
}

struct StoreInner {
    path: PathBuf,
    next_seq: u64,
    proposals: Vec<Proposal>,
}

/// Cloneable handle to the proposal store (a JSON file rewritten atomically on every change).
#[derive(Clone)]
pub struct ProposalStore {
    inner: Arc<Mutex<StoreInner>>,
}

impl std::fmt::Debug for ProposalStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProposalStore")
            .field("path", &self.path())
            .finish()
    }
}

/// Result of accepting a proposal.
#[derive(Debug, Clone)]
pub struct AcceptOutcome {
    pub proposal: Proposal,
    pub plan_path: PathBuf,
    pub batch_result: Value,
    pub before_sha256: String,
    pub after_sha256: String,
}

impl ProposalStore {
    /// Open the store at `path` (a missing file is an empty store).
    pub fn open(path: &Path) -> AgentResult<ProposalStore> {
        let (next_seq, proposals) = if path.exists() {
            let text = fs::read_to_string(path).map_err(|e| {
                AgentError::new(
                    codes::IO,
                    format!("cannot read proposal store '{}': {e}", path.display()),
                )
            })?;
            let file: ProposalsFile = serde_json::from_str(&text).map_err(|e| {
                AgentError::new(
                    codes::IO,
                    format!("proposal store '{}' is malformed: {e}", path.display()),
                )
            })?;
            if file.schema != PROPOSALS_SCHEMA {
                return Err(AgentError::new(
                    codes::IO,
                    format!(
                        "proposal store '{}' has schema {:?}, expected {PROPOSALS_SCHEMA:?}",
                        path.display(),
                        file.schema
                    ),
                ));
            }
            let max_seq = file.proposals.iter().map(|p| p.seq).max().unwrap_or(0);
            (file.next_seq.max(max_seq + 1).max(1), file.proposals)
        } else {
            (1, Vec::new())
        };
        Ok(ProposalStore {
            inner: Arc::new(Mutex::new(StoreInner {
                path: path.to_path_buf(),
                next_seq,
                proposals,
            })),
        })
    }

    pub fn path(&self) -> PathBuf {
        self.inner.lock().expect("store lock").path.clone()
    }

    fn lock(&self) -> AgentResult<std::sync::MutexGuard<'_, StoreInner>> {
        self.inner
            .lock()
            .map_err(|_| AgentError::new(codes::IO, "proposal store lock poisoned"))
    }

    /// The sequence number the next created proposal will receive.
    pub fn peek_next_seq(&self) -> AgentResult<u64> {
        Ok(self.lock()?.next_seq)
    }

    /// The deterministic proposal id for a session/sequence pair.
    pub fn proposal_id(session: &str, seq: u64) -> String {
        format!("p-{session}-{seq}")
    }

    fn save_locked(inner: &StoreInner) -> AgentResult<()> {
        let file = ProposalsFile {
            schema: PROPOSALS_SCHEMA.to_string(),
            next_seq: inner.next_seq,
            proposals: inner.proposals.clone(),
        };
        let mut bytes = serde_json::to_vec_pretty(&file)
            .map_err(|e| AgentError::new(codes::IO, format!("cannot encode proposals: {e}")))?;
        bytes.push(b'\n');
        write_atomic(&inner.path, &bytes)
    }

    /// Persist a new pending proposal (its `seq` must be the store's next sequence).
    pub fn add(&self, proposal: Proposal) -> AgentResult<Proposal> {
        let mut inner = self.lock()?;
        if inner.proposals.iter().any(|p| p.id == proposal.id) {
            return Err(AgentError::new(
                codes::PROPOSAL_STATE,
                format!("proposal '{}' already exists", proposal.id),
            ));
        }
        if proposal.seq != inner.next_seq {
            return Err(AgentError::new(
                codes::PROPOSAL_STATE,
                format!(
                    "proposal '{}' has seq {} but the store expects {}",
                    proposal.id, proposal.seq, inner.next_seq
                ),
            ));
        }
        inner.next_seq = proposal.seq + 1;
        inner.proposals.push(proposal.clone());
        Self::save_locked(&inner)?;
        Ok(proposal)
    }

    pub fn list(&self) -> AgentResult<Vec<Proposal>> {
        Ok(self.lock()?.proposals.clone())
    }

    pub fn get(&self, id: &str) -> AgentResult<Option<Proposal>> {
        Ok(self
            .lock()?
            .proposals
            .iter()
            .find(|p| p.id == id)
            .cloned())
    }

    fn require_pending<'a>(
        proposals: &'a mut [Proposal],
        id: &str,
        action: &str,
    ) -> AgentResult<&'a mut Proposal> {
        let proposal = proposals
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| {
                AgentError::new(
                    codes::PROPOSAL_NOT_FOUND,
                    format!("unknown proposal '{id}'"),
                )
            })?;
        if proposal.state != ProposalState::Pending {
            return Err(AgentError::new(
                codes::PROPOSAL_STATE,
                format!(
                    "proposal '{id}' is {}; only a pending proposal can be {action}",
                    proposal.state.as_str()
                ),
            ));
        }
        Ok(proposal)
    }

    /// Accept a pending proposal: verify the base hash, execute the command batch with actor
    /// `agent:<id>` (or `script:<name>`) through `scarpa-loop exec-batch`, replace the plan
    /// atomically, mark the proposal accepted with approver provenance and append the audit log.
    ///
    /// Any failure leaves the plan file, the proposal state and its store untouched.
    pub fn accept(
        &self,
        id: &str,
        plan_override: Option<&Path>,
        approver: &str,
        loop_cli: &LoopCli,
        audit: &AuditLog,
    ) -> AgentResult<AcceptOutcome> {
        let proposal = self
            .get(id)?
            .ok_or_else(|| AgentError::new(codes::PROPOSAL_NOT_FOUND, format!("unknown proposal '{id}'")))?;
        if proposal.state != ProposalState::Pending {
            return Err(AgentError::new(
                codes::PROPOSAL_STATE,
                format!(
                    "proposal '{id}' is {}; only a pending proposal can be accepted",
                    proposal.state.as_str()
                ),
            ));
        }
        let plan_path = plan_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(&proposal.plan));
        let plan_abs = crate::util::normalize_path(&fs::canonicalize(&plan_path).map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("cannot open plan '{}': {e}", plan_path.display()),
            )
        })?);
        let workspace = plan_abs
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let current_sha = sha256_file(&plan_abs)?;
        if current_sha != proposal.base_sha256 {
            let e = AgentError::new(
                codes::STALE_BASE,
                format!(
                    "stale base: plan '{}' changed since proposal '{id}' was created (expected {}, found {}); nothing was written",
                    plan_abs.display(),
                    proposal.base_sha256,
                    current_sha
                ),
            );
            let _ = audit.log(
                AuditDraft::new(&proposal.session, &proposal.actor, "proposal_accept_failed")
                    .tool("proposals.accept")
                    .args(json!({ "proposal_id": id, "approver": approver }))
                    .proposal_id(id)
                    .approver(approver)
                    .ok(false)
                    .error(&e)
                    .detail(json!({ "plan": plan_abs.display().to_string(), "base_sha256": proposal.base_sha256, "current_sha256": current_sha })),
            );
            return Err(e);
        }

        let actor = proposal.envelope_actor();
        let cmds = proposal.batch_commands();
        let file_name = plan_abs
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "plan.scarpa".to_string());
        let tmp_out = workspace.join(format!(".{file_name}.agent-accept-{}.tmp", unique_suffix()));

        let result = match loop_cli.exec_batch_commit(
            &workspace,
            &plan_abs,
            &tmp_out,
            &cmds,
            &actor,
            Some(&proposal.base_sha256),
        ) {
            Ok(r) => r,
            Err(e) => {
                let _ = fs::remove_file(&tmp_out);
                let _ = audit.log(
                    AuditDraft::new(&proposal.session, &proposal.actor, "proposal_accept_failed")
                        .tool("proposals.accept")
                        .args(json!({ "proposal_id": id, "approver": approver }))
                        .proposal_id(id)
                        .approver(approver)
                        .ok(false)
                        .error(&e),
                );
                return Err(e);
            }
        };
        if result.get("ok").and_then(Value::as_bool) != Some(true) {
            let _ = fs::remove_file(&tmp_out);
            return Err(AgentError::new(
                codes::LOOP_FAILED,
                "scarpa-loop exec-batch did not report ok:true; plan untouched",
            ));
        }
        // Atomic replace: the committed output is moved over the plan in the same directory.
        loop_cli.replace_plan_with(&plan_abs, &tmp_out)?;
        let after_sha = sha256_file(&plan_abs)?;
        let expected_after = result
            .get("after_sha256")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !expected_after.is_empty() && expected_after != after_sha {
            return Err(AgentError::new(
                codes::LOOP_FAILED,
                format!(
                    "committed plan hash {after_sha} does not match exec-batch after_sha256 {expected_after}"
                ),
            ));
        }
        let affected_ids: Vec<String> = result
            .get("affected_ids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let register = result
            .get("register")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        let updated = {
            let mut inner = self.lock()?;
            let p = Self::require_pending(&mut inner.proposals, id, "accepted")?;
            p.state = ProposalState::Accepted;
            p.accepted = Some(Acceptance {
                approver: approver.to_string(),
                accepted_at: rfc3339_now(),
                before_sha256: current_sha.clone(),
                after_sha256: after_sha.clone(),
                affected_ids: affected_ids.clone(),
                register: register.clone(),
                result: result.clone(),
            });
            let updated = p.clone();
            Self::save_locked(&inner)?;
            updated
        };

        audit.log(
            AuditDraft::new(&proposal.session, &proposal.actor, "proposal_accepted")
                .tool("proposals.accept")
                .args(json!({ "proposal_id": id, "approver": approver }))
                .preview(json!({
                    "affected_ids": affected_ids,
                    "register": register,
                    "before_sha256": current_sha,
                    "after_sha256": after_sha,
                }))
                .proposal_id(id)
                .approver(approver)
                .ok(true)
                .detail(json!({
                    "plan": plan_abs.display().to_string(),
                    "commands": proposal.commands.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
                    "batch_result": result,
                })),
        )?;

        Ok(AcceptOutcome {
            proposal: updated,
            plan_path: plan_abs,
            batch_result: result,
            before_sha256: current_sha,
            after_sha256: after_sha,
        })
    }

    /// Reject a pending proposal: mark it rejected, persist, append the audit log. The plan file
    /// is never touched.
    pub fn reject(
        &self,
        id: &str,
        approver: &str,
        reason: Option<&str>,
        audit: &AuditLog,
    ) -> AgentResult<Proposal> {
        let updated = {
            let mut inner = self.lock()?;
            let p = Self::require_pending(&mut inner.proposals, id, "rejected")?;
            p.state = ProposalState::Rejected;
            p.rejected = Some(Rejection {
                rejected_at: rfc3339_now(),
                approver: approver.to_string(),
                reason: reason.map(|s| s.to_string()),
            });
            let updated = p.clone();
            Self::save_locked(&inner)?;
            updated
        };
        audit.log(
            AuditDraft::new(&updated.session, &updated.actor, "proposal_rejected")
                .tool("proposals.reject")
                .args(json!({ "proposal_id": id, "approver": approver, "reason": reason }))
                .proposal_id(id)
                .approver(approver)
                .ok(true),
        )?;
        Ok(updated)
    }
}

/// Human-readable table of proposals (deterministic order: store order).
pub fn format_proposals_list(proposals: &[Proposal]) -> String {
    if proposals.is_empty() {
        return "no proposals\n".to_string();
    }
    let mut out = String::new();
    out.push_str("ID\tSTATE\tAGENT\tCOMMANDS\tAFFECTED\tCREATED\n");
    for p in proposals {
        // Group repeated commands: `drawing.line.create x50`.
        let mut groups: Vec<(String, usize)> = Vec::new();
        for c in &p.commands {
            if let Some(entry) = groups.iter_mut().find(|(n, _)| n == &c.name) {
                entry.1 += 1;
            } else {
                groups.push((c.name.clone(), 1));
            }
        }
        let names: Vec<String> = groups
            .into_iter()
            .map(|(n, count)| if count > 1 { format!("{n} x{count}") } else { n })
            .collect();
        let affected = p
            .preview
            .get("affected_ids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            p.id,
            p.state.as_str(),
            p.actor,
            names.join(","),
            if affected.is_empty() { "-".to_string() } else { affected },
            p.created_at
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_transitions_on_empty_store_refuse_typed() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProposalStore::open(&dir.path().join("proposals.json")).unwrap();
        let audit = AuditLog::open(&dir.path().join("audit.jsonl")).unwrap();
        let loop_cli = LoopCli::new(dir.path().join("missing.exe"), std::time::Duration::from_secs(1), None);
        let err = store
            .accept("p-missing-1", None, "human:cli", &loop_cli, &audit)
            .unwrap_err();
        assert_eq!(err.code, codes::PROPOSAL_NOT_FOUND);
        let err = store.reject("p-missing-1", "human:cli", None, &audit).unwrap_err();
        assert_eq!(err.code, codes::PROPOSAL_NOT_FOUND);
        assert_eq!(store.peek_next_seq().unwrap(), 1);
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn proposal_summary_matches_record() {
        let p = Proposal {
            id: "p-s-1".into(),
            agent_id: "drafter".into(),
            session: "s".into(),
            seq: 1,
            created_at: "2027-01-01T00:00:00.000Z".into(),
            actor: "agent:drafter".into(),
            actor_kind: "agent".into(),
            plan: "/tmp/plan.scarpa".into(),
            source: "command".into(),
            script: None,
            commands: vec![ProposedCommand {
                name: "drawing.line.create".into(),
                version: 1,
                args: json!({"layer":"curves","a_um":[0,0],"b_um":[1000,0]}),
            }],
            preview: json!({"ok": true, "result": {"entity_id": "e13"}, "change": {"affected_ids": ["e13"]}, "affected_ids": ["e13"], "register": "FACTS 0"}),
            base_sha256: "abc".into(),
            state: ProposalState::Pending,
            accepted: None,
            rejected: None,
        };
        let s = p.summary();
        assert_eq!(s.id, "p-s-1");
        assert_eq!(s.command_count, 1);
        assert_eq!(s.commands, vec!["drawing.line.create"]);
        assert_eq!(s.affected_ids, vec!["e13"]);
        assert_eq!(s.register, "FACTS 0");
        assert_eq!(format_proposals_list(&[]), "no proposals\n");
        assert!(format_proposals_list(&[p]).contains("p-s-1\tpending\tagent:drafter"));
    }
}
