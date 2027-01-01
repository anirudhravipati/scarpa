//! Code mode: a sandboxed Rhai engine with a small host API.
//!
//! The engine is embedded Rhai compiled WITHOUT filesystem modules (`no_module`), WITHOUT the
//! clock package (`no_time`) and WITHOUT the runtime RNG feature. No filesystem, network, clock,
//! randomness or process API is registered. Operation, call-depth, expression-depth, string,
//! array, map, output and time limits apply. The only effects a script can have are the host
//! functions below:
//!
//! - `catalog()` — array of catalog command maps;
//! - `preview(name, args)` — `{ok, result, change, affected_ids, register}` or typed error map
//!   (zero side effects; cached per plan hash + command + args);
//! - `commit(name, args)` / `commit_batch(commands)` — obey the actor's commit policy. Under
//!   `confirm` (the default) they queue commands into ONE proposal for the whole script call and
//!   never write the plan; under `auto` only allowlisted non-destructive commands execute
//!   directly; under `never` they are refused typed;
//! - `report()` → report text; `plan()` → export-json map; `query(key)` → session context
//!   (`plan_summary`, `report`, `selection`, `active_space`, `conventions`, `notes`,
//!   `recent_proposals`);
//! - `json_parse(str)`, `json_stringify(value)`.
//!
//! Arguments may be Rhai maps (e.g. `#{ layer: "walls", a_um: [0,0], b_um: [1000,0] }`) or JSON
//! strings (`"{\"layer\":\"walls\", ...}"`). Results are Rhai maps/arrays/strings. `print` output
//! is captured (never printed to stdout) and capped.

use crate::audit::AuditDraft;
use crate::catalog::CommandCatalog;
use crate::context::plan_summary;
use crate::error::{codes, AgentError, AgentResult};
use crate::proposals::{Proposal, ProposalState, ProposalStore, ProposedCommand};
use crate::tools::{CommitOutcome, ToolContext};
use crate::util::{rfc3339_now, sha256_file, sha256_hex, truncate_text};
use rhai::{Dynamic, Engine, EvalAltResult, Position};
use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Cap on captured `print`/`debug` output.
pub const MAX_SCRIPT_OUTPUT_BYTES: usize = 16_384;
/// Cap on the script's final return value (serialized JSON).
pub const MAX_SCRIPT_VALUE_BYTES: usize = 8_192;
/// Cap on source length accepted by code mode.
pub const MAX_SCRIPT_SOURCE_BYTES: usize = 256 * 1024;

static SCRIPT_SERIAL: AtomicU64 = AtomicU64::new(0);

const TIMEOUT_TAG: &str = "__scarpa_script_timeout__";
const CANCEL_TAG: &str = "__scarpa_script_cancelled__";

/// Result of running one script (used by the `run_script` tool and the `script` CLI).
#[derive(Debug, Clone)]
pub struct ScriptOutcome {
    pub ok: bool,
    pub output: String,
    pub output_truncated: bool,
    pub value: Option<Value>,
    pub error: Option<AgentError>,
    /// One pending proposal created from queued commits (confirm mode), if the script completed.
    pub proposal: Option<Proposal>,
    /// Auto-committed batch results (commit=auto mode), in call order.
    pub committed: Vec<Value>,
    /// Preview of the proposal or of the last auto commit.
    pub preview: Option<Value>,
    pub operations: u64,
    pub script_id: String,
}

impl ScriptOutcome {
    /// Preview record to stream in a `preview` event, if any.
    pub fn preview_value(&self) -> Option<Value> {
        if let Some(p) = &self.proposal {
            Some(p.preview.clone())
        } else {
            self.preview.clone()
        }
    }

    /// Model-facing tool result content.
    pub fn to_tool_content(&self) -> Value {
        let mut content = Map::new();
        content.insert("ok".into(), json!(self.ok));
        content.insert("output".into(), json!(self.output));
        content.insert("output_truncated".into(), json!(self.output_truncated));
        if let Some(v) = &self.value {
            content.insert("value".into(), v.clone());
        }
        if let Some(p) = &self.proposal {
            content.insert(
                "proposal".into(),
                serde_json::to_value(p.summary()).unwrap_or(Value::Null),
            );
            content.insert("mode".into(), json!("proposal"));
            content.insert("committed".into(), json!(false));
            content.insert(
                "note".into(),
                json!("the script queued one pending proposal; the plan file was not changed. A human must accept it (`scarpa-agent proposals accept <id>`)."),
            );
        } else if !self.committed.is_empty() {
            let results: Vec<Value> = self
                .committed
                .iter()
                .map(|c| {
                    json!({
                        "affected_ids": c.get("affected_ids").cloned().unwrap_or(json!([])),
                        "register": c.get("register").cloned().unwrap_or(Value::Null),
                        "after_sha256": c.get("after_sha256").cloned().unwrap_or(Value::Null),
                        "result": c.get("result").cloned().unwrap_or(Value::Null),
                    })
                })
                .collect();
            content.insert("mode".into(), json!("auto"));
            content.insert("committed".into(), json!(true));
            content.insert("committed_batches".into(), Value::Array(results));
        }
        if let Some(e) = &self.error {
            content.insert("error".into(), e.to_json());
        }
        content.insert("operations".into(), json!(self.operations));
        Value::Object(content)
    }
}

/// Audit record for one confirm-mode queue operation, buffered until the script finishes so the
/// record can carry the real `proposal_id` only when the proposal was actually created.
#[derive(Clone)]
struct QueuedAudit {
    tool: String,
    args: Value,
    preview: Option<Value>,
    detail: Value,
}

struct ScriptState {
    script_name: String,
    pending: Vec<ProposedCommand>,
    proposal_seq: Option<u64>,
    queued_audits: Vec<QueuedAudit>,
    committed: Vec<Value>,
    last_auto_preview: Option<Value>,
    plan_cache: Option<Value>,
    report_cache: Option<String>,
    output: String,
    output_truncated: bool,
    value: Option<Value>,
}

/// Flush buffered audit records for queued confirm-mode commits. With `proposal_id = Some(id)`
/// the script completed and the proposal exists; with `None` and `discarded = true` the script
/// failed (or its final batch preview failed), so no proposal exists: the records are written
/// without a top-level `proposal_id` and marked `discarded: true` in `detail`. Each record keeps
/// the actor, tool/command, args, per-call preview and script id.
fn flush_queued_audits(
    ctx: &ToolContext,
    state: &Arc<Mutex<ScriptState>>,
    script_id: &str,
    proposal_id: Option<&str>,
    discarded: bool,
) -> AgentResult<()> {
    let audits = match state.lock() {
        Ok(s) => s.queued_audits.clone(),
        Err(_) => return Err(AgentError::new(codes::IO, "script state lock poisoned")),
    };
    for a in audits {
        let mut draft = AuditDraft::new(&ctx.session, &ctx.policy.actor_label, "script_commit")
            .tool(&a.tool)
            .args(a.args)
            .script(script_id)
            .ok(!discarded);
        if let Some(p) = &a.preview {
            draft = draft.preview(p.clone());
        }
        if let Some(id) = proposal_id {
            draft = draft.proposal_id(id);
        }
        let mut detail = a.detail.as_object().cloned().unwrap_or_default();
        detail.insert("queued".into(), json!(true));
        detail.insert("discarded".into(), json!(discarded));
        if discarded {
            detail.insert(
                "reason".into(),
                json!("the script did not complete; no proposal was created for this queued commit"),
            );
        }
        draft = draft.detail(Value::Object(detail));
        ctx.audit.log(draft)?;
    }
    Ok(())
}

