//! Tool surface generated from the contract, the permission gate and the tool runtime.
//!
//! - Command tools come from `scarpa-loop commands --json`, filtered by the spec's
//!   `tools.commands` patterns. Calling one runs `exec --preview` first (zero side effects);
//!   `mode: "commit"` routes through [`ToolContext::gate_commit`].
//! - Query tools (`report`, `export-json`, `commands`, `sensors`) are read-only.
//! - Sensor tools (`sensor_dxf`, `sensor_image`, `sensor_trace`) run the deterministic sensor
//!   binaries with workspace-confined paths.
//! - `run_script` is the sandboxed Rhai code-mode tool.

use crate::audit::{AuditDraft, AuditLog};
use crate::catalog::CommandCatalog;
use crate::context::{extract_register, plan_summary, SessionContext};
use crate::error::{codes, AgentError, AgentResult};
use crate::glob::any_pattern_matches;
use crate::loop_cli::{Actor, BatchCommand, LoopCli};
use crate::proposals::{Proposal, ProposalStore};
use crate::sensor::{discover_sensor_exe, execute_sensor};
use crate::spec::{AgentSpec, CommitMode, Permissions};
use crate::util::{bound_json, rfc3339_now, sha256_file, truncate_text, unique_suffix};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// Maximum bytes returned to the model by a single tool call (export-json/report/sensor results).
pub const MAX_TOOL_RESULT_BYTES: usize = 24_000;

/// Effective policy for a runtime actor (an agent spec, or a standalone human-run script).
#[derive(Debug, Clone, PartialEq)]
pub struct AgentPolicy {
    /// `agent` or `script` (the envelope actor kind).
    pub actor_kind: String,
    /// Token used as the envelope actor id and as the proposal `agent_id`.
    pub actor_id: String,
    /// Human label: `agent:<id>` or `script:<name>`.
    pub actor_label: String,
    /// Command-name patterns the actor's tools allow (`["*"]` for standalone scripts).
    pub command_patterns: Vec<String>,
    /// Whether `run_script` is exposed (informational for standalone scripts).
    pub code_mode: bool,
    pub permissions: Permissions,
}

impl AgentPolicy {
    pub fn from_spec(spec: &AgentSpec) -> AgentPolicy {
        AgentPolicy {
            actor_kind: "agent".to_string(),
            actor_id: spec.id.clone(),
            actor_label: format!("agent:{}", spec.id),
            command_patterns: spec.tools.commands.clone(),
            code_mode: spec.tools.code_mode,
            permissions: spec.permissions.clone(),
        }
    }

    /// Policy for a script run directly by a human through `scarpa-agent script`.
    pub fn standalone_script(name: &str, permissions: Permissions) -> AgentPolicy {
        AgentPolicy {
            actor_kind: "script".to_string(),
            actor_id: name.to_string(),
            actor_label: format!("script:{name}"),
            command_patterns: vec!["*".to_string()],
            code_mode: true,
            permissions,
        }
    }

    pub fn command_allowed(&self, command: &str) -> bool {
        any_pattern_matches(&self.command_patterns, command)
    }

    pub fn envelope_actor(&self) -> Actor {
        Actor {
            kind: self.actor_kind.clone(),
            id: self.actor_id.clone(),
        }
    }
}

/// Per-run counters enforced by the gate.
#[derive(Debug, Clone, Default)]
pub struct RunCounters {
    /// Commands queued in proposals or executed directly (budget: max_commands_per_run).
    pub commands: usize,
    /// Proposal ids created in this run (in order).
    pub proposals: Vec<String>,
    /// Tool calls executed in this run (budget: max_tool_calls).
    pub tool_calls: usize,
    /// Commands executed directly under commit=auto.
    pub auto_committed: usize,
}

/// Shared runtime context handed to tool execution and code mode. Cloneable (Arc handles).
#[derive(Clone)]
pub struct ToolContext {
    pub policy: AgentPolicy,
    pub plan: PathBuf,
    pub workspace: PathBuf,
    pub loop_cli: LoopCli,
    pub catalog: Arc<CommandCatalog>,
    pub audit: AuditLog,
    pub proposals: ProposalStore,
    pub session: String,
    pub context: SessionContext,
    pub preview_cache: Arc<Mutex<HashMap<String, PreviewResult>>>,
    pub counters: Arc<Mutex<RunCounters>>,
    pub cancel: Arc<AtomicBool>,
}

impl ToolContext {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        policy: AgentPolicy,
        plan: PathBuf,
        workspace: PathBuf,
        loop_cli: LoopCli,
        catalog: Arc<CommandCatalog>,
        audit: AuditLog,
        proposals: ProposalStore,
        session: String,
        context: SessionContext,
        cancel: Arc<AtomicBool>,
    ) -> ToolContext {
        ToolContext {
            policy,
            plan,
            workspace,
            loop_cli,
            catalog,
            audit,
            proposals,
            session,
            context,
            preview_cache: Arc::new(Mutex::new(HashMap::new())),
            counters: Arc::new(Mutex::new(RunCounters::default())),
            cancel,
        }
    }

    pub fn counters_snapshot(&self) -> RunCounters {
        self.counters.lock().map(|c| c.clone()).unwrap_or_default()
    }
}

/// One tool exposed to the model (or executed by name).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
    #[serde(flatten)]
    pub kind: ToolKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolKind {
    Command { command: String, version: u32 },
    Query { query: String },
    Sensor { sensor: String },
    RunScript,
}

