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
//!
//! Accept safety: the store is guarded by a process-local mutex **and** a cross-process sibling
//! `.lock` file for the duration of `add` / `accept` / `reject`. Before executing anything the
//! proposal is re-validated against the live command catalog (actor kind/token/label, command
//! names, versions, arg names and required args) and its stored preview is compared with a fresh
//! zero-side-effect batch preview; a tampered or stale proposal is refused typed
//! (`ProposalInvalid`, `StaleBase`) before any write. If replacing the plan, verifying the
//! resulting hash, or saving the store fails after the batch was produced, the original plan
//! bytes are restored or kept (never half-updated) and the failed accept is audited.

use crate::audit::{AuditDraft, AuditLog};
use crate::catalog::CommandCatalog;
use crate::error::{codes, AgentError, AgentResult};
use crate::loop_cli::{Actor, BatchCommand, LoopCli};
use crate::spec::is_token;
use crate::util::{normalize_path, rfc3339_now, sha256_file, sha256_hex, unique_suffix, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

/// The cross-process lock file used beside a proposal store (`<store>.lock`).
pub fn lock_path_for(store_path: &Path) -> PathBuf {
    store_path.with_extension("lock")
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

/// Cross-process advisory lock for the proposal store: a sibling `.lock` file created
/// exclusively (`create_new`). Removed on drop. A lock older than 120 s is assumed to belong to
/// a crashed process and is broken once; a fresh lock makes the caller fail typed
/// (`ProposalBusy`) instead of racing. Together with the store mutex this serializes
/// `add`/`accept`/`reject` within and across processes.
struct StoreLock {
    path: PathBuf,
}

impl Drop for StoreLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

impl StoreLock {
    fn acquire(store_path: &Path) -> AgentResult<StoreLock> {
        let lock_path = lock_path_for(store_path);
        if let Some(parent) = lock_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    AgentError::new(
                        codes::IO,
                        format!("cannot create proposal lock directory '{}': {e}", parent.display()),
                    )
                })?;
            }
        }
        for attempt in 0..2 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(mut f) => {
                    use std::io::Write as _;
                    let _ = writeln!(
                        f,
                        "pid={} ts={}",
                        std::process::id(),
                        rfc3339_now()
                    );
                    return Ok(StoreLock { path: lock_path });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if attempt == 0 {
                        let stale = fs::metadata(&lock_path)
                            .ok()
                            .and_then(|m| m.modified().ok())
                            .and_then(|t| t.elapsed().ok())
                            .map(|d| d > Duration::from_secs(120))
                            .unwrap_or(false);
                        if stale {
                            let _ = fs::remove_file(&lock_path);
                            continue;
                        }
                    }
                    return Err(AgentError::new(
                        codes::PROPOSAL_BUSY,
                        format!(
                            "proposal store is locked by another add/accept/reject operation ('{}'); retry after it finishes",
                            lock_path.display()
                        ),
                    ));
                }
                Err(e) => {
                    return Err(AgentError::new(
                        codes::IO,
                        format!("cannot create proposal lock '{}': {e}", lock_path.display()),
                    ))
                }
            }
        }
        Err(AgentError::new(
            codes::PROPOSAL_BUSY,
            "proposal store lock could not be acquired",
        ))
    }
}

/// Fingerprint taken from a proposal's stored preview that must match a fresh preview.
#[derive(Debug)]
struct PreviewFingerprint {
    after_sha256: String,
    affected_ids: Vec<String>,
}