struct ScriptHost {
    ctx: ToolContext,
    state: Arc<Mutex<ScriptState>>,
    script_id: String,
}

fn runtime_err(msg: impl Into<String>) -> Box<EvalAltResult> {
    Box::new(EvalAltResult::ErrorRuntime(
        Dynamic::from(msg.into()),
        Position::NONE,
    ))
}

fn to_dyn(value: &Value) -> Result<Dynamic, Box<EvalAltResult>> {
    rhai::serde::to_dynamic(value.clone())
        .map_err(|e| runtime_err(format!("host value cannot be converted to Rhai: {e}")))
}

fn err_map(error: &AgentError) -> Value {
    json!({ "ok": false, "error": error.to_json() })
}

fn err_map_extra(error: &AgentError, mut extra: Map<String, Value>) -> Value {
    extra.insert("ok".into(), json!(false));
    extra.insert("error".into(), error.to_json());
    Value::Object(extra)
}

/// Convert a host-function argument: a Rhai string is parsed as JSON text; any other value is
/// converted structurally (map → object, array → array, integer → number, unit → `{}`).
fn arg_to_json(d: &Dynamic) -> Result<Value, String> {
    if let Some(s) = d.clone().try_cast::<String>() {
        let text = s.trim();
        if text.is_empty() {
            return Err("empty JSON string argument".to_string());
        }
        return serde_json::from_str::<Value>(text)
            .map_err(|e| format!("argument string is not valid JSON: {e}"));
    }
    if let Some(s) = d.clone().try_cast::<rhai::ImmutableString>() {
        let text = s.as_str().trim();
        if text.is_empty() {
            return Err("empty JSON string argument".to_string());
        }
        return serde_json::from_str::<Value>(text)
            .map_err(|e| format!("argument string is not valid JSON: {e}"));
    }
    if d.is_unit() {
        return Ok(json!({}));
    }
    rhai::serde::from_dynamic::<Value>(d)
        .map_err(|e| format!("argument cannot be converted to JSON: {e}"))
}

/// Convert a value structurally to JSON (strings stay strings).
fn value_to_json(d: &Dynamic) -> Result<Value, String> {
    if d.is_unit() {
        return Ok(Value::Null);
    }
    rhai::serde::from_dynamic::<Value>(d)
        .map_err(|e| format!("value cannot be converted to JSON: {e}"))
}