/// Generate the agent's tool list from the catalog and spec. Deterministic order:
/// command tools (catalog order), query tools (spec order), sensor tools (spec order), run_script.
pub fn build_tool_surface(spec: &AgentSpec, catalog: &CommandCatalog) -> AgentResult<Vec<ToolSpec>> {
    let mut tools: Vec<ToolSpec> = Vec::new();
    let policy_phrase = match spec.permissions.commit {
        CommitMode::Never => "commit policy never: only preview is available, commits are refused",
        CommitMode::Confirm => "commit policy confirm: a commit creates a pending proposal, never a write",
        CommitMode::Auto => "commit policy auto: only commands in commit_command_allow execute directly; others are refused",
    };
    for cmd in catalog.envelope_commands() {
        if !any_pattern_matches(&spec.tools.commands, &cmd.name) {
            continue;
        }
        if tools.iter().any(|t| t.name == cmd.tool_name()) {
            return Err(AgentError::invalid_spec(format!(
                "command tool name collision for '{}'",
                cmd.tool_name()
            )));
        }
        let destructive = if cmd.is_destructive() {
            " Destructive/confirmation-requiring command: never auto-committed; always proposed for human approval."
        } else {
            ""
        };
        tools.push(ToolSpec {
            name: cmd.tool_name(),
            description: format!(
                "{} Command `{}` v{}. {}{} {}",
                cmd.summary, cmd.name, cmd.version, cmd.description, destructive, policy_phrase
            ),
            parameters: catalog.tool_parameters(cmd),
            kind: ToolKind::Command {
                command: cmd.name.clone(),
                version: cmd.version,
            },
        });
    }
    for q in &spec.tools.queries {
        let (name, description) = match q.as_str() {
            "report" => (
                "report",
                "Read the deterministic plan report from scarpa-loop: counts, honesty register, lengths, areas, intersections. Read-only.",
            ),
            "export-json" => (
                "export-json",
                "Read the plan JSON export (scarpa.plan/1): layers, model entities, sheets, viewports, next_id. Read-only; truncated with a marker if larger than the tool-result bound.",
            ),
            "commands" => (
                "commands",
                "List the Scarpa command catalog: names, versions, typed args, whether each mutates the document and whether it is destructive. Read-only.",
            ),
            "sensors" => (
                "sensors",
                "Report which deterministic sensor executables (scarpa-sense, scarpa-trace) are available in this workspace. Read-only.",
            ),
            other => {
                return Err(AgentError::invalid_spec(format!(
                    "unknown query '{other}'"
                )))
            }
        };
        push_unique(
            &mut tools,
            ToolSpec {
                name: name.to_string(),
                description: description.to_string(),
                parameters: json!({ "type": "object", "properties": {}, "additionalProperties": false }),
                kind: ToolKind::Query {
                    query: q.clone(),
                },
            },
        )?;
    }
    for s in &spec.tools.sensors {
        let (name, description, parameters) = match s.as_str() {
            "dxf" => (
                "sensor_dxf",
                "Parse an ASCII DXF inside the workspace with scarpa-sense into PROPOSED sensed primitives (scarpa.sensed/1). Returns counts and the workspace-relative output path; it never modifies the plan.",
                json!({
                    "type": "object",
                    "properties": {
                        "input": {"type": "string", "description": "workspace-relative path to the .dxf file"},
                        "output": {"type": "string", "description": "optional workspace-relative output .json path"},
                        "paper": {"type": "string", "description": "optional paper size WxH in millimetres, e.g. '420x297'"},
                        "units": {"type": "string", "enum": ["mm", "cm", "m"], "description": "DXF drawing units (default mm)"}
                    },
                    "required": ["input"],
                    "additionalProperties": false
                }),
            ),
            "image" => (
                "sensor_image",
                "Sense a PNG paper sheet inside the workspace with scarpa-sense image: paper corners, homography, ink tracing and line fits into PROPOSED primitives. Returns counts and the output path; it never modifies the plan.",
                json!({
                    "type": "object",
                    "properties": {
                        "input": {"type": "string", "description": "workspace-relative path to the .png file"},
                        "output": {"type": "string", "description": "optional workspace-relative output .json path"},
                        "paper": {"type": "string", "description": "optional declared paper size WxH in millimetres"},
                        "max_res": {"type": "integer", "minimum": 200, "maximum": 4000, "description": "rectified paper width in pixels (default 1200)"}
                    },
                    "required": ["input"],
                    "additionalProperties": false
                }),
            ),
            "trace" => (
                "sensor_trace",
                "Run scarpa-trace `fit` or `check` on a workspace-confined scarpa.trace/1 spec: fit ink to a line/circle/arc/ellipse/bezier/bspline and check an authored curve against ink. Returns the deterministic result JSON and output paths.",
                json!({
                    "type": "object",
                    "properties": {
                        "op": {"type": "string", "enum": ["fit", "check"]},
                        "spec": {"type": "string", "description": "workspace-relative path to the scarpa.trace/1 spec JSON"},
                        "out": {"type": "string", "description": "optional workspace-relative output directory"}
                    },
                    "required": ["op", "spec"],
                    "additionalProperties": false
                }),
            ),
            other => {
                return Err(AgentError::invalid_spec(format!(
                    "unknown sensor '{other}'"
                )))
            }
        };
        push_unique(
            &mut tools,
            ToolSpec {
                name: name.to_string(),
                description: description.to_string(),
                parameters,
                kind: ToolKind::Sensor {
                    sensor: s.clone(),
                },
            },
        )?;
    }
    if spec.tools.code_mode {
        push_unique(
            &mut tools,
            ToolSpec {
                name: "run_script".to_string(),
                description: "Run a sandboxed Rhai script (code mode) for loops, computation and composed edits in one call. No filesystem, network, clock, randomness or process APIs exist. Host API: catalog() (the full command catalog, information only: preview/commit still enforce tools.commands and the permission gate), preview(name, args), commit(name, args), commit_batch(commands), report(), plan(), query(key), json_parse(str), json_stringify(value). Preview has zero side effects. commit/commit_batch obey the agent's commit policy: under 'confirm' they preview and validate the CUMULATIVE pending batch prefix (so a command may depend on earlier queued commands, e.g. create a layer then draw on it), queue ONE pending proposal for this script call, and never write the plan; a refused call leaves the queue unchanged. The proposal_id returned by commit() is realized only if the script completes; if the script fails or its final batch preview fails, queued commits are discarded and audited as discarded without a proposal id. Under 'auto' only allowlisted commands execute directly; under 'never' commits are refused. Args may be Rhai maps (e.g. #{ layer: \"walls\", a_um: [0,0], b_um: [1000,0] }) or JSON strings; results are Rhai maps. print() output and the final value are returned capped.".to_string(),
                parameters: json!({
                    "type": "object",
                    "properties": {
                        "script": {"type": "string", "description": "Rhai source to run in the sandbox"},
                        "description": {"type": "string", "description": "optional short label for audit"}
                    },
                    "required": ["script"],
                    "additionalProperties": false
                }),
                kind: ToolKind::RunScript,
            },
        )?;
    }
    Ok(tools)
}

fn push_unique(tools: &mut Vec<ToolSpec>, tool: ToolSpec) -> AgentResult<()> {
    if tools.iter().any(|t| t.name == tool.name) {
        return Err(AgentError::invalid_spec(format!(
            "tool name collision for '{}'",
            tool.name
        )));
    }
    tools.push(tool);
    Ok(())
}