fn is_lower_hex_sha256(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

fn bad_proposal(proposal: &Proposal, msg: impl Into<String>) -> AgentError {
    AgentError::new(
        codes::PROPOSAL_INVALID,
        format!(
            "proposal '{}' failed integrity check: {}; nothing was written",
            proposal.id,
            msg.into()
        ),
    )
}

/// Re-validate a stored proposal against the live command catalog before accepting it. The
/// store is local state a human may inspect or edit; a tampered or malformed record must never
/// execute commands, forge an actor or substitute a different batch under a stale preview.
fn validate_proposal_integrity(
    proposal: &Proposal,
    catalog: &CommandCatalog,
) -> AgentResult<PreviewFingerprint> {
    if proposal.actor_kind != "agent" && proposal.actor_kind != "script" {
        return Err(bad_proposal(
            proposal,
            format!("actor_kind {:?} must be 'agent' or 'script'", proposal.actor_kind),
        ));
    }
    if !is_token(&proposal.agent_id) {
        return Err(bad_proposal(
            proposal,
            format!("agent_id {:?} is not a valid token", proposal.agent_id),
        ));
    }
    let expected_actor = format!("{}:{}", proposal.actor_kind, proposal.agent_id);
    if proposal.actor != expected_actor {
        return Err(bad_proposal(
            proposal,
            format!(
                "actor {:?} does not match actor_kind:agent_id ({expected_actor:?})",
                proposal.actor
            ),
        ));
    }
    if !is_lower_hex_sha256(&proposal.base_sha256) {
        return Err(bad_proposal(
            proposal,
            "base_sha256 is not a lowercase hex SHA-256",
        ));
    }
    if proposal.commands.is_empty() {
        return Err(bad_proposal(proposal, "commands is empty"));
    }
    if proposal.commands.len() > 10_000 {
        return Err(bad_proposal(proposal, "more than 10000 commands"));
    }
    for (i, c) in proposal.commands.iter().enumerate() {
        let info = catalog.find(&c.name).ok_or_else(|| {
            bad_proposal(proposal, format!("command #{i} '{}' is not in the command catalog", c.name))
        })?;
        if !info.envelope_executable() {
            return Err(bad_proposal(
                proposal,
                format!("command #{i} '{}' is not executable through the command envelope", c.name),
            ));
        }
        if c.version != info.version {
            return Err(bad_proposal(
                proposal,
                format!(
                    "command #{i} '{}' version {} does not match catalog version {}",
                    c.name, c.version, info.version
                ),
            ));
        }
        let obj = c.args.as_object().ok_or_else(|| {
            bad_proposal(proposal, format!("command #{i} '{}' args must be an object", c.name))
        })?;
        for key in obj.keys() {
            if !info.args.iter().any(|a| &a.name == key) {
                return Err(bad_proposal(
                    proposal,
                    format!("command #{i} '{}' has unknown arg '{key}'", c.name),
                ));
            }
        }
        for a in &info.args {
            if a.required && !obj.contains_key(&a.name) {
                return Err(bad_proposal(
                    proposal,
                    format!("command #{i} '{}' is missing required arg '{}'", c.name, a.name),
                ));
            }
        }
    }
    if proposal.preview.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(bad_proposal(proposal, "preview.ok is not true"));
    }
    let change = proposal
        .preview
        .get("change")
        .and_then(Value::as_object)
        .ok_or_else(|| bad_proposal(proposal, "preview.change is missing"))?;
    let before = change
        .get("before_sha256")
        .and_then(Value::as_str)
        .ok_or_else(|| bad_proposal(proposal, "preview.change.before_sha256 is missing"))?;
    let after = change
        .get("after_sha256")
        .and_then(Value::as_str)
        .ok_or_else(|| bad_proposal(proposal, "preview.change.after_sha256 is missing"))?;
    if before != proposal.base_sha256 {
        return Err(bad_proposal(
            proposal,
            "preview.change.before_sha256 does not equal base_sha256",
        ));
    }
    if !is_lower_hex_sha256(after) {
        return Err(bad_proposal(
            proposal,
            "preview.change.after_sha256 is not a lowercase hex SHA-256",
        ));
    }
    let strings = |v: &Value, what: &str| -> AgentResult<Vec<String>> {
        let arr = v
            .as_array()
            .ok_or_else(|| bad_proposal(proposal, format!("{what} is missing or not an array")))?;
        let mut out = Vec::with_capacity(arr.len());
        for item in arr {
            out.push(
                item.as_str()
                    .ok_or_else(|| bad_proposal(proposal, format!("{what} must contain strings")))?
                    .to_string(),
            );
        }
        Ok(out)
    };
    let affected_ids = strings(
        proposal.preview.get("affected_ids").unwrap_or(&Value::Null),
        "preview.affected_ids",
    )?;
    let change_affected = strings(
        change.get("affected_ids").unwrap_or(&Value::Null),
        "preview.change.affected_ids",
    )?;
    if affected_ids != change_affected {
        return Err(bad_proposal(
            proposal,
            "preview.affected_ids and preview.change.affected_ids differ",
        ));
    }
    Ok(PreviewFingerprint {
        after_sha256: after.to_string(),
        affected_ids,
    })
}

