//! The agent runtime: `AgentSession` and the tool-call loop.
//!
//! `AgentSession::spawn` validates the spec against the live catalog, opens the audit log and
//! proposal store, builds the tool surface and context, and runs a provider in a bounded loop.
//! Events: `session`, `context`, `text`, `tool_call`, `preview`, `proposal`, `commit`,
//! `tool_result`, `error`, `done`.

use crate::audit::{AuditDraft, AuditLog};
use crate::catalog::{resolve_loop_exe, CommandCatalog};
use crate::context::{
    build_context, load_context_texts, render_context_bounded, SessionContext, MAX_CONTEXT_BYTES,
};
use crate::error::{codes, AgentError, AgentResult};
use crate::loop_cli::LoopCli;
use crate::proposals::{
    default_audit_path, default_proposals_path, Proposal, ProposalStore,
};
use crate::provider::{ChatMessage, CompletionRequest, ModelProvider};
use crate::spec::AgentSpec;
use crate::tools::{build_tool_surface, AgentPolicy, ToolContext, ToolSpec};
use crate::util::{bound_json, sha256_file, truncate_text};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Maximum bytes of tool result content sent back to the model in one tool message.
pub const MAX_MODEL_TOOL_RESULT_BYTES: usize = 32_000;
/// Maximum bytes of a tool result embedded in a streamed `tool_result` event.
pub const MAX_EVENT_TOOL_RESULT_BYTES: usize = 8_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    Session {
        session: String,
        agent: String,
        plan: String,
        provider: String,
    },
    Context {
        bytes: usize,
        #[serde(default)]
        truncated: bool,
    },
    Text {
        text: String,
    },
    ToolCall {
        step: u32,
        call_id: String,
        tool: String,
        args: Value,
    },
    Preview {
        tool: String,
        name: String,
        preview: Value,
    },
    Proposal {
        proposal: Proposal,
    },
    Commit {
        tool: String,
        name: String,
        result: Value,
        after_sha256: String,
    },
    ToolResult {
        call_id: String,
        tool: String,
        ok: bool,
        result: Value,
    },
    Error {
        error: AgentError,
        fatal: bool,
    },
    Done {
        ok: bool,
        summary: RunSummary,
    },
}

impl AgentEvent {
    pub fn event_type(&self) -> &'static str {
        match self {
            AgentEvent::Session { .. } => "session",
            AgentEvent::Context { .. } => "context",
            AgentEvent::Text { .. } => "text",
            AgentEvent::ToolCall { .. } => "tool_call",
            AgentEvent::Preview { .. } => "preview",
            AgentEvent::Proposal { .. } => "proposal",
            AgentEvent::Commit { .. } => "commit",
            AgentEvent::ToolResult { .. } => "tool_result",
            AgentEvent::Error { .. } => "error",
            AgentEvent::Done { .. } => "done",
        }
    }

    /// Serialize with a leading `seq` field for JSONL streams.
    pub fn to_stream_value(&self, seq: u64) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or_else(|_| json!({"type": "error"}));
        if let Some(obj) = v.as_object_mut() {
            obj.insert("seq".to_string(), json!(seq));
        }
        v
    }
}

/// Counters and stop reason for one run.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RunSummary {
    pub steps: u32,
    pub tool_calls: usize,
    pub commands_queued: usize,
    pub auto_committed: usize,
    pub proposal_ids: Vec<String>,
    pub tokens_used: u64,
    pub plan_changed: bool,
    /// Plan file hash before the run. Only computed when `permissions.read` is true; omitted
    /// from serialized summaries (Done event / JSONL / reports) otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_before_sha256: Option<String>,
    /// Plan file hash after the run. Only computed when `permissions.read` is true; omitted
    /// from serialized summaries (Done event / JSONL / reports) otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_after_sha256: Option<String>,
    pub stop_reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_message: Option<String>,
}

/// Outcome of accepting a completed run's proposals (`--allow-commit`).
#[derive(Debug, Clone)]
pub struct RunAcceptance {
    pub accepted: Vec<crate::proposals::AcceptOutcome>,
    pub failures: Vec<(String, AgentError)>,
}