/// The result of running one command through the typed envelope in preview mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewResult {
    pub ok: bool,
    pub name: String,
    pub args: Value,
    pub result: Value,
    pub change: Value,
    pub affected_ids: Vec<String>,
    pub register: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<AgentError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_sha256: Option<String>,
}

impl PreviewResult {
    pub fn failure(name: &str, args: &Value, error: AgentError) -> PreviewResult {
        PreviewResult {
            ok: false,
            name: name.to_string(),
            args: args.clone(),
            result: Value::Null,
            change: Value::Null,
            affected_ids: Vec::new(),
            register: String::new(),
            error: Some(error),
            before_sha256: None,
            after_sha256: None,
        }
    }

    pub fn from_envelope(name: &str, args: &Value, envelope: &Value) -> PreviewResult {
        if envelope.get("ok").and_then(Value::as_bool) != Some(true) {
            let err = envelope
                .get("error")
                .cloned()
                .and_then(|e| serde_json::from_value::<AgentError>(e).ok())
                .unwrap_or_else(|| {
                    AgentError::new(codes::LOOP_FAILED, "preview envelope reported ok:false")
                });
            return PreviewResult::failure(name, args, err);
        }
        let result = envelope.get("result").cloned().unwrap_or(Value::Null);
        let change = envelope.get("change").cloned().unwrap_or(Value::Null);
        let affected_ids = change
            .get("affected_ids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        PreviewResult {
            ok: true,
            name: name.to_string(),
            args: args.clone(),
            result,
            change: change.clone(),
            affected_ids,
            register: envelope
                .get("register")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            error: None,
            before_sha256: change
                .get("before_sha256")
                .and_then(Value::as_str)
                .map(|s| s.to_string()),
            after_sha256: change
                .get("after_sha256")
                .and_then(Value::as_str)
                .map(|s| s.to_string()),
        }
    }

    /// The proposal preview record: `{ok, result, change, affected_ids, register}` + hashes.
    pub fn to_proposal_preview(&self) -> Value {
        json!({
            "ok": self.ok,
            "result": self.result,
            "change": self.change,
            "affected_ids": self.affected_ids,
            "register": self.register,
            "before_sha256": self.before_sha256,
            "after_sha256": self.after_sha256,
        })
    }

    /// Compact preview for tool content / streaming events.
    pub fn to_tool_json(&self) -> Value {
        if self.ok {
            json!({
                "ok": true,
                "name": self.name,
                "result": self.result,
                "change": self.change,
                "affected_ids": self.affected_ids,
                "register": self.register,
            })
        } else {
            json!({
                "ok": false,
                "name": self.name,
                "error": self.error.as_ref().map(|e| e.to_json()),
                "affected_ids": [],
                "register": "",
            })
        }
    }
}

/// Outcome of routing commands through the permission gate.
#[derive(Debug, Clone)]
pub enum CommitOutcome {
    /// commit=confirm: a pending proposal was recorded; the plan file was not touched.
    Proposed(Proposal),
    /// commit=auto: allowlisted commands were executed and the plan replaced atomically.
    Committed {
        result: Value,
        preview: Value,
        before_sha256: String,
        after_sha256: String,
        affected_ids: Vec<String>,
        register: String,
    },
}

/// The result of one tool call (for the model, the event stream and the audit log).
#[derive(Debug, Clone)]
pub struct ToolOutcome {
    pub ok: bool,
    pub content: Value,
    pub preview: Option<Value>,
    pub proposal: Option<Proposal>,
    pub error: Option<AgentError>,
}

impl ToolOutcome {
    pub fn failure(error: AgentError) -> ToolOutcome {
        ToolOutcome {
            ok: false,
            content: json!({ "ok": false, "error": error.to_json() }),
            preview: None,
            proposal: None,
            error: Some(error),
        }
    }
}

impl ToolContext {
    /// Resolve a catalog command and confirm it is envelope-executable and allowed by the policy.
    pub fn allowed_command(&self, name: &str) -> AgentResult<(&crate::catalog::CommandInfo, u32)> {
        let cmd = self.catalog.find(name).ok_or_else(|| {
            AgentError::new(codes::UNKNOWN_COMMAND, format!("unknown command '{name}'"))
        })?;
        if !cmd.envelope_executable() {
            return Err(AgentError::new(
                codes::COMMAND_NOT_ALLOWED,
                format!("command '{name}' is CLI-only and not callable through the command envelope"),
            ));
        }
        if !self.policy.command_allowed(name) {
            return Err(AgentError::new(
                codes::COMMAND_NOT_ALLOWED,
                format!("command '{name}' is not allowed by this actor's tools.commands"),
            ));
        }
        Ok((cmd, cmd.version))
    }

    fn preview_cache_key(&self, plan_hash: &str, name: &str, args: &Value) -> String {
        let canonical = serde_json::to_string(args).unwrap_or_else(|_| "null".to_string());
        format!("{plan_hash}\0{name}\0{canonical}")
    }

    /// Audit a preview (or batch preview) call.
    pub fn audit_preview(&self, event: &str, name: &str, args: &Value, preview: &Value, script: Option<&str>) -> AgentResult<()> {
        let ok = preview.get("ok").and_then(Value::as_bool).unwrap_or(false);
        let mut draft = AuditDraft::new(&self.session, &self.policy.actor_label, event)
            .tool(name)
            .args(args.clone())
            .preview(preview.clone())
            .ok(ok);
        if let Some(s) = script {
            draft = draft.script(s);
        }
        if ok {
            let _ = self.audit.log(draft)?;
        } else {
            let err = preview
                .get("error")
                .cloned()
                .and_then(|e| serde_json::from_value::<AgentError>(e).ok())
                .unwrap_or_else(|| AgentError::new(codes::LOOP_FAILED, "preview failed"));
            self.audit.log(draft.error(&err))?;
        }
        Ok(())
    }

    /// Previews need `permissions.read` (plan data) **and** `permissions.preview` (running the
    /// zero-side-effect preview through the command envelope). Checked before any plan hash,
    /// cache lookup or subprocess call so a `read:false` or `preview:false` actor can never
    /// obtain plan-derived preview data (`affected_ids`, `register`, hashes, `result`, ...).
    pub fn check_preview_permitted(&self) -> AgentResult<()> {
        let p = &self.policy.permissions;
        if !p.read {
            return Err(AgentError::new(
                codes::PERMISSION_DENIED,
                format!(
                    "{} has permissions.read=false: command previews (and all plan data) are refused; nothing was read, previewed or proposed",
                    self.policy.actor_label
                ),
            ));
        }
        if !p.preview {
            return Err(AgentError::new(
                codes::PERMISSION_DENIED,
                format!(
                    "{} has permissions.preview=false: command previews are refused; nothing was previewed or proposed",
                    self.policy.actor_label
                ),
            ));
        }
        Ok(())
    }