fn audit_accept_failed(audit: &AuditLog, proposal: &Proposal, approver: &str, e: &AgentError) {
    let _ = audit.log(
        AuditDraft::new(&proposal.session, &proposal.actor, "proposal_accept_failed")
            .tool("proposals.accept")
            .args(json!({ "proposal_id": proposal.id, "approver": approver }))
            .proposal_id(&proposal.id)
            .approver(approver)
            .ok(false)
            .error(e),
    );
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

    /// Persist a new pending proposal (its `seq` must be the store's next sequence). Serialized
    /// with the cross-process store lock.
    pub fn add(&self, proposal: Proposal) -> AgentResult<Proposal> {
        let path = self.path();
        let _guard = StoreLock::acquire(&path)?;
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

    /// Accept a pending proposal. Serialized within the process (store mutex) and across
    /// processes (sibling `.lock` file).
    ///
    /// Steps, each refused typed with **no** change on failure:
    /// 1. proposal exists and is `pending` (duplicate accept/reject is refused);
    /// 2. integrity check against the live catalog (actor kind/token/label, commands, versions,
    ///    arg names/required args, preview fingerprint structure);
    /// 3. current plan SHA-256 equals `base_sha256` (`StaleBase`);
    /// 4. a fresh zero-side-effect `exec-batch --preview` matches the stored preview's
    ///    `after_sha256` and `affected_ids` (`ProposalInvalid` on mismatch, e.g. tampered store);
    /// 5. execute the batch to a temp output (`exec-batch --out`), check `ok` and
    ///    `after_sha256`, re-check the plan hash, keep the original plan bytes for rollback;
    /// 6. atomically rename the temp output over the plan and verify the resulting hash;
    /// 7. mark the proposal accepted and save the store — if saving fails the original plan
    ///    bytes are restored and the proposal stays pending;
    /// 8. append the `proposal_accepted` audit record.
    ///
    /// Plan-replacing failures roll back (or never touch) the plan; failed accepts are audited
    /// as `proposal_accept_failed`. The only window left is a failure to write the audit record
    /// after the plan and store were already committed: that returns a typed error saying the
    /// proposal was accepted and the plan updated but the audit record is missing.
    pub fn accept(
        &self,
        id: &str,
        plan_override: Option<&Path>,
        approver: &str,
        loop_cli: &LoopCli,
        audit: &AuditLog,
    ) -> AgentResult<AcceptOutcome> {
        let store_path = self.path();
        let _guard = StoreLock::acquire(&store_path)?;
        let mut inner = self.lock()?;
        let proposal = match inner.proposals.iter().find(|p| p.id == id) {
            Some(p) => p.clone(),
            None => {
                return Err(AgentError::new(
                    codes::PROPOSAL_NOT_FOUND,
                    format!("unknown proposal '{id}'"),
                ))
            }
        };
        if proposal.state != ProposalState::Pending {
            return Err(AgentError::new(
                codes::PROPOSAL_STATE,
                format!(
                    "proposal '{id}' is {}; only a pending proposal can be accepted",
                    proposal.state.as_str()
                ),
            ));
        }

        macro_rules! fail_accept {
            ($e:expr) => {{
                let e: AgentError = $e;
                audit_accept_failed(audit, &proposal, approver, &e);
                return Err(e);
            }};
        }

        let plan_path = plan_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(&proposal.plan));
        let plan_abs = match fs::canonicalize(&plan_path) {
            Ok(p) => normalize_path(&p),
            Err(e) => fail_accept!(AgentError::new(
                codes::IO,
                format!("cannot open plan '{}': {e}", plan_path.display())
            )),
        };
        let workspace = plan_abs
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));

        // 2. integrity against the live catalog + stored preview fingerprint.
        let catalog = match CommandCatalog::load_from_exe(&loop_cli.exe) {
            Ok(c) => c,
            Err(e) => fail_accept!(e),
        };
        let fingerprint = match validate_proposal_integrity(&proposal, &catalog) {
            Ok(fp) => fp,
            Err(e) => fail_accept!(e),
        };

        // 3. base hash.
        let current_sha = match sha256_file(&plan_abs) {
            Ok(s) => s,
            Err(e) => fail_accept!(e),
        };
        if current_sha != proposal.base_sha256 {
            fail_accept!(AgentError::new(
                codes::STALE_BASE,
                format!(
                    "stale base: plan '{}' changed since proposal '{id}' was created (expected {}, found {}); nothing was written",
                    plan_abs.display(),
                    proposal.base_sha256,
                    current_sha
                )
            ));
        }

        let actor = proposal.envelope_actor();
        let cmds = proposal.batch_commands();

        // 4. fresh zero-side-effect preview must agree with the stored preview.
        let fresh = match loop_cli.exec_batch_preview(&workspace, &plan_abs, &cmds, &actor) {
            Ok(v) => v,
            Err(e) => fail_accept!(e),
        };
        if fresh.get("ok").and_then(Value::as_bool) != Some(true) {
            fail_accept!(AgentError::new(
                codes::LOOP_FAILED,
                "fresh preview of the proposal batch did not report ok:true; nothing was written".to_string()
            ));
        }
        let fresh_after = fresh
            .get("after_sha256")
            .and_then(Value::as_str)
            .unwrap_or("");
        let fresh_affected: Vec<String> = fresh
            .get("affected_ids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        if fresh_after != fingerprint.after_sha256 || fresh_affected != fingerprint.affected_ids {
            fail_accept!(AgentError::new(
                codes::PROPOSAL_INVALID,
                format!(
                    "proposal '{id}' failed integrity check: the stored preview does not match what its commands would do now (stored after {}, affected {:?}; fresh after {}, affected {:?}); nothing was written",
                    fingerprint.after_sha256, fingerprint.affected_ids, fresh_after, fresh_affected
                )
            ));
        }

        // 5. execute the batch to a temp file in the plan directory.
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
                fail_accept!(e);
            }
        };
        if result.get("ok").and_then(Value::as_bool) != Some(true) {
            let _ = fs::remove_file(&tmp_out);
            fail_accept!(AgentError::new(
                codes::LOOP_FAILED,
                "scarpa-loop exec-batch did not report ok:true; plan untouched"
            ));
        }
        let result_after = result
            .get("after_sha256")
            .and_then(Value::as_str)
            .unwrap_or("");
        if result_after != fingerprint.after_sha256 {
            let _ = fs::remove_file(&tmp_out);
            fail_accept!(AgentError::new(
                codes::LOOP_FAILED,
                format!(
                    "exec-batch after_sha256 {result_after} differs from the previewed after_sha256 {}; nothing was written",
                    fingerprint.after_sha256
                )
            ));
        }

        // Re-check the plan hash and keep the original bytes for rollback. External writers
        // that ignore the lock file are detected here before the plan is replaced.
        let sha_now = match sha256_file(&plan_abs) {
            Ok(s) => s,
            Err(e) => {
                let _ = fs::remove_file(&tmp_out);
                fail_accept!(e);
            }
        };
        if sha_now != current_sha {
            let _ = fs::remove_file(&tmp_out);
            fail_accept!(AgentError::new(
                codes::STALE_BASE,
                format!(
                    "stale base: plan '{}' changed while proposal '{id}' was being accepted; nothing was written",
                    plan_abs.display()
                )
            ));
        }
        let original_bytes = match fs::read(&plan_abs) {
            Ok(b) => b,
            Err(e) => {
                let _ = fs::remove_file(&tmp_out);
                fail_accept!(AgentError::new(
                    codes::IO,
                    format!("cannot read plan '{}' before replacing it: {e}", plan_abs.display())
                ));
            }
        };
        if sha256_hex(&original_bytes) != current_sha {
            let _ = fs::remove_file(&tmp_out);
            fail_accept!(AgentError::new(
                codes::STALE_BASE,
                format!(
                    "stale base: plan '{}' changed while proposal '{id}' was being accepted; nothing was written",
                    plan_abs.display()
                )
            ));
        }

        // 6. atomic replace + verify.
        if let Err(e) = loop_cli.replace_plan_with(&plan_abs, &tmp_out) {
            let _ = fs::remove_file(&tmp_out);
            fail_accept!(e);
        }
        let after_sha = match sha256_file(&plan_abs) {
            Ok(s) => s,
            Err(e) => {
                let restored = write_atomic(&plan_abs, &original_bytes).is_ok();
                fail_accept!(AgentError::new(
                    codes::IO,
                    format!(
                        "cannot verify the plan after replacing it: {e}; {}",
                        if restored {
                            "the plan was restored to its original bytes and the proposal stays pending"
                        } else {
                            "restoring the plan also failed; reconcile the plan file manually"
                        }
                    )
                ));
            }
        };
        if after_sha != fingerprint.after_sha256 {
            let restored = write_atomic(&plan_abs, &original_bytes).is_ok();
            fail_accept!(AgentError::new(
                codes::LOOP_FAILED,
                format!(
                    "plan hash after replace ({after_sha}) did not match the previewed after_sha256 ({}); {}",
                    fingerprint.after_sha256,
                    if restored {
                        "the plan was restored to its original bytes and the proposal stays pending"
                    } else {
                        "restoring the plan also failed; the plan may contain the batch while the proposal stays pending — reconcile manually"
                    }
                )
            ));
        }

        // 7. mark accepted and save the store; roll the plan back if the store cannot be saved.
        let result_affected: Vec<String> = result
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
            let p = inner
                .proposals
                .iter_mut()
                .find(|p| p.id == id)
                .expect("proposal present under the store mutex");
            p.state = ProposalState::Accepted;
            p.accepted = Some(Acceptance {
                approver: approver.to_string(),
                accepted_at: rfc3339_now(),
                before_sha256: current_sha.clone(),
                after_sha256: after_sha.clone(),
                affected_ids: result_affected.clone(),
                register: register.clone(),
                result: result.clone(),
            });
            p.clone()
        };
        if let Err(e) = Self::save_locked(&inner) {
            let restored = write_atomic(&plan_abs, &original_bytes).is_ok();
            fail_accept!(AgentError::new(
                codes::IO,
                format!(
                    "cannot save the proposal store after accepting '{id}': {e}; {}",
                    if restored {
                        "the plan was restored to its original bytes and the proposal stays pending"
                    } else {
                        "restoring the plan also failed; the plan may contain the batch while the proposal store still says pending — reconcile manually"
                    }
                )
            ));
        }
        // Release the mutex and lock file before the final audit append.
        drop(inner);
        drop(_guard);

        // 8. audit. The plan and store are committed at this point; an audit write failure is
        // reported honestly as an error that says the acceptance already happened.
        let audit_res = audit.log(
            AuditDraft::new(&proposal.session, &proposal.actor, "proposal_accepted")
                .tool("proposals.accept")
                .args(json!({ "proposal_id": id, "approver": approver }))
                .preview(json!({
                    "affected_ids": result_affected,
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
        );
        if let Err(e) = audit_res {
            return Err(AgentError::new(
                codes::IO,
                format!(
                    "proposal '{id}' was accepted and the plan was updated ({} -> {after_sha}), but its audit record could not be written: {}; the acceptance stands — investigate the audit path",
                    current_sha, e.message
                ),
            ));
        }

        Ok(AcceptOutcome {
            proposal: updated,
            plan_path: plan_abs,
            batch_result: result,
            before_sha256: current_sha,
            after_sha256: after_sha,
        })
    }

    /// Reject a pending proposal: mark it rejected, persist, append the audit log. The plan file
    /// is never touched. Serialized with the same cross-process store lock as `accept`.
    pub fn reject(
        &self,
        id: &str,
        approver: &str,
        reason: Option<&str>,
        audit: &AuditLog,
    ) -> AgentResult<Proposal> {
        let store_path = self.path();
        let _guard = StoreLock::acquire(&store_path)?;
        let mut inner = self.lock()?;
        let updated = {
            let p = inner
                .proposals
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| {
                    AgentError::new(codes::PROPOSAL_NOT_FOUND, format!("unknown proposal '{id}'"))
                })?;
            if p.state != ProposalState::Pending {
                return Err(AgentError::new(
                    codes::PROPOSAL_STATE,
                    format!(
                        "proposal '{id}' is {}; only a pending proposal can be rejected",
                        p.state.as_str()
                    ),
                ));
            }
            p.state = ProposalState::Rejected;
            p.rejected = Some(Rejection {
                rejected_at: rfc3339_now(),
                approver: approver.to_string(),
                reason: reason.map(|s| s.to_string()),
            });
            p.clone()
        };
        Self::save_locked(&inner)?;
        drop(inner);
        drop(_guard);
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
        // The lock file is removed after recognized operations.
        assert!(!lock_path_for(&dir.path().join("proposals.json")).exists());
    }

    #[test]
    fn integrity_validation_rejects_bad_actor_and_unknown_args() {
        let catalog = CommandCatalog::from_json_str(
            r#"[
              {"name":"layer.create","version":1,"args":[{"name":"name","type":"layer_name","required":true},{"name":"color","type":"hex_color","required":false}],"mutates":"document","requires_confirm":false},
              {"name":"report","version":1,"args":[],"mutates":"none","requires_confirm":false}
            ]"#,
        )
        .unwrap();
        let sha = "a".repeat(64);
        let p = Proposal {
            id: "p-s-1".into(),
            agent_id: "drafter".into(),
            session: "s".into(),
            seq: 1,
            created_at: "t".into(),
            actor: "agent:drafter".into(),
            actor_kind: "agent".into(),
            plan: "/tmp/plan.scarpa".into(),
            source: "tool".into(),
            script: None,
            commands: vec![ProposedCommand { name: "layer.create".into(), version: 1, args: json!({"name":"x"}) }],
            preview: json!({"ok": true, "affected_ids": [], "change": {"affected_ids": [], "before_sha256": sha, "after_sha256": "b".repeat(64)}, "register": ""}),
            base_sha256: sha.clone(),
            state: ProposalState::Pending,
            accepted: None,
            rejected: None,
        };
        assert!(validate_proposal_integrity(&p, &catalog).is_ok());

        let mut forged = p.clone();
        forged.actor_kind = "human".into();
        assert_eq!(validate_proposal_integrity(&forged, &catalog).unwrap_err().code, codes::PROPOSAL_INVALID);

        let mut forged = p.clone();
        forged.actor_kind = "script".into();
        forged.actor = "script:drafter".into();
        forged.agent_id = "../evil".into();
        assert_eq!(validate_proposal_integrity(&forged, &catalog).unwrap_err().code, codes::PROPOSAL_INVALID);

        let mut forged = p.clone();
        forged.actor = "agent:someone-else".into();
        assert_eq!(validate_proposal_integrity(&forged, &catalog).unwrap_err().code, codes::PROPOSAL_INVALID);

        let mut forged = p.clone();
        forged.commands[0].args = json!({"name":"x","bogus":1});
        assert_eq!(validate_proposal_integrity(&forged, &catalog).unwrap_err().code, codes::PROPOSAL_INVALID);

        let mut forged = p.clone();
        forged.commands[0].args = json!({});
        assert_eq!(validate_proposal_integrity(&forged, &catalog).unwrap_err().code, codes::PROPOSAL_INVALID);

        let mut forged = p.clone();
        forged.commands[0].name = "report".into();
        assert_eq!(validate_proposal_integrity(&forged, &catalog).unwrap_err().code, codes::PROPOSAL_INVALID);

        let mut forged = p.clone();
        forged.commands[0].version = 2;
        assert_eq!(validate_proposal_integrity(&forged, &catalog).unwrap_err().code, codes::PROPOSAL_INVALID);

        let mut forged = p.clone();
        forged.preview["change"]["before_sha256"] = json!("c".repeat(64));
        assert_eq!(validate_proposal_integrity(&forged, &catalog).unwrap_err().code, codes::PROPOSAL_INVALID);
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