/// What `run` / `run_streaming` returns.
#[derive(Debug, Clone)]
pub struct RunReport {
    pub events: Vec<AgentEvent>,
    pub ok: bool,
    pub summary: RunSummary,
}

impl RunReport {
    /// Whether proposals created by this run are eligible for the human's standing
    /// `--allow-commit` approval. Only a run that completed successfully (`ok` and stop reason
    /// `completed`) qualifies; a failed, budget-exceeded, timed-out or cancelled run never
    /// auto-accepts anything — its proposals (if any) stay pending for explicit human decision.
    pub fn accept_eligible(&self) -> bool {
        self.ok && self.summary.stop_reason == "completed"
    }

    pub fn texts(&self) -> Vec<String> {
        self.events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::Text { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn proposals(&self) -> Vec<Proposal> {
        self.events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::Proposal { proposal } => Some(proposal.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn errors(&self) -> Vec<(AgentError, bool)> {
        self.events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::Error { error, fatal } => Some((error.clone(), *fatal)),
                _ => None,
            })
            .collect()
    }
}

/// Session configuration (paths, session id, initial context). Use [`SessionConfig::new`].
#[derive(Debug, Clone)]
pub struct SessionConfig {
    /// Session workspace (defaults to the plan's directory in the CLI).
    pub workspace: PathBuf,
    /// The plan file (must exist).
    pub plan: PathBuf,
    /// Session id token (used in audit and proposal ids).
    pub session_id: String,
    /// Initial context (CLI fills selection/active space/conventions/notes).
    pub context: SessionContext,
    /// `scarpa-loop` executable; `None` discovers it.
    pub loop_exe: Option<PathBuf>,
    /// Audit log path; `None` uses `<workspace>/.scarpa-agent/audit.jsonl`.
    pub audit_path: Option<PathBuf>,
    /// Proposal store path; `None` uses `<workspace>/.scarpa-agent/proposals.json`.
    pub proposals_path: Option<PathBuf>,
}

impl SessionConfig {
    pub fn new(workspace: impl Into<PathBuf>, plan: impl Into<PathBuf>, session_id: impl Into<String>) -> SessionConfig {
        SessionConfig {
            workspace: workspace.into(),
            plan: plan.into(),
            session_id: session_id.into(),
            context: SessionContext::default(),
            loop_exe: None,
            audit_path: None,
            proposals_path: None,
        }
    }
}

/// The agent runtime session. Public API for SDK users, plugins, the UI and the CLI.
pub struct AgentSession {
    pub spec: AgentSpec,
    pub config: SessionConfig,
    pub catalog: Arc<CommandCatalog>,
    pub tools: Vec<ToolSpec>,
    pub ctx: ToolContext,
    pub session_id: String,
    provider: Box<dyn ModelProvider>,
    cancel: Arc<AtomicBool>,
}

impl AgentSession {
    /// Core constructor: caller supplies the catalog and provider. Validates the spec against
    /// the catalog, canonicalizes paths, opens audit + proposal store and builds the tool list.
    pub fn spawn_with(
        spec: AgentSpec,
        mut config: SessionConfig,
        provider: Box<dyn ModelProvider>,
        catalog: Arc<CommandCatalog>,
    ) -> AgentResult<AgentSession> {
        spec.validate_against(&catalog)?;
        if !crate::spec::is_token(&config.session_id) {
            return Err(AgentError::new(
                codes::INVALID_ARGS,
                "session id must be a token (letters, digits, '_', '-', '.', '#') of at most 64 characters",
            ));
        }
        if !config.plan.is_file() {
            return Err(AgentError::new(
                codes::IO,
                format!("plan file '{}' does not exist", config.plan.display()),
            ));
        }
        let plan = crate::util::normalize_path(&std::fs::canonicalize(&config.plan).map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("cannot resolve plan '{}': {e}", config.plan.display()),
            )
        })?);
        if !config.workspace.exists() {
            return Err(AgentError::new(
                codes::IO,
                format!("workspace '{}' does not exist", config.workspace.display()),
            ));
        }
        let workspace = crate::util::normalize_path(&std::fs::canonicalize(&config.workspace).map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("cannot resolve workspace '{}': {e}", config.workspace.display()),
            )
        })?);
        let loop_exe = resolve_loop_exe(config.loop_exe.as_deref())?;
        let audit_path = config
            .audit_path
            .clone()
            .unwrap_or_else(|| default_audit_path(&workspace));
        let proposals_path = config
            .proposals_path
            .clone()
            .unwrap_or_else(|| default_proposals_path(&workspace));
        let audit = AuditLog::open(&audit_path)?;
        let proposals = ProposalStore::open(&proposals_path)?;
        let cancel = Arc::new(AtomicBool::new(false));
        let loop_cli = LoopCli::new(
            loop_exe,
            Duration::from_millis(spec.permissions.timeout_ms),
            Some(cancel.clone()),
        );
        let policy = AgentPolicy::from_spec(&spec);
        let ctx = ToolContext::new(
            policy,
            plan.clone(),
            workspace.clone(),
            loop_cli,
            catalog.clone(),
            audit,
            proposals,
            config.session_id.clone(),
            config.context.clone(),
            cancel.clone(),
        );
        let tools = build_tool_surface(&spec, &catalog)?;
        config.workspace = workspace;
        config.plan = plan;
        let session_id = config.session_id.clone();
        Ok(AgentSession {
            spec,
            config,
            catalog,
            tools,
            ctx,
            session_id,
            provider,
            cancel,
        })
    }

    /// Convenience constructor per the design doc's `AgentSession::spawn(spec, workspace, plan)`:
    /// discovers `scarpa-loop`, loads the catalog and uses default audit/proposal paths.
    pub fn spawn(
        spec: AgentSpec,
        workspace: &Path,
        plan: &Path,
        session_id: &str,
        provider: Box<dyn ModelProvider>,
    ) -> AgentResult<AgentSession> {
        let exe = resolve_loop_exe(None)?;
        let catalog = Arc::new(CommandCatalog::load_from_exe(&exe)?);
        let mut config = SessionConfig::new(workspace, plan, session_id);
        config.loop_exe = Some(exe);
        Self::spawn_with(spec, config, provider, catalog)
    }

    /// A handle that cancels the run at the next check (between model calls, tool calls, script
    /// progress ticks and subprocess polls). A blocking provider HTTP call is bounded by its own
    /// timeout; cancellation is observed when it returns.
    pub fn cancel_handle(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// Accept the proposals created by a completed run on behalf of the invoking human
    /// (`--allow-commit`). Only runs where [`RunReport::accept_eligible`] is true are eligible:
    /// a failed, budget-exceeded, timed-out or cancelled run returns `RunFailed` and changes
    /// nothing (no accept calls are made; proposals stay pending and the plan is untouched).
    /// Proposals are accepted in creation order through the normal accept path; per-proposal
    /// failures (for example a later proposal that became stale because an earlier one changed
    /// the plan) are reported in [`RunAcceptance::failures`].
    pub fn accept_run_proposals(
        &self,
        report: &RunReport,
        plan_override: Option<&Path>,
        approver: &str,
    ) -> AgentResult<RunAcceptance> {
        if !report.accept_eligible() {
            return Err(AgentError::new(
                codes::RUN_FAILED,
                format!(
                    "the run did not complete successfully (stop={}); --allow-commit is skipped, nothing was accepted and the plan was not changed{}",
                    report.summary.stop_reason,
                    if report.summary.proposal_ids.is_empty() {
                        String::new()
                    } else {
                        format!(
                            "; pending proposal(s) stay pending: {}",
                            report.summary.proposal_ids.join(", ")
                        )
                    }
                ),
            ));
        }
        let mut accepted = Vec::new();
        let mut failures = Vec::new();
        for id in &report.summary.proposal_ids {
            match self.ctx.proposals.accept(
                id,
                plan_override,
                approver,
                &self.ctx.loop_cli,
                &self.ctx.audit,
            ) {
                Ok(out) => accepted.push(out),
                Err(e) => failures.push((id.clone(), e)),
            }
        }
        Ok(RunAcceptance { accepted, failures })
    }

    /// Fill `context.notes` from the spec's `memory.project_notes` and the plan-adjacent
    /// conventions file if the context does not already carry them (host-side file reads).
    pub fn load_context_texts(&self, ctx: &mut SessionContext, conventions_file: Option<&Path>) -> AgentResult<()> {
        let (conv, notes) = load_context_texts(&self.config.workspace, &self.config.plan, &self.spec, conventions_file)?;
        if ctx.conventions.is_none() {
            ctx.conventions = conv;
        }
        if ctx.notes.is_none() {
            ctx.notes = notes;
        }
        Ok(())
    }

    fn emit(events: &mut Vec<AgentEvent>, sink: &mut dyn FnMut(&AgentEvent), event: AgentEvent) {
        sink(&event);
        events.push(event);
    }

    /// Run the model/tool loop, collecting all events.
    pub fn run(&mut self, prompt: &str, context: &SessionContext) -> RunReport {
        self.run_streaming(prompt, context, &mut |_| {})
    }

    /// Run the model/tool loop, calling `sink` for every event as it happens.
    pub fn run_streaming(
        &mut self,
        prompt: &str,
        context: &SessionContext,
        sink: &mut dyn FnMut(&AgentEvent),
    ) -> RunReport {
        let mut events: Vec<AgentEvent> = Vec::new();
        let mut summary = RunSummary::default();
        let mut fatal: Option<AgentError> = None;

        self.ctx.context = context.clone();
        let started = Instant::now();
        let timeout = Duration::from_millis(self.spec.permissions.timeout_ms);
        let deadline = started + timeout;
        let mut steps: u32 = 0;
        let mut tokens_used: u64 = 0;

        // With permissions.read=false the plan bytes are never opened or hashed at all: no
        // before/after hashes, no plan_changed, and the Done summary omits both fields entirely.
        let read_permitted = self.spec.permissions.read;
        let plan_before = if read_permitted {
            sha256_file(&self.config.plan).ok()
        } else {
            None
        };
        summary.plan_before_sha256 = plan_before.clone();

        Self::emit(
            &mut events,
            sink,
            AgentEvent::Session {
                session: self.session_id.clone(),
                agent: self.spec.id.clone(),
                plan: self.config.plan.display().to_string(),
                provider: self.provider.name().to_string(),
            },
        );

        // Build the bounded context. With permissions.read=false no plan-derived data is read
        // at all: export-json/report are not invoked, no proposal summary is listed, and the
        // context carries an honest read_permission:false note instead.
        let context_result: AgentResult<(String, bool)> = (|| {
            let value = if self.spec.permissions.read {
                let plan_json = self
                    .ctx
                    .loop_cli
                    .export_json(&self.config.workspace, &self.config.plan)?;
                let report = if self.spec.context.report {
                    Some(self.ctx.loop_cli.report(&self.config.plan)?)
                } else {
                    None
                };
                let recent: Vec<crate::proposals::ProposalSummary> = self
                    .ctx
                    .proposals
                    .list()?
                    .iter()
                    .map(|p| p.summary())
                    .collect();
                build_context(&self.spec, &plan_json, report.as_deref(), context, &recent)
            } else {
                build_context(
                    &self.spec,
                    &Value::Null,
                    None,
                    context,
                    &[],
                )
            };
            let text = render_context_bounded(&value, MAX_CONTEXT_BYTES);
            let truncated = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("context_truncated").and_then(Value::as_bool))
                .unwrap_or(false);
            Ok((text, truncated))
        })();
        let context_text = match context_result {
            Ok((text, truncated)) => {
                Self::emit(
                    &mut events,
                    sink,
                    AgentEvent::Context {
                        bytes: text.len(),
                        truncated,
                    },
                );
                text
            }
            Err(e) => {
                Self::emit(
                    &mut events,
                    sink,
                    AgentEvent::Error {
                        error: e.clone(),
                        fatal: true,
                    },
                );
                summary.stop_reason = e.code.clone();
                summary.stop_message = Some(e.message.clone());
                fatal = Some(e);
                String::new()
            }
        };

        let mut messages: Vec<ChatMessage> = vec![
            ChatMessage::system(self.spec.instructions.clone()),
            ChatMessage::user(format!(
                "Session context (bounded read-only JSON; coordinates come from the plan and deterministic sensors, never from pixels):\n{context_text}\n\nArchitect request:\n{prompt}"
            )),
        ];

        let max_tool_calls = self.spec.permissions.max_tool_calls;
        let max_turns = max_tool_calls.saturating_add(8) as u32;

        if fatal.is_none() {
            loop {
                // Bound checks before asking the model.
                if self.cancel.load(Ordering::SeqCst) {
                    fatal = Some(AgentError::new(codes::CANCELLED, "run cancelled"));
                    break;
                }
                if Instant::now() >= deadline {
                    fatal = Some(AgentError::new(
                        codes::TIMEOUT,
                        format!(
                            "run exceeded the time budget ({} ms)",
                            self.spec.permissions.timeout_ms
                        ),
                    ));
                    break;
                }
                if tokens_used > self.spec.permissions.max_tokens_per_run {
                    fatal = Some(AgentError::new(
                        codes::BUDGET_EXCEEDED,
                        format!(
                            "token budget exceeded: {tokens_used} > max_tokens_per_run ({})",
                            self.spec.permissions.max_tokens_per_run
                        ),
                    ));
                    break;
                }
                if steps >= max_turns {
                    fatal = Some(AgentError::new(
                        codes::BUDGET_EXCEEDED,
                        format!("model-turn cap reached ({max_turns} turns) without a final answer"),
                    ));
                    break;
                }
                steps += 1;
                let request = CompletionRequest {
                    model: self.spec.model.model.clone(),
                    messages: messages.clone(),
                    tools: self.tools.clone(),
                    temperature: self.spec.model.temperature,
                    max_output_tokens: self.spec.model.max_output_tokens,
                };
                let response = match self.provider.complete(&request) {
                    Ok(r) => r,
                    Err(e) => {
                        fatal = Some(e);
                        break;
                    }
                };
                if let Some(usage) = &response.usage {
                    let delta = if usage.total_tokens > 0 {
                        usage.total_tokens
                    } else {
                        usage.prompt_tokens.saturating_add(usage.completion_tokens)
                    };
                    tokens_used = tokens_used.saturating_add(delta);
                }
                if !response.text.trim().is_empty() {
                    Self::emit(
                        &mut events,
                        sink,
                        AgentEvent::Text {
                            text: response.text.clone(),
                        },
                    );
                }
                if response.tool_calls.is_empty() {
                    messages.push(ChatMessage::assistant(response.text.clone(), Vec::new()));
                    break;
                }
                messages.push(ChatMessage::assistant(
                    response.text.clone(),
                    response.tool_calls.clone(),
                ));
                for call in &response.tool_calls {
                    if self.cancel.load(Ordering::SeqCst) {
                        fatal = Some(AgentError::new(codes::CANCELLED, "run cancelled"));
                        break;
                    }
                    if Instant::now() >= deadline {
                        fatal = Some(AgentError::new(
                            codes::TIMEOUT,
                            format!(
                                "run exceeded the time budget ({} ms)",
                                self.spec.permissions.timeout_ms
                            ),
                        ));
                        break;
                    }
                    // Tool-call budget.
                    {
                        let allowed = match self.ctx.counters.lock() {
                            Ok(mut c) => {
                                if c.tool_calls >= max_tool_calls {
                                    false
                                } else {
                                    c.tool_calls += 1;
                                    true
                                }
                            }
                            Err(_) => false,
                        };
                        if !allowed {
                            fatal = Some(AgentError::new(
                                codes::BUDGET_EXCEEDED,
                                format!(
                                    "tool-call budget exceeded: max_tool_calls ({max_tool_calls}) reached"
                                ),
                            ));
                            break;
                        }
                    }
                    Self::emit(
                        &mut events,
                        sink,
                        AgentEvent::ToolCall {
                            step: steps,
                            call_id: call.id.clone(),
                            tool: call.name.clone(),
                            args: call.arguments.clone(),
                        },
                    );
                    let outcome = match self.tools.iter().find(|t| t.name == call.name) {
                        Some(tool_spec) => self.ctx.execute_tool(tool_spec, &call.arguments),
                        None => {
                            let available: Vec<&str> = self.tools.iter().map(|t| t.name.as_str()).collect();
                            let err = AgentError::new(
                                codes::COMMAND_NOT_ALLOWED,
                                format!(
                                    "tool '{}' is not available to this agent (available: {})",
                                    call.name,
                                    available.join(", ")
                                ),
                            );
                            let _ = self.ctx.audit.log(
                                AuditDraft::new(&self.session_id, &self.ctx.policy.actor_label, "tool_call")
                                    .tool(&call.name)
                                    .args(call.arguments.clone())
                                    .ok(false)
                                    .error(&err),
                            );
                            crate::tools::ToolOutcome::failure(err)
                        }
                    };
                    if let Some(preview) = &outcome.preview {
                        Self::emit(
                            &mut events,
                            sink,
                            AgentEvent::Preview {
                                tool: call.name.clone(),
                                name: call.name.clone(),
                                preview: preview.clone(),
                            },
                        );
                    }
                    if let Some(proposal) = &outcome.proposal {
                        Self::emit(
                            &mut events,
                            sink,
                            AgentEvent::Proposal {
                                proposal: proposal.clone(),
                            },
                        );
                    }
                    // Auto-commit event when the gate executed directly.
                    let mode = outcome.content.get("mode").and_then(Value::as_str);
                    let committed = outcome.content.get("committed").and_then(Value::as_bool);
                    if mode == Some("auto") && committed == Some(true) {
                        Self::emit(
                            &mut events,
                            sink,
                            AgentEvent::Commit {
                                tool: call.name.clone(),
                                name: call.name.clone(),
                                result: outcome
                                    .content
                                    .get("result")
                                    .cloned()
                                    .unwrap_or(Value::Null),
                                after_sha256: outcome
                                    .content
                                    .get("after_sha256")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string(),
                            },
                        );
                    }
                    if !outcome.ok {
                        let err = outcome.error.clone().unwrap_or_else(|| {
                            AgentError::new(codes::LOOP_FAILED, "tool call failed")
                        });
                        Self::emit(
                            &mut events,
                            sink,
                            AgentEvent::Error {
                                error: err,
                                fatal: false,
                            },
                        );
                    }
                    let content_for_model =
                        serde_json::to_string(&outcome.content).unwrap_or_else(|_| "{}".to_string());
                    let content_for_model =
                        truncate_text(&content_for_model, MAX_MODEL_TOOL_RESULT_BYTES);
                    Self::emit(
                        &mut events,
                        sink,
                        AgentEvent::ToolResult {
                            call_id: call.id.clone(),
                            tool: call.name.clone(),
                            ok: outcome.ok,
                            result: bound_json(&outcome.content, MAX_EVENT_TOOL_RESULT_BYTES),
                        },
                    );
                    messages.push(ChatMessage::tool(
                        call.id.clone(),
                        call.name.clone(),
                        content_for_model,
                    ));
                }
                if fatal.is_some() {
                    break;
                }
            }
        }

        let plan_after = if read_permitted {
            sha256_file(&self.config.plan).ok()
        } else {
            None
        };
        let counters = self.ctx.counters_snapshot();
        summary.steps = steps;
        summary.tool_calls = counters.tool_calls;
        summary.commands_queued = counters.commands.saturating_sub(counters.auto_committed);
        summary.auto_committed = counters.auto_committed;
        summary.proposal_ids = counters.proposals.clone();
        summary.tokens_used = tokens_used;
        summary.plan_changed = read_permitted && plan_before.is_some() && plan_before != plan_after;
        summary.plan_after_sha256 = plan_after;

        let ok = match fatal {
            Some(e) => {
                summary.stop_reason = e.code.clone();
                summary.stop_message = Some(e.message.clone());
                Self::emit(
                    &mut events,
                    sink,
                    AgentEvent::Error {
                        error: e,
                        fatal: true,
                    },
                );
                false
            }
            None => {
                summary.stop_reason = "completed".to_string();
                true
            }
        };
        Self::emit(
            &mut events,
            sink,
            AgentEvent::Done {
                ok,
                summary: summary.clone(),
            },
        );
        RunReport {
            events,
            ok,
            summary,
        }
    }
}