    /// Run one command in preview mode (`exec --preview`, cached per plan hash + name + args).
    /// Audits the call when `audit` is true (always for model-visible calls). Refused typed
    /// (`PermissionDenied`) when the actor lacks `read` or `preview`; the refusal result carries
    /// no plan-derived fields (`affected_ids` empty, `register` empty, `result`/`change` null).
    pub fn preview_single(
        &self,
        name: &str,
        args: &Value,
        script: Option<&str>,
        audit: bool,
        audit_event: &str,
    ) -> AgentResult<PreviewResult> {
        if let Err(e) = self.check_preview_permitted() {
            let pr = PreviewResult::failure(name, args, e);
            let refusal = pr.to_tool_json();
            if audit {
                self.audit_preview(audit_event, name, args, &refusal, script)?;
            }
            return Ok(pr);
        }
        let (preview_res, audit_preview_value);
        match self.allowed_command(name) {
            Err(e) => {
                let pr = PreviewResult::failure(name, args, e);
                audit_preview_value = pr.to_tool_json();
                if audit {
                    self.audit_preview(audit_event, name, args, &audit_preview_value, script)?;
                }
                return Ok(pr);
            }
            Ok(_) => {
                if !args.is_object() {
                    let e = AgentError::new(codes::INVALID_ARGS, "command args must be a JSON object");
                    let pr = PreviewResult::failure(name, args, e);
                    audit_preview_value = pr.to_tool_json();
                    if audit {
                        self.audit_preview(audit_event, name, args, &audit_preview_value, script)?;
                    }
                    return Ok(pr);
                }
                let plan_hash = match sha256_file(&self.plan) {
                    Ok(h) => h,
                    Err(e) => return Err(e),
                };
                let key = self.preview_cache_key(&plan_hash, name, args);
                let cached = self
                    .preview_cache
                    .lock()
                    .map_err(|_| AgentError::new(codes::IO, "preview cache lock poisoned"))?
                    .get(&key)
                    .cloned();
                let pr = match cached {
                    Some(pr) => pr,
                    None => {
                        let actor = self.policy.envelope_actor();
                        let result = self.loop_cli.exec_preview(
                            &self.workspace,
                            &self.plan,
                            name,
                            args,
                            &actor,
                        );
                        let pr = match result {
                            Ok(envelope) => PreviewResult::from_envelope(name, args, &envelope),
                            Err(e) => PreviewResult::failure(name, args, e),
                        };
                        self.preview_cache
                            .lock()
                            .map_err(|_| AgentError::new(codes::IO, "preview cache lock poisoned"))?
                            .insert(key, pr.clone());
                        pr
                    }
                };
                audit_preview_value = pr.to_tool_json();
                if audit {
                    self.audit_preview(audit_event, name, args, &audit_preview_value, script)?;
                }
                preview_res = pr;
            }
        }
        Ok(preview_res)
    }

    /// Preview a batch atomically in memory (`exec-batch --preview`) and build the preview record.
    pub fn preview_batch(
        &self,
        commands: &[crate::proposals::ProposedCommand],
        script: Option<&str>,
        audit: bool,
        audit_event: &str,
    ) -> AgentResult<Value> {
        self.check_preview_permitted()?;
        if commands.is_empty() {
            let e = AgentError::new(codes::INVALID_ARGS, "no commands to preview");
            return Err(e);
        }
        for c in commands {
            self.allowed_command(&c.name).map_err(|e| {
                AgentError::new(e.code.as_str(), format!("command '{}': {}", c.name, e.message))
            })?;
        }
        let actor = self.policy.envelope_actor();
        let batch_cmds: Vec<BatchCommand> = commands
            .iter()
            .map(|c| BatchCommand {
                name: c.name.clone(),
                version: c.version,
                args: c.args.clone(),
            })
            .collect();
        let outcome = self
            .loop_cli
            .exec_batch_preview(&self.workspace, &self.plan, &batch_cmds, &actor);
        let preview = match outcome {
            Ok(batch) => compose_batch_preview(commands, &batch),
            Err(e) => json!({ "ok": false, "error": e.to_json() }),
        };
        if audit {
            let args = json!({
                "commands": commands.iter().map(|c| json!({"name": c.name, "args": c.args})).collect::<Vec<_>>()
            });
            let label = if commands.len() == 1 { commands[0].name.as_str() } else { "exec-batch" };
            self.audit_preview(audit_event, label, &args, &preview, script)?;
        }
        Ok(preview)
    }