impl ScriptHost {
    fn script_id(&self) -> &str {
        &self.script_id
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, ScriptState>, Box<EvalAltResult>> {
        self.state
            .lock()
            .map_err(|_| runtime_err("script state lock poisoned"))
    }

    #[allow(clippy::too_many_arguments)]
    fn audit_script(
        &self,
        event: &str,
        tool: &str,
        args: Value,
        preview: Option<Value>,
        proposal_id: Option<&str>,
        ok: bool,
        error: Option<&AgentError>,
        detail: Option<Value>,
    ) -> AgentResult<()> {
        let mut draft = AuditDraft::new(&self.ctx.session, &self.ctx.policy.actor_label, event)
            .tool(tool)
            .args(args)
            .script(self.script_id())
            .ok(ok);
        if let Some(p) = preview {
            draft = draft.preview(p);
        }
        if let Some(id) = proposal_id {
            draft = draft.proposal_id(id);
        }
        if let Some(e) = error {
            draft = draft.error(e);
        }
        if let Some(d) = detail {
            draft = draft.detail(d);
        }
        self.ctx.audit.log(draft)?;
        Ok(())
    }

    fn audit_failure(&self, event: &str, tool: &str, args: Value, error: &AgentError) -> Result<(), Box<EvalAltResult>> {
        let _ = self.audit_script(event, tool, args, None, None, false, Some(error), None);
        Ok(())
    }

    fn host_catalog(&self) -> Result<Dynamic, Box<EvalAltResult>> {
        let value = self.ctx.catalog.to_json_value();
        to_dyn(&value)
    }

    fn host_preview(&self, name: &str, args: Option<Dynamic>) -> Result<Dynamic, Box<EvalAltResult>> {
        let argv = match args {
            None => json!({}),
            Some(d) => match arg_to_json(&d) {
                Ok(v) => v,
                Err(msg) => {
                    let e = AgentError::new(codes::INVALID_ARGS, format!("preview: {msg}"));
                    return to_dyn(&err_map(&e));
                }
            },
        };
        if !argv.is_object() {
            let e = AgentError::new(
                codes::INVALID_ARGS,
                "preview: args must be a map or a JSON object string",
            );
            return to_dyn(&err_map(&e));
        }
        let script_id = self.script_id().to_string();
        let preview = match self
            .ctx
            .preview_single(name, &argv, Some(&script_id), true, "script_preview")
        {
            Ok(p) => p,
            Err(e) => return Err(runtime_err(format!("preview audit failed: {e}"))),
        };
        let mut value = preview.to_tool_json();
        if preview.ok {
            if let Some(obj) = value.as_object_mut() {
                obj.insert("before_sha256".into(), json!(preview.before_sha256));
                obj.insert("after_sha256".into(), json!(preview.after_sha256));
                obj.insert("side_effects".into(), json!("none"));
            }
        }
        to_dyn(&value)
    }

    fn budget_used(&self) -> Result<usize, Box<EvalAltResult>> {
        let counters = self
            .ctx
            .counters
            .lock()
            .map_err(|_| runtime_err("counter lock poisoned"))?;
        Ok(counters.commands)
    }

    fn proposal_id_for_state(&self, state: &mut ScriptState) -> Result<String, Box<EvalAltResult>> {
        if state.proposal_seq.is_none() {
            let seq = self
                .ctx
                .proposals
                .peek_next_seq()
                .map_err(|e| runtime_err(format!("cannot reserve proposal sequence: {e}")))?;
            state.proposal_seq = Some(seq);
        }
        let seq = state.proposal_seq.expect("set above");
        Ok(ProposalStore::proposal_id(&self.ctx.session, seq))
    }

    fn host_commit(&self, name: &str, args: Option<Dynamic>) -> Result<Dynamic, Box<EvalAltResult>> {
        let argv = match args {
            None => json!({}),
            Some(d) => match arg_to_json(&d) {
                Ok(v) => v,
                Err(msg) => {
                    let e = AgentError::new(codes::INVALID_ARGS, format!("commit: {msg}"));
                    return to_dyn(&err_map(&e));
                }
            },
        };
        if !argv.is_object() {
            let e = AgentError::new(
                codes::INVALID_ARGS,
                "commit: args must be a map or a JSON object string",
            );
            return to_dyn(&err_map(&e));
        }
        let (cmd_info, version) = match self.ctx.allowed_command(name) {
            Ok(v) => (v.0.clone(), v.1),
            Err(e) => {
                self.audit_failure("script_commit", name, argv, &e)?;
                return to_dyn(&err_map(&e));
            }
        };
        let proposed = ProposedCommand {
            name: cmd_info.name.clone(),
            version,
            args: argv.clone(),
        };
        let mode = self.ctx.policy.permissions.commit;
        let script_id = self.script_id().to_string();

        match mode {
            crate::spec::CommitMode::Never => {
                let e = AgentError::new(
                    codes::PERMISSION_DENIED,
                    format!(
                        "{} has commit policy 'never': commit is refused; use preview() only",
                        self.ctx.policy.actor_label
                    ),
                );
                self.audit_failure("script_commit", name, argv, &e)?;
                to_dyn(&err_map(&e))
            }
            crate::spec::CommitMode::Confirm => {
                // Budget first (nothing is previewed or queued if it cannot fit).
                let used = self.budget_used()?;
                let pending = self.lock()?.pending.clone();
                let pending_len = pending.len();
                let budget = self.ctx.policy.permissions.max_commands_per_run;
                if used + pending_len + 1 > budget {
                    let e = AgentError::new(
                        codes::BUDGET_EXCEEDED,
                        format!(
                            "command budget exceeded: {used} used + {pending_len} queued + 1 > max_commands_per_run ({budget})"
                        ),
                    );
                    self.audit_failure("script_commit", name, argv, &e)?;
                    return to_dyn(&err_map(&e));
                }
                // Preview the cumulative pending batch prefix: confirm-mode commits are validated
                // as the batch they will become, so a command may depend on earlier queued
                // commands (e.g. create a layer, then draw on it). The plan is never modified.
                let mut candidate = pending;
                candidate.push(proposed.clone());
                let prefix_preview = match self
                    .ctx
                    .preview_batch(&candidate, Some(&script_id), true, "script_preview")
                {
                    Ok(p) => p,
                    Err(e) => {
                        self.audit_failure("script_commit", name, argv, &e)?;
                        return to_dyn(&err_map(&e));
                    }
                };
                if prefix_preview.get("ok").and_then(Value::as_bool) != Some(true) {
                    let e = prefix_preview
                        .get("error")
                        .cloned()
                        .and_then(|v| serde_json::from_value::<AgentError>(v).ok())
                        .unwrap_or_else(|| {
                            AgentError::new(codes::LOOP_FAILED, "commit preview failed; nothing was queued")
                        });
                    self.audit_script(
                        "script_commit",
                        name,
                        argv,
                        Some(prefix_preview.clone()),
                        None,
                        false,
                        Some(&e),
                        Some(json!({"queued": false, "previewed_batch_prefix": prefix_preview.get("result").and_then(|r| r.get("results")).and_then(Value::as_array).map(|a| a.len()).unwrap_or(0)})),
                    )
                    .map_err(|er| runtime_err(format!("audit failed: {er}")))?;
                    let mut extra = Map::new();
                    extra.insert("preview".into(), prefix_preview);
                    return to_dyn(&err_map_extra(&e, extra));
                }
                let last_result = prefix_preview
                    .get("result")
                    .and_then(|r| r.get("results"))
                    .and_then(Value::as_array)
                    .and_then(|a| a.last())
                    .cloned()
                    .unwrap_or(Value::Null);
                let compact = json!({
                    "ok": true,
                    "result": last_result,
                    "affected_ids": prefix_preview.get("affected_ids").cloned().unwrap_or_else(|| json!([])),
                    "batch_affected_ids": prefix_preview.get("affected_ids").cloned().unwrap_or_else(|| json!([])),
                    "register": prefix_preview.get("register").cloned().unwrap_or(Value::Null),
                    "before_sha256": prefix_preview.get("before_sha256").cloned().unwrap_or(Value::Null),
                    "after_sha256": prefix_preview.get("after_sha256").cloned().unwrap_or(Value::Null),
                    "note": "preview of the cumulative pending batch prefix (includes previously queued commands)",
                });
                let mut state = self.lock()?;
                let proposal_id = self.proposal_id_for_state(&mut state)?;
                state.pending.push(proposed);
                let queued_total = state.pending.len();
                state.queued_audits.push(QueuedAudit {
                    tool: name.to_string(),
                    args: argv.clone(),
                    preview: Some(compact.clone()),
                    detail: json!({
                        "mode": "confirm",
                        "queued_index": queued_total,
                        "command_count": 1,
                        "previewed_batch_prefix": queued_total,
                        "note": "validated against the cumulative pending batch prefix; audited with the real proposal id only if the script completes",
                    }),
                });
                drop(state);
                let value = json!({
                    "ok": true,
                    "mode": "proposal",
                    "state": "pending",
                    "proposal_id": proposal_id,
                    "queued_index": queued_total,
                    "batch_size": queued_total,
                    "preview": compact,
                    "note": "queued in this script's pending proposal batch (validated against the pending batch prefix); the plan file is not changed. The proposal id becomes real only if the script completes.",
                });
                to_dyn(&value)
            }
            crate::spec::CommitMode::Auto => {
                let preview = match self
                    .ctx
                    .preview_single(name, &argv, Some(&script_id), true, "script_preview")
                {
                    Ok(p) => p,
                    Err(e) => return Err(runtime_err(format!("preview audit failed: {e}"))),
                };
                if !preview.ok {
                    let e = preview
                        .error
                        .clone()
                        .unwrap_or_else(|| AgentError::new(codes::LOOP_FAILED, "preview failed"));
                    let mut extra = Map::new();
                    extra.insert("preview".into(), preview.to_tool_json());
                    self.audit_failure("script_commit", name, argv, &e)?;
                    return to_dyn(&err_map_extra(&e, extra));
                }
                match self.ctx.gate_commit(vec![proposed], "script", Some(&script_id), Some(preview.clone())) {
                    Ok(CommitOutcome::Committed {
                        result,
                        preview: pv,
                        after_sha256,
                        affected_ids,
                        register,
                        ..
                    }) => {
                        let mut state = self.lock()?;
                        state.last_auto_preview = Some(pv);
                        let entry = json!({
                            "result": result,
                            "after_sha256": after_sha256,
                            "affected_ids": affected_ids,
                            "register": register,
                        });
                        state.committed.push(entry.clone());
                        drop(state);
                        self.audit_script(
                            "script_commit",
                            name,
                            argv,
                            Some(preview.to_tool_json()),
                            None,
                            true,
                            None,
                            Some(json!({"mode": "auto", "committed": true, "after_sha256": after_sha256})),
                        )
                        .map_err(|e| runtime_err(format!("audit failed: {e}")))?;
                        let value = json!({
                            "ok": true,
                            "mode": "auto",
                            "committed": true,
                            "result": result,
                            "affected_ids": entry["affected_ids"],
                            "register": entry["register"],
                            "after_sha256": after_sha256,
                        });
                        to_dyn(&value)
                    }
                    Ok(CommitOutcome::Proposed(_)) => {
                        Err(runtime_err("internal: auto commit unexpectedly produced a proposal"))
                    }
                    Err(e) => {
                        self.audit_failure("script_commit", name, argv, &e)?;
                        to_dyn(&err_map(&e))
                    }
                }
            }
        }
    }

    fn host_commit_batch(&self, commands: Dynamic) -> Result<Dynamic, Box<EvalAltResult>> {
        let parsed = match parse_commit_batch(&commands, &self.ctx.catalog) {
            Ok(cmds) => cmds,
            Err(e) => {
                let args = json!({"commands": truncate_text(&commands.to_string(), 400)});
                self.audit_failure("script_commit", "exec-batch", args, &e)?;
                return to_dyn(&err_map(&e));
            }
        };
        if parsed.is_empty() {
            let e = AgentError::new(codes::INVALID_ARGS, "commit_batch: empty command list");
            self.audit_failure("script_commit", "exec-batch", json!([]), &e)?;
            return to_dyn(&err_map(&e));
        }
        for c in &parsed {
            if let Err(e) = self.ctx.allowed_command(&c.name) {
                let e = AgentError::new(e.code.as_str(), format!("command '{}': {}", c.name, e.message));
                self.audit_failure("script_commit", "exec-batch", args_json(&parsed), &e)?;
                return to_dyn(&err_map(&e));
            }
        }
        let args_for_audit = args_json(&parsed);
        let n = parsed.len();
        let mode = self.ctx.policy.permissions.commit;
        let script_id = self.script_id().to_string();

        if mode == crate::spec::CommitMode::Never {
            let e = AgentError::new(
                codes::PERMISSION_DENIED,
                format!(
                    "{} has commit policy 'never': commit_batch is refused; use preview() only",
                    self.ctx.policy.actor_label
                ),
            );
            self.audit_failure("script_commit", "exec-batch", args_for_audit, &e)?;
            return to_dyn(&err_map(&e));
        }
        if mode == crate::spec::CommitMode::Confirm {
            let used = self.budget_used()?;
            let pending = self.lock()?.pending.clone();
            let pending_len = pending.len();
            let budget = self.ctx.policy.permissions.max_commands_per_run;
            if used + pending_len + n > budget {
                let e = AgentError::new(
                    codes::BUDGET_EXCEEDED,
                    format!(
                        "command budget exceeded: {used} used + {pending_len} queued + {n} requested > max_commands_per_run ({budget})"
                    ),
                );
                self.audit_failure("script_commit", "exec-batch", args_for_audit, &e)?;
                return to_dyn(&err_map(&e));
            }
            // Preview the cumulative pending batch prefix (previously queued commands + this
            // batch) as one atomic exec-batch preview, so sequential dependencies inside the
            // script resolve and a conflicting batch is refused without changing the queue.
            let mut candidate = pending;
            candidate.extend(parsed.iter().cloned());
            let preview = match self.ctx.preview_batch(&candidate, Some(&script_id), true, "script_preview") {
                Ok(p) => p,
                Err(e) => {
                    self.audit_failure("script_commit", "exec-batch", args_for_audit, &e)?;
                    return to_dyn(&err_map(&e));
                }
            };
            if preview.get("ok").and_then(Value::as_bool) != Some(true) {
                let e = preview
                    .get("error")
                    .cloned()
                    .and_then(|v| serde_json::from_value::<AgentError>(v).ok())
                    .unwrap_or_else(|| {
                        AgentError::new(codes::LOOP_FAILED, "commit_batch preview failed; nothing was queued")
                    });
                let mut extra = Map::new();
                extra.insert("preview".into(), preview.clone());
                self.audit_script(
                    "script_commit",
                    "exec-batch",
                    args_for_audit,
                    Some(preview.clone()),
                    None,
                    false,
                    Some(&e),
                    Some(json!({"queued": false, "previewed_batch_prefix": candidate.len()})),
                )
                .map_err(|er| runtime_err(format!("audit failed: {er}")))?;
                return to_dyn(&err_map_extra(&e, extra));
            }
            let mut state = self.lock()?;
            let proposal_id = self.proposal_id_for_state(&mut state)?;
            state.pending.extend(parsed);
            let queued_total = state.pending.len();
            state.queued_audits.push(QueuedAudit {
                tool: "exec-batch".to_string(),
                args: args_for_audit.clone(),
                preview: Some(preview.clone()),
                detail: json!({
                    "mode": "confirm",
                    "queued_count": n,
                    "queued_total": queued_total,
                    "previewed_batch_prefix": queued_total,
                    "note": "validated against the cumulative pending batch prefix; audited with the real proposal id only if the script completes",
                }),
            });
            drop(state);
            let value = json!({
                "ok": true,
                "mode": "proposal",
                "state": "pending",
                "proposal_id": proposal_id,
                "queued": n,
                "queued_total": queued_total,
                "preview": preview,
                "note": "queued in this script's pending proposal batch (validated against the pending batch prefix); the plan file is not changed. The proposal id becomes real only if the script completes.",
            });
            return to_dyn(&value);
        }
        // commit=auto
        let preview = match self.ctx.preview_batch(&parsed, Some(&script_id), true, "script_preview") {
            Ok(p) => p,
            Err(e) => {
                self.audit_failure("script_commit", "exec-batch", args_for_audit, &e)?;
                return to_dyn(&err_map(&e));
            }
        };
        if preview.get("ok").and_then(Value::as_bool) != Some(true) {
            let e = preview
                .get("error")
                .cloned()
                .and_then(|v| serde_json::from_value::<AgentError>(v).ok())
                .unwrap_or_else(|| AgentError::new(codes::LOOP_FAILED, "commit_batch preview failed"));
            self.audit_failure("script_commit", "exec-batch", args_for_audit, &e)?;
            let mut extra = Map::new();
            extra.insert("preview".into(), preview);
            return to_dyn(&err_map_extra(&e, extra));
        }
        match self.ctx.gate_commit(parsed, "script", Some(&script_id), None) {
            Ok(CommitOutcome::Committed {
                result,
                preview: pv,
                after_sha256,
                affected_ids,
                register,
                ..
            }) => {
                let mut state = self.lock()?;
                state.last_auto_preview = Some(pv);
                let entry = json!({
                    "result": result,
                    "after_sha256": after_sha256,
                    "affected_ids": affected_ids,
                    "register": register,
                });
                state.committed.push(entry.clone());
                drop(state);
                let value = json!({
                    "ok": true,
                    "mode": "auto",
                    "committed": true,
                    "result": result,
                    "affected_ids": affected_ids,
                    "register": register,
                    "after_sha256": after_sha256,
                });
                to_dyn(&value)
            }
            Ok(CommitOutcome::Proposed(_)) => {
                Err(runtime_err("internal: auto commit unexpectedly produced a proposal"))
            }
            Err(e) => {
                self.audit_failure("script_commit", "exec-batch", args_for_audit, &e)?;
                to_dyn(&err_map(&e))
            }
        }
    }

    fn plan_value(&self) -> Result<Value, Box<EvalAltResult>> {
        {
            let state = self.lock()?;
            if let Some(v) = &state.plan_cache {
                return Ok(v.clone());
            }
        }
        let plan = self
            .ctx
            .loop_cli
            .export_json(&self.ctx.workspace, &self.ctx.plan)
            .map_err(|e| runtime_err(format!("plan(): {e}")))?;
        let mut state = self.lock()?;
        state.plan_cache = Some(plan.clone());
        Ok(plan)
    }

    fn report_value(&self) -> Result<String, Box<EvalAltResult>> {
        {
            let state = self.lock()?;
            if let Some(r) = &state.report_cache {
                return Ok(r.clone());
            }
        }
        let report = self
            .ctx
            .loop_cli
            .report(&self.ctx.plan)
            .map_err(|e| runtime_err(format!("report(): {e}")))?;
        let mut state = self.lock()?;
        state.report_cache = Some(report.clone());
        Ok(report)
    }

    fn host_report(&self) -> Result<String, Box<EvalAltResult>> {
        self.report_value()
    }

    fn host_plan(&self) -> Result<Dynamic, Box<EvalAltResult>> {
        let plan = self.plan_value()?;
        to_dyn(&plan)
    }

    fn host_query(&self, key: &str) -> Result<Dynamic, Box<EvalAltResult>> {
        let value: Value = match key {
            "plan_summary" => plan_summary(&self.plan_value()?),
            "report" => Value::String(self.report_value()?),
            "selection" => json!(self.ctx.context.selection),
            "active_space" => match &self.ctx.context.active_space {
                Some(s) => Value::String(s.clone()),
                None => Value::Null,
            },
            "conventions" => match &self.ctx.context.conventions {
                Some(s) => Value::String(s.clone()),
                None => Value::Null,
            },
            "notes" => match &self.ctx.context.notes {
                Some(s) => Value::String(s.clone()),
                None => Value::Null,
            },
            "recent_proposals" => {
                let all = self
                    .ctx
                    .proposals
                    .list()
                    .map_err(|e| runtime_err(format!("query('recent_proposals'): {e}")))?;
                let summaries: Vec<Value> = all
                    .iter()
                    .rev()
                    .take(5)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(|p| serde_json::to_value(p.summary()).unwrap_or(Value::Null))
                    .collect();
                Value::Array(summaries)
            }
            other => {
                return Err(runtime_err(format!(
                    "query: unknown key '{other}' (known: plan_summary, report, selection, active_space, conventions, notes, recent_proposals)"
                )))
            }
        };
        to_dyn(&value)
    }

    fn append_output(&self, text: &str) {
        const MARKER: &str = "\n…[truncated]";
        if let Ok(mut state) = self.state.lock() {
            if state.output_truncated {
                return;
            }
            let remaining = MAX_SCRIPT_OUTPUT_BYTES.saturating_sub(state.output.len());
            if text.len() <= remaining {
                state.output.push_str(text);
            } else {
                // Reserve room for the marker inside the cap and cut any partial char cleanly.
                let keep = MAX_SCRIPT_OUTPUT_BYTES.saturating_sub(MARKER.len());
                let mut end = keep.min(state.output.len());
                while end > 0 && !state.output.is_char_boundary(end) {
                    end -= 1;
                }
                state.output.truncate(end);
                state.output.push_str(MARKER);
                state.output_truncated = true;
            }
        }
    }
}

fn args_json(commands: &[ProposedCommand]) -> Value {
    json!({
        "commands": commands
            .iter()
            .map(|c| json!({"name": c.name, "args": c.args}))
            .collect::<Vec<_>>()
    })
}

/// Parse `commit_batch`'s argument (array of `{name, args}` maps, name strings, or a JSON string)
/// into validated proposed commands. Versions come from the catalog.
fn parse_commit_batch(commands: &Dynamic, catalog: &CommandCatalog) -> Result<Vec<ProposedCommand>, AgentError> {
    let value = if commands.clone().try_cast::<String>().is_some()
        || commands.clone().try_cast::<rhai::ImmutableString>().is_some()
    {
        let text = commands.to_string();
        let text = text.trim();
        if text.is_empty() {
            return Err(AgentError::new(codes::INVALID_ARGS, "commit_batch: empty command list"));
        }
        serde_json::from_str::<Value>(text).map_err(|e| {
            AgentError::new(codes::INVALID_ARGS, format!("commit_batch: argument string is not valid JSON: {e}"))
        })?
    } else {
        value_to_json(commands).map_err(|e| AgentError::new(codes::INVALID_ARGS, format!("commit_batch: {e}")))?
    };
    let arr = value.as_array().ok_or_else(|| {
        AgentError::new(codes::INVALID_ARGS, "commit_batch expects an array of commands")
    })?;
    if arr.len() > 10_000 {
        return Err(AgentError::new(codes::INVALID_ARGS, "commit_batch: at most 10000 commands"));
    }
    let mut out = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        let (name, args, version_opt) = match item {
            Value::String(s) => (s.clone(), json!({}), None),
            Value::Object(obj) => {
                for key in obj.keys() {
                    if !matches!(key.as_str(), "name" | "args" | "version") {
                        return Err(AgentError::new(
                            codes::INVALID_ARGS,
                            format!("commit_batch[{i}]: unknown key '{key}' (allowed: name, args, version)"),
                        ));
                    }
                }
                let name = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        AgentError::new(codes::INVALID_ARGS, format!("commit_batch[{i}]: missing string 'name'"))
                    })?
                    .to_string();
                let args = obj.get("args").cloned().unwrap_or_else(|| json!({}));
                if !args.is_object() {
                    return Err(AgentError::new(
                        codes::INVALID_ARGS,
                        format!("commit_batch[{i}]: 'args' must be a map/object"),
                    ));
                }
                let version = match obj.get("version") {
                    None | Some(Value::Null) => None,
                    Some(Value::Number(n)) => Some(n.as_u64().ok_or_else(|| {
                        AgentError::new(codes::INVALID_ARGS, format!("commit_batch[{i}]: version must be a positive integer"))
                    })?),
                    Some(_) => {
                        return Err(AgentError::new(
                            codes::INVALID_ARGS,
                            format!("commit_batch[{i}]: version must be a positive integer"),
                        ))
                    }
                };
                (name, args, version)
            }
            _ => {
                return Err(AgentError::new(
                    codes::INVALID_ARGS,
                    format!("commit_batch[{i}]: each command must be a map like #{{ name: \"...\", args: #{{...}} }} or a command name string"),
                ))
            }
        };
        let info = catalog.find(&name).ok_or_else(|| {
            AgentError::new(codes::UNKNOWN_COMMAND, format!("unknown command '{name}'"))
        })?;
        if let Some(v) = version_opt {
            if v != info.version as u64 {
                return Err(AgentError::new(
                    codes::INVALID_ARGS,
                    format!(
                        "commit_batch[{i}]: command '{name}' version {v} does not match catalog version {}",
                        info.version
                    ),
                ));
            }
        }
        out.push(ProposedCommand {
            name,
            version: info.version,
            args,
        });
    }
    Ok(out)
}