    /// The permission gate. Validate commands, run previews (zero side effects), then:
    /// - `never`: refuse typed (no proposal, no write);
    /// - `confirm`: record ONE pending proposal for the batch, never write the plan;
    /// - `auto`: refuse unless every command is destructively-safe and exactly allowlisted;
    ///   execute the batch atomically with actor provenance and audit the commit.
    pub fn gate_commit(
        &self,
        commands: Vec<crate::proposals::ProposedCommand>,
        source: &str,
        script: Option<&str>,
        single_preview: Option<PreviewResult>,
    ) -> AgentResult<CommitOutcome> {
        if commands.is_empty() {
            return Err(AgentError::new(codes::INVALID_ARGS, "no commands to commit"));
        }
        // Defense in depth: even a directly constructed policy (outside spec validation) cannot
        // preview or commit without read + preview permission.
        self.check_preview_permitted()?;
        for c in &commands {
            let (cmd, catalog_version) = self.allowed_command(&c.name).map_err(|e| {
                AgentError::new(e.code.as_str(), format!("command '{}': {}", c.name, e.message))
            })?;
            if c.version != catalog_version {
                return Err(AgentError::new(
                    codes::INVALID_ARGS,
                    format!(
                        "command '{}' version {} does not match catalog version {}",
                        c.name, c.version, catalog_version
                    ),
                ));
            }
            if !cmd.envelope_executable() {
                return Err(AgentError::new(
                    codes::COMMAND_NOT_ALLOWED,
                    format!("command '{}' is not envelope-executable", c.name),
                ));
            }
        }
        let mode = self.policy.permissions.commit;
        if mode == CommitMode::Never {
            return Err(AgentError::new(
                codes::PERMISSION_DENIED,
                format!(
                    "{} has commit policy 'never': it can only read and preview; no proposal was created and the plan was not changed",
                    self.policy.actor_label
                ),
            ));
        }
        // Budget: commands queued or executed in this run.
        {
            let counters = self
                .counters
                .lock()
                .map_err(|_| AgentError::new(codes::IO, "counter lock poisoned"))?;
            let used = counters.commands;
            let budget = self.policy.permissions.max_commands_per_run;
            if used + commands.len() > budget {
                return Err(AgentError::new(
                    codes::BUDGET_EXCEEDED,
                    format!(
                        "command budget exceeded: {} used + {} requested > max_commands_per_run ({})",
                        used,
                        commands.len(),
                        budget
                    ),
                ));
            }
        }
        if mode == CommitMode::Auto {
            for c in &commands {
                let info = self.catalog.find(&c.name);
                let destructive = info.map(|i| i.is_destructive()).unwrap_or(true);
                if destructive || !self.policy.permissions.auto_allows(&c.name) {
                    return Err(AgentError::new(
                        codes::PERMISSION_DENIED,
                        format!(
                            "commit policy 'auto' does not allow '{}' (only exact non-destructive entries of commit_command_allow execute directly: [{}]); nothing was written",
                            c.name,
                            self.policy.permissions.commit_command_allow.join(", ")
                        ),
                    ));
                }
            }
        }

        let base_sha = sha256_file(&self.plan)?;
        // Preview record (zero side effects).
        let preview_value = if commands.len() == 1 {
            match &single_preview {
                Some(pr) if pr.ok => {
                    // Reuse the single preview only if it was taken against the same plan bytes.
                    if pr.before_sha256.as_deref() == Some(base_sha.as_str()) {
                        pr.to_proposal_preview()
                    } else {
                        let fresh = self.preview_single(
                            &commands[0].name,
                            &commands[0].args,
                            script,
                            true,
                            "preview",
                        )?;
                        if !fresh.ok {
                            let e = fresh.error.clone().unwrap_or_else(|| {
                                AgentError::new(codes::LOOP_FAILED, "preview failed")
                            });
                            return Err(e);
                        }
                        fresh.to_proposal_preview()
                    }
                }
                Some(pr) if !pr.ok => {
                    let e = pr
                        .error
                        .clone()
                        .unwrap_or_else(|| AgentError::new(codes::LOOP_FAILED, "preview failed"));
                    return Err(e);
                }
                _ => {
                    let fresh = self.preview_single(
                        &commands[0].name,
                        &commands[0].args,
                        script,
                        true,
                        "preview",
                    )?;
                    if !fresh.ok {
                        let e = fresh.error.clone().unwrap_or_else(|| {
                            AgentError::new(codes::LOOP_FAILED, "preview failed")
                        });
                        return Err(e);
                    }
                    fresh.to_proposal_preview()
                }
            }
        } else {
            let pv = self.preview_batch(&commands, script, true, "preview")?;
            if pv.get("ok").and_then(Value::as_bool) != Some(true) {
                let e = pv
                    .get("error")
                    .cloned()
                    .and_then(|e| serde_json::from_value::<AgentError>(e).ok())
                    .unwrap_or_else(|| {
                        AgentError::new(codes::LOOP_FAILED, "batch preview failed; no commands were applied")
                    });
                return Err(e);
            }
            pv
        };

        match mode {
            CommitMode::Never => unreachable!("handled above"),
            CommitMode::Confirm => {
                let seq = self.proposals.peek_next_seq()?;
                let id = ProposalStore::proposal_id(&self.session, seq);
                let proposal = Proposal {
                    id: id.clone(),
                    agent_id: self.policy.actor_id.clone(),
                    session: self.session.clone(),
                    seq,
                    created_at: rfc3339_now(),
                    actor: self.policy.actor_label.clone(),
                    actor_kind: self.policy.actor_kind.clone(),
                    plan: self.plan.display().to_string(),
                    source: source.to_string(),
                    script: script.map(|s| s.to_string()),
                    commands: commands.clone(),
                    preview: preview_value.clone(),
                    base_sha256: base_sha.clone(),
                    state: crate::proposals::ProposalState::Pending,
                    accepted: None,
                    rejected: None,
                };
                self.proposals.add(proposal.clone())?;
                {
                    let mut counters = self
                        .counters
                        .lock()
                        .map_err(|_| AgentError::new(codes::IO, "counter lock poisoned"))?;
                    counters.commands += commands.len();
                    counters.proposals.push(id.clone());
                }
                let mut draft = AuditDraft::new(&self.session, &self.policy.actor_label, "proposal")
                    .tool("proposals")
                    .args(json!({
                        "commands": commands.iter().map(|c| json!({"name": c.name, "args": c.args})).collect::<Vec<_>>()
                    }))
                    .preview(preview_value.clone())
                    .proposal_id(&id)
                    .ok(true)
                    .detail(json!({
                        "state": "pending",
                        "source": source,
                        "command_count": commands.len(),
                        "base_sha256": base_sha,
                        "note": "plan file not changed; accept with `scarpa-agent proposals accept`",
                    }));
                if let Some(s) = script {
                    draft = draft.script(s);
                }
                self.audit.log(draft)?;
                Ok(CommitOutcome::Proposed(proposal))
            }
            CommitMode::Auto => {
                let actor = self.policy.envelope_actor();
                let batch_cmds: Vec<BatchCommand> = commands
                    .iter()
                    .map(|c| BatchCommand {
                        name: c.name.clone(),
                        version: c.version,
                        args: c.args.clone(),
                    })
                    .collect();
                let file_name = self
                    .plan
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "plan.scarpa".to_string());
                let tmp_out = self
                    .plan
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(format!(".{file_name}.agent-auto-{}.tmp", unique_suffix()));
                let result = match self.loop_cli.exec_batch_commit(
                    &self.workspace,
                    &self.plan,
                    &tmp_out,
                    &batch_cmds,
                    &actor,
                    Some(&base_sha),
                ) {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = fs::remove_file(&tmp_out);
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
                if let Err(e) = self.loop_cli.replace_plan_with(&self.plan, &tmp_out) {
                    let _ = fs::remove_file(&tmp_out);
                    return Err(e);
                }
                let after_sha = sha256_file(&self.plan)?;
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
                {
                    let mut counters = self
                        .counters
                        .lock()
                        .map_err(|_| AgentError::new(codes::IO, "counter lock poisoned"))?;
                    counters.commands += commands.len();
                    counters.auto_committed += commands.len();
                }
                let mut draft = AuditDraft::new(&self.session, &self.policy.actor_label, "commit")
                    .tool(if commands.len() == 1 { commands[0].name.as_str() } else { "exec-batch" })
                    .args(json!({
                        "commands": commands.iter().map(|c| json!({"name": c.name, "args": c.args})).collect::<Vec<_>>()
                    }))
                    .preview(preview_value.clone())
                    .ok(true)
                    .detail(json!({
                        "mode": "auto",
                        "before_sha256": base_sha,
                        "after_sha256": after_sha,
                        "affected_ids": affected_ids,
                        "register": register,
                        "batch_result": result,
                    }));
                if let Some(s) = script {
                    draft = draft.script(s);
                }
                self.audit.log(draft)?;
                Ok(CommitOutcome::Committed {
                    result,
                    preview: preview_value,
                    before_sha256: base_sha,
                    after_sha256: after_sha,
                    affected_ids,
                    register,
                })
            }
        }
    }

    /// Execute a tool by name from the model-facing surface.
    pub fn execute_tool(&self, tool: &ToolSpec, args: &Value) -> ToolOutcome {
        let outcome = match &tool.kind {
            ToolKind::Command { command, .. } => self.execute_command_tool(command, args),
            ToolKind::Query { query } => self.execute_query_tool(query, args),
            ToolKind::Sensor { sensor } => match execute_sensor(self, sensor, args) {
                Ok(content) => {
                    let ok = content.get("ok").and_then(Value::as_bool).unwrap_or(true);
                    let err = if ok {
                        None
                    } else {
                        let reason = content
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("sensor reported ok:false");
                        Some(AgentError::new(codes::SENSOR_FAILED, reason))
                    };
                    ToolOutcome {
                        ok,
                        content,
                        preview: None,
                        proposal: None,
                        error: err,
                    }
                }
                Err(e) => {
                    let content = json!({ "ok": false, "sensor": sensor, "error": e.to_json() });
                    ToolOutcome {
                        ok: false,
                        content,
                        preview: None,
                        proposal: None,
                        error: Some(e),
                    }
                }
            },
            ToolKind::RunScript => self.execute_run_script(args),
        };
        // One audit record per tool call (nested preview/commit/script records are written by
        // the gate and by code mode).
        let tool_name = match &tool.kind {
            ToolKind::Command { command, .. } => command.clone(),
            _ => tool.name.clone(),
        };
        let mut draft = AuditDraft::new(&self.session, &self.policy.actor_label, "tool_call")
            .tool(&tool_name)
            .args(args.clone())
            .ok(outcome.ok);
        if let Some(p) = &outcome.preview {
            draft = draft.preview(p.clone());
        }
        if let Some(prop) = &outcome.proposal {
            draft = draft.proposal_id(&prop.id);
        }
        if let Some(e) = &outcome.error {
            draft = draft.error(e);
        }
        draft = draft.detail(json!({
            "via": "tool",
            "tool_name": tool.name,
            "result_summary": summarize_content(&outcome.content),
        }));
        if let Err(e) = self.audit.log(draft) {
            // An audit failure must not be silent: surface it in the outcome.
            let mut failed = ToolOutcome::failure(e);
            failed.ok = false;
            return failed;
        }
        outcome
    }

    fn execute_command_tool(&self, command: &str, args: &Value) -> ToolOutcome {
        let obj = match args.as_object() {
            Some(o) => o,
            None => {
                return ToolOutcome::failure(AgentError::new(
                    codes::INVALID_ARGS,
                    format!("arguments for {command} must be a JSON object"),
                ))
            }
        };
        let mode = match obj.get("mode") {
            None | Some(Value::Null) => "preview",
            Some(Value::String(s)) if s == "preview" || s == "commit" => s.as_str(),
            Some(Value::String(other)) => {
                return ToolOutcome::failure(AgentError::new(
                    codes::INVALID_ARGS,
                    format!("mode must be 'preview' or 'commit', got {other:?}"),
                ))
            }
            Some(_) => {
                return ToolOutcome::failure(AgentError::new(
                    codes::INVALID_ARGS,
                    "mode must be the string 'preview' or 'commit'",
                ))
            }
        };
        let mut cmd_args = obj.clone();
        cmd_args.remove("mode");
        let cmd_args = Value::Object(cmd_args);

        let preview = match self.preview_single(command, &cmd_args, None, true, "preview") {
            Ok(p) => p,
            Err(e) => return ToolOutcome::failure(e),
        };
        let preview_json = preview.to_tool_json();
        if !preview.ok {
            let err = preview
                .error
                .clone()
                .unwrap_or_else(|| AgentError::new(codes::LOOP_FAILED, "preview failed"));
            return ToolOutcome {
                ok: false,
                content: json!({
                    "ok": false,
                    "mode": "preview",
                    "name": command,
                    "preview": preview_json,
                    "error": err.to_json(),
                }),
                preview: Some(preview_json),
                proposal: None,
                error: Some(err),
            };
        }
        if mode == "preview" {
            return ToolOutcome {
                ok: true,
                content: json!({
                    "ok": true,
                    "mode": "preview",
                    "name": command,
                    "preview": preview_json,
                    "side_effects": "none",
                    "note": "preview only; call again with mode:\"commit\" to route through the permission gate",
                }),
                preview: Some(preview_json),
                proposal: None,
                error: None,
            };
        }
        let cmd = match self.catalog.find(command) {
            Some(c) => c,
            None => {
                return ToolOutcome::failure(AgentError::new(
                    codes::UNKNOWN_COMMAND,
                    format!("unknown command '{command}'"),
                ))
            }
        };
        let proposed = crate::proposals::ProposedCommand {
            name: command.to_string(),
            version: cmd.version,
            args: cmd_args,
        };
        match self.gate_commit(vec![proposed], "command", None, Some(preview.clone())) {
            Ok(CommitOutcome::Proposed(p)) => {
                let summary = p.summary();
                let content = json!({
                    "ok": true,
                    "mode": "proposal",
                    "committed": false,
                    "state": "pending",
                    "proposal": summary,
                    "affected_ids": preview.affected_ids,
                    "register": preview.register,
                    "note": "plan file was not changed. A human must accept the proposal (`scarpa-agent proposals accept <id>`); then the batch executes with actor provenance.",
                });
                ToolOutcome {
                    ok: true,
                    content,
                    preview: Some(preview_json),
                    proposal: Some(p),
                    error: None,
                }
            }
            Ok(CommitOutcome::Committed {
                result,
                preview: committed_preview,
                after_sha256,
                affected_ids,
                register,
                ..
            }) => {
                let content = json!({
                    "ok": true,
                    "mode": "auto",
                    "committed": true,
                    "affected_ids": affected_ids,
                    "register": register,
                    "after_sha256": after_sha256,
                    "result": result,
                });
                ToolOutcome {
                    ok: true,
                    content,
                    preview: Some(committed_preview),
                    proposal: None,
                    error: None,
                }
            }
            Err(e) => {
                let content = json!({
                    "ok": false,
                    "mode": "commit",
                    "name": command,
                    "committed": false,
                    "error": e.to_json(),
                    "note": "nothing was written and no proposal was created",
                });
                ToolOutcome {
                    ok: false,
                    content,
                    preview: Some(preview_json),
                    proposal: None,
                    error: Some(e),
                }
            }
        }
    }