/// Run `source` as a sandboxed Rhai script under `ctx`'s policy. Never panics; every failure is
/// a typed `AgentError` in the returned outcome (and audit records are appended).
pub fn run_script(ctx: &ToolContext, source: &str, label: &str) -> ScriptOutcome {
    let serial = SCRIPT_SERIAL.fetch_add(1, Ordering::SeqCst) + 1;
    let token = crate::util::sanitize_token(label, "script");
    let script_id = format!("{token}#{serial}");
    // Code mode is gated on permissions.read: even if a ToolContext/policy is constructed
    // directly (outside spec validation), a read=false actor cannot run a script at all, so no
    // plan()/report()/preview()/commit() host call can leak plan data.
    if !ctx.policy.permissions.read {
        let err = AgentError::new(
            codes::PERMISSION_DENIED,
            format!(
                "{} has permissions.read=false: code mode is refused (scripts can read catalog/plan/report); the script was not run",
                ctx.policy.actor_label
            ),
        );
        let _ = ctx.audit.log(
            AuditDraft::new(&ctx.session, &ctx.policy.actor_label, "script_end")
                .tool(label)
                .args(json!({}))
                .script(&script_id)
                .ok(false)
                .error(&err)
                .detail(json!({"refused": true, "reason": "permissions.read=false", "operations": 0})),
        );
        return ScriptOutcome {
            ok: false,
            output: String::new(),
            output_truncated: false,
            value: None,
            error: Some(err),
            proposal: None,
            committed: Vec::new(),
            preview: None,
            operations: 0,
            script_id,
        };
    }
    let max_ops = ctx.policy.permissions.max_script_ops;
    let timeout_ms = ctx.policy.permissions.timeout_ms;
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let ops_seen = Arc::new(AtomicU64::new(0));

    let state = Arc::new(Mutex::new(ScriptState {
        script_name: label.to_string(),
        pending: Vec::new(),
        proposal_seq: None,
        queued_audits: Vec::new(),
        committed: Vec::new(),
        last_auto_preview: None,
        plan_cache: None,
        report_cache: None,
        output: String::new(),
        output_truncated: false,
        value: None,
    }));

    let finish_error = |ctx: &ToolContext, state: &Arc<Mutex<ScriptState>>, script_id: &str, err: AgentError, ops: u64, audit_event_ok: bool| -> ScriptOutcome {
        let (output, output_truncated, pending_len, committed_len) = {
            match state.lock() {
                Ok(s) => (s.output.clone(), s.output_truncated, s.pending.len(), s.committed.len()),
                Err(_) => (String::new(), false, 0, 0),
            }
        };
        let (committed, preview) = {
            match state.lock() {
                Ok(s) => (s.committed.clone(), s.last_auto_preview.clone()),
                Err(_) => (Vec::new(), None),
            }
        };
        // Queued confirm-mode commits never became a proposal: flush their buffered audit
        // records without a proposal id and marked discarded, then record the failed end.
        let _ = flush_queued_audits(ctx, state, script_id, None, true);
        let tool_label = label_of(state, script_id);
        let _ = ctx.audit.log(
            AuditDraft::new(&ctx.session, &ctx.policy.actor_label, "script_end")
                .tool(&tool_label)
                .args(json!({}))
                .script(script_id)
                .ok(audit_event_ok)
                .error(&err)
                .detail(json!({
                    "operations": ops,
                    "queued_commands_discarded": pending_len,
                    "auto_committed_batches": committed_len,
                    "output_bytes": output.len(),
                })),
        );
        ScriptOutcome {
            ok: false,
            output,
            output_truncated,
            value: None,
            error: Some(err),
            proposal: None,
            committed,
            preview,
            operations: ops,
            script_id: script_id.to_string(),
        }
    };

    if source.len() > MAX_SCRIPT_SOURCE_BYTES {
        let err = AgentError::new(
            codes::SCRIPT_ERROR,
            format!("script source is {} bytes; the limit is {MAX_SCRIPT_SOURCE_BYTES}", source.len()),
        );
        return finish_error(ctx, &state, &script_id, err, 0, false);
    }

    // Audit script start before any host function can run.
    let start_audit = ctx.audit.log(
        AuditDraft::new(&ctx.session, &ctx.policy.actor_label, "script_start")
            .tool(label)
            .args(json!({
                "bytes": source.len(),
                "sha256": sha256_hex(source.as_bytes()),
                "commit_policy": ctx.policy.permissions.commit.as_str(),
                "max_script_ops": max_ops,
                "timeout_ms": timeout_ms,
            }))
            .script(&script_id)
            .ok(true),
    );
    if let Err(e) = start_audit {
        return finish_error(ctx, &state, &script_id, e, 0, false);
    }

    let mut engine = Engine::new();
    // Rhai's language-core package registers `sleep` (blocks the thread) even with `no_time`
    // and an `exit` early-return. Shadow both with typed refusals so the sandbox exposes no
    // blocking/clock or exit API at all.
    engine.register_fn(
        "sleep",
        |_seconds: i64| -> Result<(), Box<EvalAltResult>> {
            Err(runtime_err(
                "sleep() is not available in the code-mode sandbox: there is no clock or blocking API",
            ))
        },
    );
    engine.register_fn(
        "sleep",
        |_seconds: f64| -> Result<(), Box<EvalAltResult>> {
            Err(runtime_err(
                "sleep() is not available in the code-mode sandbox: there is no clock or blocking API",
            ))
        },
    );
    engine.register_fn(
        "exit",
        |_value: Dynamic| -> Result<(), Box<EvalAltResult>> {
            Err(runtime_err(
                "exit() is not available in the code-mode sandbox: a script ends by returning a value",
            ))
        },
    );
    engine.register_fn("exit", || -> Result<(), Box<EvalAltResult>> {
        Err(runtime_err(
            "exit() is not available in the code-mode sandbox: a script ends by returning a value",
        ))
    });
    // Note: Rhai's `eval("...")` is a parser-level construct, not a registered function; it
    // evaluates Rhai source inside the SAME sandboxed engine (same disabled modules, no added
    // host functions, same operation/time/cancel limits), so it cannot reach the OS.
    engine
        .set_max_operations(max_ops)
        .set_max_call_levels(32)
        .set_max_expr_depths(48, 24)
        .set_max_string_size(1_000_000)
        .set_max_array_size(10_000)
        .set_max_map_size(10_000)
        .set_max_variables(256);

    {
        let cancel: Arc<AtomicBool> = ctx.cancel.clone();
        let ops = ops_seen.clone();
        engine.on_progress(move |operations| {
            ops.store(operations, Ordering::SeqCst);
            if cancel.load(Ordering::SeqCst) {
                Some(Dynamic::from(CANCEL_TAG))
            } else if Instant::now() >= deadline {
                Some(Dynamic::from(TIMEOUT_TAG))
            } else {
                None
            }
        });
    }

    let host = Arc::new(ScriptHost {
        ctx: ctx.clone(),
        state: state.clone(),
        script_id: script_id.clone(),
    });

    {
        let h = host.clone();
        engine.on_print(move |s| h.append_output(&format!("{s}\n")));
        let h = host.clone();
        engine.on_debug(move |s, _source, _pos| h.append_output(&format!("{s}\n")));
    }

    // --- host functions (the only effects a script can have) ---------------------------------
    {
        let h = host.clone();
        engine.register_fn("catalog", move || -> Result<Dynamic, Box<EvalAltResult>> {
            h.host_catalog()
        });
    }
    {
        let h = host.clone();
        engine.register_fn("preview", move |name: String, args: Dynamic| -> Result<Dynamic, Box<EvalAltResult>> {
            h.host_preview(&name, Some(args))
        });
        let h = host.clone();
        engine.register_fn("preview", move |name: String| -> Result<Dynamic, Box<EvalAltResult>> {
            h.host_preview(&name, None)
        });
    }
    {
        let h = host.clone();
        engine.register_fn("commit", move |name: String, args: Dynamic| -> Result<Dynamic, Box<EvalAltResult>> {
            h.host_commit(&name, Some(args))
        });
        let h = host.clone();
        engine.register_fn("commit", move |name: String| -> Result<Dynamic, Box<EvalAltResult>> {
            h.host_commit(&name, None)
        });
    }
    {
        let h = host.clone();
        engine.register_fn("commit_batch", move |commands: Dynamic| -> Result<Dynamic, Box<EvalAltResult>> {
            h.host_commit_batch(commands)
        });
    }
    {
        let h = host.clone();
        engine.register_fn("report", move || -> Result<String, Box<EvalAltResult>> {
            h.host_report()
        });
        let h = host.clone();
        engine.register_fn("plan", move || -> Result<Dynamic, Box<EvalAltResult>> {
            h.host_plan()
        });
        let h = host.clone();
        engine.register_fn("query", move |key: String| -> Result<Dynamic, Box<EvalAltResult>> {
            h.host_query(&key)
        });
    }
    engine.register_fn("json_parse", |text: String| -> Result<Dynamic, Box<EvalAltResult>> {
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| runtime_err(format!("json_parse: invalid JSON: {e}")))?;
        to_dyn(&value)
    });
    engine.register_fn("json_stringify", |value: Dynamic| -> Result<String, Box<EvalAltResult>> {
        let v = value_to_json(&value).map_err(runtime_err)?;
        serde_json::to_string(&v).map_err(|e| runtime_err(format!("json_stringify: {e}")))
    });

    // --- evaluate ---------------------------------------------------------------------------
    let eval_result: Result<Dynamic, Box<EvalAltResult>> = engine.eval::<Dynamic>(source);
    let operations = ops_seen.load(Ordering::SeqCst).max(1);

    let mut error: Option<AgentError> = None;
    match eval_result {
        Ok(value) => {
            let converted = if value.is_unit() {
                None
            } else {
                match value_to_json(&value) {
                    Ok(v) => {
                        let compact = serde_json::to_string(&v).unwrap_or_default();
                        if compact.len() > MAX_SCRIPT_VALUE_BYTES {
                            Some(json!({
                                "truncated": true,
                                "original_bytes": compact.len(),
                                "note": "result exceeded the tool-result bound; this is not the full value",
                                "preview": truncate_text(&compact, MAX_SCRIPT_VALUE_BYTES),
                            }))
                        } else {
                            Some(v)
                        }
                    }
                    Err(msg) => {
                        error = Some(AgentError::new(
                            codes::SCRIPT_ERROR,
                            format!("script result cannot be represented as JSON: {msg}"),
                        ));
                        None
                    }
                }
            };
            if let Ok(mut s) = state.lock() {
                s.value = converted;
            }
        }
        Err(err) => {
            let mapped = classify_eval_error(&err, max_ops, timeout_ms, ctx.cancel.load(Ordering::SeqCst));
            error = Some(mapped);
        }
    }

    if let Some(err) = error {
        return finish_error(ctx, &state, &script_id, err, operations, false);
    }

    // --- finalize queued commits into ONE proposal (confirm mode) ----------------------------
    let (pending, proposal_seq, committed, last_auto_preview, output, output_truncated, value) = {
        match state.lock() {
            Ok(s) => (
                s.pending.clone(),
                s.proposal_seq,
                s.committed.clone(),
                s.last_auto_preview.clone(),
                s.output.clone(),
                s.output_truncated,
                s.value.clone(),
            ),
            Err(_) => {
                let err = AgentError::new(codes::SCRIPT_ERROR, "script state lock poisoned");
                return finish_error(ctx, &state, &script_id, err, operations, false);
            }
        }
    };

    let mut proposal: Option<Proposal> = None;
    let mut preview: Option<Value> = last_auto_preview.clone();
    if !pending.is_empty() {
        // Validate and preview the whole batch atomically in memory.
        let batch_preview = match ctx.preview_batch(&pending, Some(&script_id), true, "script_preview") {
            Ok(p) => p,
            Err(e) => {
                let err = AgentError::new(
                    e.code.as_str(),
                    format!("script completed but its queued command batch could not be previewed: {}", e.message),
                );
                return finish_error(ctx, &state, &script_id, err, operations, false);
            }
        };
        if batch_preview.get("ok").and_then(Value::as_bool) != Some(true) {
            let reason = batch_preview
                .get("error")
                .cloned()
                .and_then(|v| serde_json::from_value::<AgentError>(v).ok())
                .map(|e| e.message)
                .unwrap_or_else(|| "batch preview failed".to_string());
            let err = AgentError::new(
                codes::LOOP_FAILED,
                format!("script completed but its queued command batch failed preview: {reason}; no proposal was created"),
            );
            return finish_error(ctx, &state, &script_id, err, operations, false);
        }
        let seq = match proposal_seq {
            Some(s) => s,
            None => {
                let err = AgentError::new(codes::SCRIPT_ERROR, "internal: queued commands without a proposal sequence");
                return finish_error(ctx, &state, &script_id, err, operations, false);
            }
        };
        let base_sha = match sha256_file(&ctx.plan) {
            Ok(h) => h,
            Err(e) => return finish_error(ctx, &state, &script_id, e, operations, false),
        };
        let id = ProposalStore::proposal_id(&ctx.session, seq);
        let record = Proposal {
            id: id.clone(),
            agent_id: ctx.policy.actor_id.clone(),
            session: ctx.session.clone(),
            seq,
            created_at: rfc3339_now(),
            actor: ctx.policy.actor_label.clone(),
            actor_kind: ctx.policy.actor_kind.clone(),
            plan: ctx.plan.display().to_string(),
            source: "script".to_string(),
            script: Some(script_id.clone()),
            commands: pending.clone(),
            preview: batch_preview.clone(),
            base_sha256: base_sha.clone(),
            state: ProposalState::Pending,
            accepted: None,
            rejected: None,
        };
        if let Err(e) = ctx.proposals.add(record.clone()) {
            return finish_error(ctx, &state, &script_id, e, operations, false);
        }
        {
            match ctx.counters.lock() {
                Ok(mut c) => {
                    c.commands += pending.len();
                    c.proposals.push(id.clone());
                }
                Err(_) => {
                    let err = AgentError::new(codes::IO, "counter lock poisoned");
                    return finish_error(ctx, &state, &script_id, err, operations, false);
                }
            }
        }
        // The proposal now exists: flush the buffered queued-commit audit records with the real
        // proposal id, then audit the proposal itself (mirrors the gate's proposal record).
        preview = Some(batch_preview.clone());
        proposal = Some(record);
        let mut audit_err: Option<AgentError> = None;
        if let Err(e) = flush_queued_audits(ctx, &state, &script_id, Some(&id), false) {
            audit_err = Some(AgentError::new(
                codes::IO,
                format!("proposal '{}' was recorded but auditing its queued commits failed: {}", id, e.message),
            ));
        }
        if audit_err.is_none() {
            let audit_res = ctx.audit.log(
                AuditDraft::new(&ctx.session, &ctx.policy.actor_label, "proposal")
                    .tool("proposals")
                    .args(args_json(&pending))
                    .preview(batch_preview.clone())
                    .proposal_id(&id)
                    .script(&script_id)
                    .ok(true)
                    .detail(json!({
                        "state": "pending",
                        "source": "script",
                        "command_count": pending.len(),
                        "base_sha256": base_sha,
                        "note": "one proposal queued by a code-mode script; plan file not changed",
                    })),
            );
            if let Err(e) = audit_res {
                audit_err = Some(AgentError::new(
                    codes::IO,
                    format!("proposal '{}' was recorded but auditing it failed: {}", id, e.message),
                ));
            }
        }
        if let Some(err) = audit_err {
            // The proposal already exists; report the audit failure honestly and keep the
            // proposal in the outcome so the caller/event stream still sees it.
            let _ = ctx.audit.log(
                AuditDraft::new(&ctx.session, &ctx.policy.actor_label, "script_end")
                    .tool(label)
                    .args(json!({}))
                    .script(&script_id)
                    .proposal_id(&id)
                    .ok(false)
                    .error(&err)
                    .detail(json!({"operations": operations, "queued_commands": pending.len()})),
            );
            return ScriptOutcome {
                ok: false,
                output,
                output_truncated,
                value: None,
                error: Some(err),
                proposal,
                committed,
                preview,
                operations,
                script_id: script_id.clone(),
            };
        }
    }

    let queued_commands = pending.len();
    let proposal_id = proposal.as_ref().map(|p| p.id.clone());
    let end_audit = {
        let mut draft = AuditDraft::new(&ctx.session, &ctx.policy.actor_label, "script_end")
            .tool(label)
            .args(json!({}))
            .script(&script_id)
            .ok(true)
            .detail(json!({
                "operations": operations,
                "queued_commands": queued_commands,
                "auto_committed_batches": committed.len(),
                "output_bytes": output.len(),
                "output_truncated": output_truncated,
            }));
        if let Some(id) = &proposal_id {
            draft = draft.proposal_id(id);
        }
        ctx.audit.log(draft)
    };
    if let Err(e) = end_audit {
        // Report the audit failure; the proposal (if any) already exists and stays pending, so
        // keep it in the outcome instead of dropping it.
        let err = AgentError::new(
            codes::IO,
            format!("script finished but its audit record could not be written: {}", e.message),
        );
        return ScriptOutcome {
            ok: false,
            output,
            output_truncated,
            value: None,
            error: Some(err),
            proposal,
            committed,
            preview,
            operations,
            script_id: script_id.clone(),
        };
    }

    ScriptOutcome {
        ok: true,
        output,
        output_truncated,
        value,
        error: None,
        proposal,
        committed,
        preview,
        operations,
        script_id,
    }
}