    fn execute_query_tool(&self, query: &str, args: &Value) -> ToolOutcome {
        let empty = match args.as_object() {
            Some(o) => o.is_empty(),
            None => false,
        };
        if !empty {
            return ToolOutcome::failure(AgentError::new(
                codes::INVALID_ARGS,
                format!("query '{query}' takes no arguments (pass {{}})"),
            ));
        }
        if query != "commands" && !self.policy.permissions.read {
            return ToolOutcome::failure(AgentError::new(
                codes::PERMISSION_DENIED,
                format!("{} has read=false; query '{query}' is refused", self.policy.actor_label),
            ));
        }
        let result: AgentResult<Value> = match query {
            "report" => self.loop_cli.report(&self.plan).map(|text| {
                let truncated = text.len() > MAX_TOOL_RESULT_BYTES;
                let register = extract_register(&text);
                json!({
                    "ok": true,
                    "report": truncate_text(&text, MAX_TOOL_RESULT_BYTES),
                    "truncated": truncated,
                    "register": register,
                })
            }),
            "export-json" => self.loop_cli.export_json(&self.workspace, &self.plan).map(|plan| {
                let full = serde_json::to_string(&plan).map(|s| s.len()).unwrap_or(0);
                if full <= MAX_TOOL_RESULT_BYTES {
                    json!({ "ok": true, "plan": plan, "truncated": false })
                } else {
                    json!({
                        "ok": true,
                        "truncated": true,
                        "original_bytes": full,
                        "plan": bound_json(&plan, MAX_TOOL_RESULT_BYTES),
                        "note": "plan JSON exceeded the tool-result bound; use report or code mode `plan()` plus targeted queries",
                    })
                }
            }),
            "commands" => {
                let catalog = self.catalog.to_json_value();
                let full = serde_json::to_string(&catalog).map(|s| s.len()).unwrap_or(0);
                if full <= 48_000 {
                    Ok(json!({ "ok": true, "commands": catalog }))
                } else {
                    Ok(json!({ "ok": true, "truncated": true, "commands": bound_json(&catalog, 48_000) }))
                }
            }
            "sensors" => {
                let sense = discover_sensor_exe("sense", &self.loop_cli).is_some();
                let trace = discover_sensor_exe("trace", &self.loop_cli).is_some();
                Ok(json!({
                    "ok": true,
                    "sensors": {
                        "sense": { "available": sense, "tools": ["sensor_dxf", "sensor_image"], "note": "scarpa-sense subprocess; outputs stay inside the workspace" },
                        "trace": { "available": trace, "tools": ["sensor_trace"], "note": "scarpa-trace subprocess; outputs stay inside the workspace" }
                    }
                }))
            }
            other => Err(AgentError::new(
                codes::INVALID_ARGS,
                format!("unknown query '{other}'"),
            )),
        };
        match result {
            Ok(content) => ToolOutcome {
                ok: true,
                content,
                preview: None,
                proposal: None,
                error: None,
            },
            Err(e) => {
                let content = json!({ "ok": false, "query": query, "error": e.to_json() });
                ToolOutcome {
                    ok: false,
                    content,
                    preview: None,
                    proposal: None,
                    error: Some(e),
                }
            }
        }
    }

    fn execute_run_script(&self, args: &Value) -> ToolOutcome {
        let Some(obj) = args.as_object() else {
            return ToolOutcome::failure(AgentError::new(
                codes::INVALID_ARGS,
                "run_script arguments must be an object with a string 'script'",
            ));
        };
        for key in obj.keys() {
            if key != "script" && key != "description" {
                return ToolOutcome::failure(AgentError::new(
                    codes::INVALID_ARGS,
                    format!("run_script: unknown arg '{key}' (allowed: script, description)"),
                ));
            }
        }
        let Some(source) = obj.get("script").and_then(Value::as_str) else {
            return ToolOutcome::failure(AgentError::new(
                codes::INVALID_ARGS,
                "run_script: missing string arg 'script'",
            ));
        };
        let label = obj
            .get("description")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
            .unwrap_or_else(|| "run_script".to_string());
        let outcome = crate::codemode::run_script(self, source, &label);
        let content = outcome.to_tool_content();
        let preview = outcome.preview_value();
        ToolOutcome {
            ok: outcome.ok,
            content,
            preview: preview.clone(),
            proposal: outcome.proposal.clone(),
            error: outcome.error.clone(),
        }
    }
}

fn summarize_content(content: &Value) -> Value {
    if let Some(s) = content.as_str() {
        return json!({ "bytes": s.len(), "preview": truncate_text(s, 120) });
    }
    let mut map = Map::new();
    if let Some(obj) = content.as_object() {
        for (k, v) in obj {
            let keep = match v {
                Value::String(s) => Value::String(truncate_text(s, 160)),
                Value::Bool(_) | Value::Number(_) | Value::Null => v.clone(),
                Value::Array(a) => json!({ "count": a.len() }),
                Value::Object(o) => {
                    if k == "error" {
                        v.clone()
                    } else {
                        json!({ "keys": o.keys().take(8).collect::<Vec<_>>() })
                    }
                }
            };
            map.insert(k.clone(), keep);
        }
    }
    Value::Object(map)
}

/// Compose the proposal preview record for a batch from an `exec-batch --preview` result.
pub fn compose_batch_preview(
    commands: &[crate::proposals::ProposedCommand],
    batch: &Value,
) -> Value {
    let results = batch
        .get("results")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let brief: Vec<Value> = results
        .iter()
        .map(|r| {
            json!({
                "name": r.get("name").cloned().unwrap_or(Value::Null),
                "result": r.get("result").cloned().unwrap_or(Value::Null),
                "affected_ids": r.get("affected_ids").cloned().unwrap_or(json!([])),
            })
        })
        .collect();
    let result_value = if brief.len() == 1 {
        json!({ "results": brief, "result": results[0].get("result").cloned().unwrap_or(Value::Null) })
    } else {
        json!({ "results": brief })
    };
    let affected_ids = batch
        .get("affected_ids")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let before = batch.get("before_sha256").cloned().unwrap_or(Value::Null);
    let after = batch.get("after_sha256").cloned().unwrap_or(Value::Null);
    let register = batch.get("register").cloned().unwrap_or(Value::Null);
    json!({
        "ok": batch.get("ok").and_then(Value::as_bool).unwrap_or(true),
        "result": result_value,
        "change": {
            "command": "batch",
            "commands": commands.iter().map(|c| json!({"name": c.name, "args": c.args})).collect::<Vec<_>>(),
            "affected_ids": affected_ids,
            "before_sha256": before,
            "after_sha256": after,
        },
        "affected_ids": affected_ids,
        "register": register,
        "before_sha256": before,
        "after_sha256": after,
    })
}

/// Standalone helper: a compact plan-summary JSON via `scarpa-loop export-json` (used by tests/UI).
pub fn read_plan_summary(loop_cli: &LoopCli, workspace: &Path, plan: &Path) -> AgentResult<Value> {
    let plan_json = loop_cli.export_json(workspace, plan)?;
    Ok(plan_summary(&plan_json))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec_with(commands: Vec<&str>, commit: &str, allow: Vec<&str>) -> AgentSpec {
        let mut p = json!({
            "read": true, "preview": true, "commit": commit
        });
        if !allow.is_empty() {
            p["commit_command_allow"] = json!(allow);
        }
        AgentSpec::from_value(&json!({
            "schema": "scarpa.agent/1", "id": "tester", "name": "Tester", "version": 1,
            "model": {"provider": "mock", "model": "scripted"},
            "instructions": "x",
            "tools": {"commands": commands, "queries": ["report", "commands"], "sensors": [], "code_mode": false},
            "permissions": p
        }))
        .unwrap()
    }

    #[test]
    fn tool_surface_is_generated_from_catalog_and_filtered() {
        let catalog = CommandCatalog::from_json_str(
            r#"[
              {"name":"report","version":1,"args":[],"mutates":"none","requires_confirm":false},
              {"name":"drawing.line.create","version":1,"summary":"Create a line.","description":"d","args":[{"name":"layer","type":"layer_name","required":true}],"mutates":"document","requires_confirm":false},
              {"name":"drawing.erase","version":1,"summary":"Erase.","description":"d","args":[{"name":"id","type":"entity_id","required":true}],"mutates":"document","requires_confirm":true},
              {"name":"layer.set","version":1,"summary":"Set layer.","description":"d","args":[],"mutates":"document","requires_confirm":false},
              {"name":"sheet.viewport.delete","version":1,"summary":"Delete vp.","description":"d","args":[],"mutates":"document","requires_confirm":false}
            ]"#,
        )
        .unwrap();
        let spec = spec_with(vec!["drawing.*", "layer.set"], "confirm", vec![]);
        let tools = build_tool_surface(&spec, &catalog).unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["drawing_line_create", "drawing_erase", "layer_set", "report", "commands"]);
        let erase = tools.iter().find(|t| t.name == "drawing_erase").unwrap();
        assert!(erase.description.contains("Destructive"));
        assert!(erase.description.contains("confirm"));
        let line = tools.iter().find(|t| t.name == "drawing_line_create").unwrap();
        assert_eq!(line.kind, ToolKind::Command { command: "drawing.line.create".into(), version: 1 });

        // checker: read-only surface
        let checker = spec_with(vec![], "never", vec![]);
        let tools = build_tool_surface(&checker, &catalog).unwrap();
        assert_eq!(tools.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), vec!["report", "commands"]);
    }

    #[test]
    fn code_mode_tool_listed_only_when_enabled() {
        let catalog = CommandCatalog::from_json_str("[]").unwrap();
        let mut spec = spec_with(vec![], "never", vec![]);
        assert!(!build_tool_surface(&spec, &catalog).unwrap().iter().any(|t| t.name == "run_script"));
        spec.tools.code_mode = true;
        let tools = build_tool_surface(&spec, &catalog).unwrap();
        let rs = tools.iter().find(|t| t.name == "run_script").unwrap();
        assert_eq!(rs.kind, ToolKind::RunScript);
        assert!(rs.description.contains("Rhai"));
    }

    #[test]
    fn compose_batch_preview_shape() {
        let commands = vec![
            crate::proposals::ProposedCommand { name: "drawing.line.create".into(), version: 1, args: json!({"layer":"a","a_um":[0,0],"b_um":[1,0]}) },
            crate::proposals::ProposedCommand { name: "layer.create".into(), version: 1, args: json!({"name":"l"}) },
        ];
        let batch = json!({
            "schema": "scarpa.command.batch.result/1", "ok": true, "mode": "preview",
            "results": [
                {"ok": true, "name": "drawing.line.create", "version": 1, "result": {"entity_id": "e1"}, "affected_ids": ["e1"]},
                {"ok": true, "name": "layer.create", "version": 1, "result": {"layer": "l"}, "affected_ids": []}
            ],
            "affected_ids": ["e1"], "before_sha256": "b", "after_sha256": "a",
            "register": "FACTS 0 / DERIVED 1 / ESTIMATES 0 / PROPOSED 0 / not claimed: x"
        });
        let p = compose_batch_preview(&commands, &batch);
        assert_eq!(p["ok"], true);
        assert_eq!(p["affected_ids"], json!(["e1"]));
        assert_eq!(p["result"]["results"].as_array().unwrap().len(), 2);
        assert_eq!(p["change"]["commands"].as_array().unwrap().len(), 2);
        assert_eq!(p["register"], batch["register"]);
        assert_eq!(p["before_sha256"], "b");
        assert_eq!(p["after_sha256"], "a");
    }
}