fn label_of(state: &Arc<Mutex<ScriptState>>, fallback: &str) -> String {
    state
        .lock()
        .ok()
        .map(|s| s.script_name.clone())
        .unwrap_or_else(|| fallback.to_string())
}

fn classify_eval_error(err: &EvalAltResult, max_ops: u64, timeout_ms: u64, cancelled: bool) -> AgentError {
    match err {
        EvalAltResult::ErrorTooManyOperations(_) => AgentError::new(
            codes::BUDGET_EXCEEDED,
            format!("script exceeded the operation budget (max_script_ops = {max_ops})"),
        ),
        EvalAltResult::ErrorTerminated(value, _) => {
            let tag = value.to_string();
            if tag.contains(CANCEL_TAG) || cancelled {
                AgentError::new(codes::CANCELLED, "script cancelled")
            } else if tag.contains(TIMEOUT_TAG) {
                AgentError::new(
                    codes::TIMEOUT,
                    format!("script exceeded the time budget (timeout_ms = {timeout_ms})"),
                )
            } else {
                AgentError::new(
                    codes::SCRIPT_ERROR,
                    format!("script was terminated by the host: {}", truncate_text(&tag, 200)),
                )
            }
        }
        other => AgentError::new(codes::SCRIPT_ERROR, format!("script error: {other}")),
    }
}
