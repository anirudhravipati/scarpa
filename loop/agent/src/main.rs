//! `scarpa-agent` — CLI wrapper around the `scarpa-agent` library.
//!
//! Commands: `list`, `show ID`, `run`, `script`, `proposals list|accept|reject`, `help`, `version`.
//! Exit codes: 0 ok, 1 typed failure, 2 usage. Typed failures print
//! `scarpa-agent for <path>: <code>: <reason>` on stderr.

use scarpa_agent::catalog::{resolve_loop_exe, CommandCatalog};
use scarpa_agent::codemode::run_script;
use scarpa_agent::context::{load_context_texts, SessionContext};
use scarpa_agent::error::{codes, AgentError, AgentResult};
use scarpa_agent::loop_cli::LoopCli;
use scarpa_agent::proposals::{default_audit_path, default_proposals_path, ProposalStore};
use scarpa_agent::provider::{MockProvider, ModelProvider, OpenAiCompatibleProvider};
use scarpa_agent::registry::{workspace_registry_options, AgentRegistry};
use scarpa_agent::session::{AgentEvent, AgentSession, SessionConfig};
use scarpa_agent::spec::{is_token, AgentSpec, CommitMode, Permissions};
use scarpa_agent::tools::{AgentPolicy, ToolContext};
use scarpa_agent::util::{sanitize_token, truncate_text};
use scarpa_agent::AuditLog;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const HELP: &str = "\
scarpa-agent — Scarpa Agent SDK CLI (declarative agents, proposals, sandboxed Rhai code mode)

USAGE:
  scarpa-agent list        [--agents-dir DIR]... [--workspace DIR] [--json]
  scarpa-agent show ID     [--agents-dir DIR]... [--workspace DIR] [--json]
  scarpa-agent run         --agent ID --plan PLAN.scarpa --prompt TEXT
                           [--provider mock|openai] [--scenario PATH] [--jsonl]
                           [--audit PATH] [--proposals PATH] [--allow-commit] [--approver NAME]
                           [--selection ID,ID...] [--active-space ID] [--conventions-file PATH]
                           [--agents-dir DIR]... [--workspace DIR] [--loop-exe PATH]
                           [--session ID]
  scarpa-agent script      --file X.rhai --plan PLAN.scarpa
                           [--agent ID | [--permissions never|confirm|auto] [--allow-command NAME]...
                            [--preview|--propose] [--max-ops N] [--timeout-ms N] [--max-commands N]]
                           [--name ID] [--audit PATH] [--proposals PATH] [--session ID]
                           [--agents-dir DIR]... [--workspace DIR] [--loop-exe PATH] [--json]
  scarpa-agent proposals list | accept ID | reject ID
                           [--proposals PATH] [--plan PLAN.scarpa] [--audit PATH]
                           [--approver NAME] [--reason TEXT] [--workspace DIR]
                           [--loop-exe PATH] [--json]
  scarpa-agent help | --help | -h
  scarpa-agent version | --version

POLICY:
  Agents are data (scarpa.agent/1 JSON). Built-in specs live in loop/agent/agents/*.json; user
  specs come from --agents-dir, $SCARPA_AGENTS_DIR and <workspace>/agents/*.json. Duplicate ids
  are refused. commit='never' can only read/preview; commit='confirm' (default) records pending
  proposals and never writes the plan; commit='auto' executes directly only exact non-destructive
  commands in commit_command_allow. --allow-commit is the human's approval of proposals created
  by a SUCCESSFULLY COMPLETED run (policy 'confirm' only); a failed, budget-exceeded, timed-out
  or cancelled run never auto-accepts — its proposals stay pending and the plan is untouched.
  The flag never widens an agent's spec.

STATE:
  Default audit log:  <workspace>/.scarpa-agent/audit.jsonl (append-only JSONL)
  Default proposals:  <workspace>/.scarpa-agent/proposals.json  (workspace = --workspace or the plan's folder)
  proposals accept: without --plan the stored proposal.plan must be a plain file inside the
  proposal store's workspace (the parent of the store directory); pass --plan explicitly to
  accept a plan stored elsewhere. read=false runs never read or hash plan bytes (no plan hash
  fields in Done/JSONL output).

EXIT CODES:
  0 ok; 1 typed failure (`scarpa-agent for <path>: <code>: <reason>` on stderr); 2 usage.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run(&args);
    std::process::exit(code);
}

fn run(args: &[String]) -> i32 {
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        eprintln!("scarpa-agent for usage: missing command (try `scarpa-agent help`)");
        return 2;
    };
    let rest = &args[1..];
    match cmd {
        "help" | "--help" | "-h" => {
            println!("{HELP}");
            0
        }
        "version" | "--version" | "-V" => {
            println!("scarpa-agent {} ({})", scarpa_agent::VERSION, scarpa_agent::TARGET);
            0
        }
        "list" => cmd_list(rest),
        "show" => cmd_show(rest),
        "run" => cmd_run(rest),
        "script" => cmd_script(rest),
        "proposals" => cmd_proposals(rest),
        other => {
            eprintln!("scarpa-agent for usage: unknown command '{other}' (try `scarpa-agent help`)");
            2
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------------------------

fn split_flag(arg: &str) -> (&str, Option<String>) {
    if arg.starts_with("--") {
        if let Some((f, v)) = arg.split_once('=') {
            return (f, Some(v.to_string()));
        }
    }
    (arg, None)
}

fn flag_value(a: &[String], i: &mut usize, inline: Option<String>, flag: &str) -> AgentResult<String> {
    if let Some(v) = inline {
        if v.is_empty() {
            return Err(AgentError::usage(format!("{flag} requires a non-empty value")));
        }
        return Ok(v);
    }
    if *i + 1 >= a.len() {
        return Err(AgentError::usage(format!("{flag} requires a value")));
    }
    *i += 1;
    Ok(a[*i].clone())
}

fn reject_inline(inline: Option<String>, flag: &str) -> AgentResult<()> {
    if inline.is_some() {
        Err(AgentError::usage(format!("{flag} takes no value")))
    } else {
        Ok(())
    }
}

fn no_positionals(positionals: &[String], what: &str) -> AgentResult<()> {
    if positionals.is_empty() {
        Ok(())
    } else {
        Err(AgentError::usage(format!(
            "unexpected argument(s) for {what}: {}",
            positionals.join(" ")
        )))
    }
}

/// Print a typed failure (or usage error) and return its exit code.
fn report_err(path: &str, err: &AgentError) -> i32 {
    if err.code == codes::USAGE {
        eprintln!("scarpa-agent for usage: {}", err.message);
        2
    } else {
        eprintln!("scarpa-agent for {path}: {err}");
        1
    }
}

fn parse_positive_u64(value: &str, flag: &str) -> AgentResult<u64> {
    value
        .parse::<u64>()
        .map_err(|_| AgentError::usage(format!("{flag} expects a non-negative integer, got {value:?}")))
}

fn timestamp_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:x}", nanos & 0xffff_ffff_ffff)
}

/// Default session id: `<agent>-<timestamp hex>` (a token, distinct per CLI run).
fn default_session_id(agent_id: &str) -> String {
    format!("{}-{}", sanitize_token(agent_id, "agent"), timestamp_token())
}

fn parse_session_id(explicit: Option<String>, default_agent: &str) -> AgentResult<String> {
    match explicit {
        Some(id) => {
            if !is_token(&id) {
                Err(AgentError::usage(format!(
                    "--session must be a token (letters, digits, '_', '-', '.', '#') of at most 64 characters, got {id:?}"
                )))
            } else {
                Ok(id)
            }
        }
        None => Ok(default_session_id(default_agent)),
    }
}

fn parse_selection(csv: Option<&str>) -> AgentResult<Vec<String>> {
    let Some(csv) = csv else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for part in csv.split(',') {
        let id = part.trim();
        if id.is_empty() {
            continue;
        }
        if !is_token(id) {
            return Err(AgentError::usage(format!(
                "--selection expects comma-separated entity ids that are tokens, got {id:?}"
            )));
        }
        if !out.iter().any(|x: &String| x == id) {
            out.push(id.to_string());
        }
    }
    Ok(out)
}

fn parse_active_space(value: Option<&str>) -> AgentResult<Option<String>> {
    match value {
        None => Ok(None),
        Some(v) => {
            if !is_token(v) {
                Err(AgentError::usage(format!(
                    "--active-space expects 'model' or a sheet id token, got {v:?}"
                )))
            } else {
                Ok(Some(v.to_string()))
            }
        }
    }
}

fn load_loop_and_catalog(explicit: Option<&Path>) -> AgentResult<(PathBuf, CommandCatalog)> {
    let exe = resolve_loop_exe(explicit)?;
    let catalog = CommandCatalog::load_from_exe(&exe)?;
    Ok((exe, catalog))
}

fn load_registry(workspace: &Path, dirs: &[PathBuf], catalog: &CommandCatalog) -> AgentResult<AgentRegistry> {
    let opts = workspace_registry_options(workspace, dirs);
    AgentRegistry::load(&opts, catalog)
}

fn canonical_plan(plan: &Path) -> AgentResult<PathBuf> {
    if !plan.is_file() {
        return Err(AgentError::new(
            codes::IO,
            format!("plan file '{}' does not exist", plan.display()),
        ));
    }
    std::fs::canonicalize(plan)
        .map(|p| scarpa_agent::util::normalize_path(&p))
        .map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("cannot resolve plan '{}': {e}", plan.display()),
            )
        })
}

fn canonical_workspace(explicit: Option<&Path>, plan: &Path) -> AgentResult<PathBuf> {
    let ws = match explicit {
        Some(w) => w.to_path_buf(),
        None => plan
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    if !ws.is_dir() {
        return Err(AgentError::new(
            codes::IO,
            format!("workspace '{}' is not a directory", ws.display()),
        ));
    }
    std::fs::canonicalize(&ws)
        .map(|p| scarpa_agent::util::normalize_path(&p))
        .map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("cannot resolve workspace '{}': {e}", ws.display()),
            )
        })
}

fn write_stdout_line(line: &str) {
    println!("{line}");
    let _ = std::io::stdout().flush();
}

fn short_sha(sha: &str) -> &str {
    if sha.len() >= 12 {
        &sha[..12]
    } else {
        sha
    }
}

/// Group repeated command names for readable summaries: `drawing.line.create × 50`.
fn grouped_command_summary<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let mut groups: Vec<(String, usize)> = Vec::new();
    for name in names {
        if let Some(entry) = groups.iter_mut().find(|(n, _)| n == name) {
            entry.1 += 1;
        } else {
            groups.push((name.to_string(), 1));
        }
    }
    groups
        .into_iter()
        .map(|(name, count)| {
            if count > 1 {
                format!("{name} × {count}")
            } else {
                name
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

// ---------------------------------------------------------------------------------------------
// list / show
// ---------------------------------------------------------------------------------------------

fn cmd_list(args: &[String]) -> i32 {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut workspace: Option<PathBuf> = None;
    let mut json_out = false;
    let mut positionals: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        let parsed: AgentResult<()> = (|| {
            match flag {
                "--agents-dir" => {
                    dirs.push(PathBuf::from(flag_value(args, &mut i, inline, flag)?));
                }
                "--workspace" => {
                    workspace = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?));
                }
                "--json" => {
                    reject_inline(inline, flag)?;
                    json_out = true;
                }
                other if !other.starts_with("--") => positionals.push(args[i].clone()),
                other => return Err(AgentError::usage(format!("unknown option {other} for list"))),
            }
            Ok(())
        })();
        if let Err(e) = parsed {
            return report_err("agents", &e);
        }
        i += 1;
    }
    if let Err(e) = no_positionals(&positionals, "list") {
        return report_err("agents", &e);
    }
    let ws = workspace.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let result: AgentResult<String> = (|| {
        let (_exe, catalog) = load_loop_and_catalog(None)?;
        let registry = load_registry(&ws, &dirs, &catalog)?;
        if json_out {
            Ok(serde_json::to_string_pretty(&registry.list_json()).unwrap_or_else(|_| "[]".into()))
        } else {
            Ok(registry.list_text())
        }
    })();
    match result {
        Ok(text) => {
            print!("{text}");
            if !text.ends_with('\n') {
                println!();
            }
            0
        }
        Err(e) => report_err(&ws.display().to_string(), &e),
    }
}

fn cmd_show(args: &[String]) -> i32 {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut workspace: Option<PathBuf> = None;
    let mut json_out = false;
    let mut positionals: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        let parsed: AgentResult<()> = (|| {
            match flag {
                "--agents-dir" => dirs.push(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
                "--workspace" => workspace = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
                "--json" => {
                    reject_inline(inline, flag)?;
                    json_out = true;
                }
                other if !other.starts_with("--") => positionals.push(args[i].clone()),
                other => return Err(AgentError::usage(format!("unknown option {other} for show"))),
            }
            Ok(())
        })();
        if let Err(e) = parsed {
            return report_err("agents", &e);
        }
        i += 1;
    }
    if positionals.len() != 1 {
        return report_err("agents", &AgentError::usage("show needs exactly one agent ID"));
    }
    let id = &positionals[0];
    let ws = workspace.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let result: AgentResult<String> = (|| {
        let (_exe, catalog) = load_loop_and_catalog(None)?;
        let registry = load_registry(&ws, &dirs, &catalog)?;
        let spec = registry.require(id)?;
        if json_out {
            Ok(serde_json::to_string_pretty(spec).unwrap_or_else(|_| "{}".into()))
        } else {
            registry.show_text(id)
        }
    })();
    match result {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(e) => report_err(id, &e),
    }
}

// ---------------------------------------------------------------------------------------------
// run
// ---------------------------------------------------------------------------------------------

fn print_human_event(event: &AgentEvent) {
    match event {
        AgentEvent::Session {
            session,
            agent,
            plan,
            provider,
        } => write_stdout_line(&format!(
            "session {session} — agent {agent} on {} (provider {provider})",
            Path::new(plan)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| plan.clone())
        )),
        AgentEvent::Context { bytes, truncated } => write_stdout_line(&format!(
            "[context] {bytes} bytes{}",
            if *truncated { " (bounded; truncated)" } else { "" }
        )),
        AgentEvent::Text { text } => write_stdout_line(&format!("[text] {text}")),
        AgentEvent::ToolCall { tool, args, .. } => {
            let compact = serde_json::to_string(args).unwrap_or_else(|_| "{}".into());
            write_stdout_line(&format!("[tool] {tool} {}", truncate_text(&compact, 300)));
        }
        AgentEvent::Preview { name, preview, .. } => {
            let ok = preview.get("ok").and_then(Value::as_bool).unwrap_or(false);
            if ok {
                let affected: Vec<String> = preview
                    .get("affected_ids")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();
                let register = preview.get("register").and_then(Value::as_str).unwrap_or("");
                write_stdout_line(&format!(
                    "[preview] {name} ok affected=[{}] {register}",
                    affected.join(", ")
                ));
            } else {
                let reason = preview
                    .get("error")
                    .map(|e| {
                        format!(
                            "{}: {}",
                            e.get("code").and_then(Value::as_str).unwrap_or("Error"),
                            e.get("message").and_then(Value::as_str).unwrap_or("preview failed")
                        )
                    })
                    .unwrap_or_else(|| "preview failed".to_string());
                write_stdout_line(&format!("[preview] {name} refused — {reason}"));
            }
        }
        AgentEvent::Proposal { proposal } => {
            let names = grouped_command_summary(proposal.commands.iter().map(|c| c.name.as_str()));
            write_stdout_line(&format!(
                "[proposal] {} pending — {} command(s): {} — base {}",
                proposal.id,
                proposal.commands.len(),
                names,
                short_sha(&proposal.base_sha256)
            ));
        }
        AgentEvent::Commit {
            name,
            result,
            after_sha256,
            ..
        } => {
            let affected = result
                .get("affected_ids")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            write_stdout_line(&format!(
                "[commit] auto {name} affected=[{affected}] after={}",
                short_sha(after_sha256)
            ));
        }
        AgentEvent::ToolResult { .. } => {}
        AgentEvent::Error { error, fatal } => {
            write_stdout_line(&format!(
                "[error] {} {error}",
                if *fatal { "fatal" } else { "non-fatal" }
            ));
        }
        AgentEvent::Done { ok, summary } => {
            write_stdout_line(&format!(
                "[done] {} stop={} steps={} tool_calls={} proposals={} auto_committed={} plan_changed={} tokens={}",
                if *ok { "ok" } else { "failed" },
                summary.stop_reason,
                summary.steps,
                summary.tool_calls,
                summary.proposal_ids.len(),
                summary.auto_committed,
                if summary.plan_changed { "yes" } else { "no" },
                summary.tokens_used
            ));
            if summary.plan_changed {
                write_stdout_line(&format!(
                    "       plan changed: {} -> {}",
                    summary.plan_before_sha256.as_deref().map(short_sha).unwrap_or("-"),
                    summary.plan_after_sha256.as_deref().map(short_sha).unwrap_or("-")
                ));
            }
            if !summary.proposal_ids.is_empty() {
                write_stdout_line(&format!(
                    "       pending proposals: {} — accept with `scarpa-agent proposals accept <id> --proposals <path>`",
                    summary.proposal_ids.join(", ")
                ));
            }
        }
    }
}

struct RunArgs {
    agent: Option<String>,
    plan: Option<PathBuf>,
    prompt: Option<String>,
    provider: Option<String>,
    scenario: Option<PathBuf>,
    jsonl: bool,
    audit: Option<PathBuf>,
    proposals: Option<PathBuf>,
    allow_commit: bool,
    approver: String,
    selection: Option<String>,
    active_space: Option<String>,
    conventions_file: Option<PathBuf>,
    agents_dirs: Vec<PathBuf>,
    workspace: Option<PathBuf>,
    loop_exe: Option<PathBuf>,
    session: Option<String>,
}

impl RunArgs {
    fn empty() -> Self {
        RunArgs {
            agent: None,
            plan: None,
            prompt: None,
            provider: None,
            scenario: None,
            jsonl: false,
            audit: None,
            proposals: None,
            allow_commit: false,
            approver: "human:cli".to_string(),
            selection: None,
            active_space: None,
            conventions_file: None,
            agents_dirs: Vec::new(),
            workspace: None,
            loop_exe: None,
            session: None,
        }
    }
}

fn parse_run_args(args: &[String]) -> AgentResult<RunArgs> {
    let mut out = RunArgs::empty();
    let mut positionals: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        match flag {
            "--agent" => out.agent = Some(flag_value(args, &mut i, inline, flag)?),
            "--plan" => out.plan = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
            "--prompt" => out.prompt = Some(flag_value(args, &mut i, inline, flag)?),
            "--provider" => out.provider = Some(flag_value(args, &mut i, inline, flag)?),
            "--scenario" => out.scenario = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
            "--jsonl" => {
                reject_inline(inline, flag)?;
                out.jsonl = true;
            }
            "--audit" => out.audit = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
            "--proposals" => out.proposals = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
            "--allow-commit" => {
                reject_inline(inline, flag)?;
                out.allow_commit = true;
            }
            "--approver" => out.approver = flag_value(args, &mut i, inline, flag)?,
            "--selection" => out.selection = Some(flag_value(args, &mut i, inline, flag)?),
            "--active-space" => out.active_space = Some(flag_value(args, &mut i, inline, flag)?),
            "--conventions-file" => {
                out.conventions_file = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?))
            }
            "--agents-dir" => out.agents_dirs.push(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
            "--workspace" => out.workspace = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
            "--loop-exe" => out.loop_exe = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
            "--session" => out.session = Some(flag_value(args, &mut i, inline, flag)?),
            other if !other.starts_with("--") => positionals.push(args[i].clone()),
            other => return Err(AgentError::usage(format!("unknown option {other} for run"))),
        }
        i += 1;
    }
    no_positionals(&positionals, "run")?;
    Ok(out)
}

fn provider_choice_from_flag(spec: &AgentSpec, flag: Option<&str>) -> AgentResult<String> {
    match flag {
        Some("mock") => Ok("mock".to_string()),
        Some("openai") => Ok("openai".to_string()),
        Some(other) => Err(AgentError::usage(format!(
            "--provider must be 'mock' or 'openai', got {other:?}"
        ))),
        None => Ok(match spec.model.provider {
            scarpa_agent::spec::ProviderKind::Mock => "mock".to_string(),
            scarpa_agent::spec::ProviderKind::OpenAiCompatible => "openai".to_string(),
        }),
    }
}

fn build_provider(
    spec: &AgentSpec,
    choice: &str,
    scenario: Option<&Path>,
    workspace: &Path,
) -> Result<Box<dyn ModelProvider>, (String, AgentError)> {
    let plan_label = "provider".to_string();
    match choice {
        "mock" => {
            let scenario_path: Option<PathBuf> = scenario
                .map(Path::to_path_buf)
                .or_else(|| {
                    std::env::var("SCARPA_MOCK_SCENARIO")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                        .map(PathBuf::from)
                })
                .or_else(|| {
                    // `model.model` may name a workspace-relative scenario file. Re-check the
                    // confined-path rule and canonicalize so a link/junction inside the
                    // workspace cannot redirect the read outside it.
                    if spec.model.model.ends_with(".json") {
                        if !scarpa_agent::spec::is_relative_confined_path(&spec.model.model) {
                            return None;
                        }
                        let p = workspace.join(&spec.model.model);
                        let root = std::fs::canonicalize(workspace).ok()?;
                        let resolved = std::fs::canonicalize(&p).ok()?;
                        if resolved.starts_with(&root) && resolved.is_file() {
                            return Some(scarpa_agent::util::normalize_path(&resolved));
                        }
                    }
                    None
                });
            match scenario_path {
                Some(p) => MockProvider::from_file(&p)
                    .map(|p| Box::new(p) as Box<dyn ModelProvider>)
                    .map_err(|e| (p.display().to_string(), e)),
                None => Err((
                    plan_label,
                    AgentError::new(
                        codes::PROVIDER_CONFIG,
                        "the mock provider needs a scripted scenario: pass --scenario PATH, set SCARPA_MOCK_SCENARIO, or name a workspace-relative .json file in model.model",
                    ),
                )),
            }
        }
        "openai" => {
            let base = spec.model.base_url.clone().ok_or_else(|| {
                (
                    plan_label.clone(),
                    AgentError::new(
                        codes::PROVIDER_CONFIG,
                        "model.base_url is required for the openai-compatible provider",
                    ),
                )
            })?;
            let env_name = spec.model.api_key_env.clone().ok_or_else(|| {
                (
                    plan_label.clone(),
                    AgentError::new(
                        codes::PROVIDER_CONFIG,
                        "model.api_key_env (the name of the environment variable holding the API key) is required for the openai-compatible provider",
                    ),
                )
            })?;
            let timeout = Duration::from_millis(spec.permissions.timeout_ms);
            OpenAiCompatibleProvider::new(&base, &spec.model.model, &env_name, timeout)
                .map(|p| Box::new(p) as Box<dyn ModelProvider>)
                .map_err(|e| (plan_label, e))
        }
        other => Err((
            plan_label,
            AgentError::usage(format!("unknown provider {other:?}")),
        )),
    }
}

fn cmd_run(args: &[String]) -> i32 {
    let ra = match parse_run_args(args) {
        Ok(ra) => ra,
        Err(e) => return report_err("run", &e),
    };
    let plan_arg = match &ra.plan {
        Some(p) => p.clone(),
        None => return report_err("run", &AgentError::usage("run needs --plan PLAN.scarpa")),
    };
    let plan_display = plan_arg.display().to_string();
    let agent_id = match &ra.agent {
        Some(a) => a.clone(),
        None => return report_err("run", &AgentError::usage("run needs --agent ID")),
    };
    let prompt = match &ra.prompt {
        Some(p) if !p.trim().is_empty() => p.clone(),
        Some(_) => return report_err("run", &AgentError::usage("--prompt must not be empty")),
        None => return report_err("run", &AgentError::usage("run needs --prompt TEXT")),
    };
    let selection = match parse_selection(ra.selection.as_deref()) {
        Ok(s) => s,
        Err(e) => return report_err(&plan_display, &e),
    };
    let active_space = match parse_active_space(ra.active_space.as_deref()) {
        Ok(s) => s,
        Err(e) => return report_err(&plan_display, &e),
    };
    let session_id = match parse_session_id(ra.session.clone(), &agent_id) {
        Ok(s) => s,
        Err(e) => return report_err(&plan_display, &e),
    };

    // Resolve plan/workspace/catalog/registry/spec/provider.
    let prepared: AgentResult<(PathBuf, AgentSpec, AgentSession)> = (|| {
        let plan = canonical_plan(&plan_arg)?;
        let workspace = canonical_workspace(ra.workspace.as_deref(), &plan)?;
        let (exe, catalog) = load_loop_and_catalog(ra.loop_exe.as_deref())?;
        let registry = load_registry(&workspace, &ra.agents_dirs, &catalog)?;
        let spec = registry.require(&agent_id)?.clone();
        let choice = provider_choice_from_flag(&spec, ra.provider.as_deref())?;
        let provider = build_provider(&spec, &choice, ra.scenario.as_deref(), &workspace)
            .map_err(|(_, e)| e)?;
        let (conventions, notes) = load_context_texts(&workspace, &plan, &spec, ra.conventions_file.as_deref())?;
        let context = SessionContext {
            selection,
            active_space,
            conventions,
            notes,
        };
        let mut config = SessionConfig::new(&workspace, &plan, &session_id);
        config.context = context;
        config.loop_exe = Some(exe);
        config.audit_path = ra.audit.clone();
        config.proposals_path = ra.proposals.clone();
        let catalog = Arc::new(catalog);
        let session = AgentSession::spawn_with(spec.clone(), config, provider, catalog.clone())?;
        Ok((plan, spec, session))
    })();
    let (_workspace, spec, mut session) = match prepared {
        Ok(v) => v,
        Err(e) => {
            // Provider/scenario failures may name another path in their message; the plan path is
            // the primary target for run errors unless the error is about the agent id.
            let path = if e.code == codes::UNKNOWN_AGENT {
                agent_id.clone()
            } else {
                plan_display.clone()
            };
            return report_err(&path, &e);
        }
    };
    let context = session.config.context.clone();
    let plan = session.config.plan.clone();
    let count_plan = plan_display.clone();

    // Run with streaming sink (JSONL or human summary).
    let mut seq: u64 = 0;
    let mut report = {
        let jsonl = ra.jsonl;
        let mut sink = |event: &AgentEvent| {
            seq += 1;
            if jsonl {
                let value = event.to_stream_value(seq);
                match serde_json::to_string(&value) {
                    Ok(line) => write_stdout_line(&line),
                    Err(_) => {}
                }
            } else {
                print_human_event(event);
            }
        };
        session.run_streaming(&prompt, &context, &mut sink)
    };

    let mut exit_code = if report.ok { 0 } else { 1 };

    // --allow-commit: the invoking human approves the proposals created by this run. Policy
    // stays authoritative: only commit=confirm proposals can exist; never/auto are unaffected.
    if ra.allow_commit {
        match spec.permissions.commit {
            CommitMode::Never => {
                if ra.jsonl {
                    write_stdout_line(
                        &json!({"type": "note", "note": "--allow-commit has no effect: commit policy is 'never'"}).to_string(),
                    );
                } else {
                    write_stdout_line("[note] --allow-commit has no effect: commit policy is 'never'");
                }
            }
            CommitMode::Auto => {
                if ra.jsonl {
                    write_stdout_line(
                        &json!({"type": "note", "note": "--allow-commit has no effect: commit policy is 'auto' (the allowlist is authoritative)"}).to_string(),
                    );
                } else {
                    write_stdout_line("[note] --allow-commit has no effect: commit policy is 'auto' (the allowlist is authoritative)");
                }
            }
            CommitMode::Confirm => {
                if !report.accept_eligible() {
                    // A failed, budget-exceeded, timed-out or cancelled run is never eligible for
                    // --allow-commit: the plan is not changed and pending proposals stay pending.
                    let stop = report.summary.stop_reason.clone();
                    let pending = report.summary.proposal_ids.clone();
                    if ra.jsonl {
                        write_stdout_line(
                            &json!({
                                "type": "allow_commit_skipped",
                                "reason": "the run did not complete successfully; --allow-commit only applies to completed runs",
                                "stop_reason": stop,
                                "pending_proposals": pending,
                                "plan_changed": false,
                            })
                            .to_string(),
                        );
                    } else {
                        write_stdout_line(&format!(
                            "[allow-commit] skipped: run did not complete successfully (stop={stop}); the plan was not changed{}",
                            if pending.is_empty() {
                                String::new()
                            } else {
                                format!(
                                    " and {} proposal(s) stay pending ({}) — accept explicitly with `scarpa-agent proposals accept <id>` if you still want them",
                                    pending.len(),
                                    pending.join(", ")
                                )
                            }
                        ));
                    }
                } else {
                    match session.accept_run_proposals(&report, Some(&plan), &ra.approver) {
                        Err(e) => {
                            // Defensive: eligibility was checked above; never accept on failure.
                            eprintln!("scarpa-agent for {}: {e}", plan.display());
                            exit_code = 1;
                        }
                        Ok(acceptance) => {
                            if acceptance.accepted.len() + acceptance.failures.len() > 1 && !ra.jsonl {
                                write_stdout_line(&format!(
                                    "[note] {} proposals were created against the same base plan; accepting the first changes the plan, so later ones are refused as stale. Accept them one at a time from separate runs, or re-run after accepting one.",
                                    acceptance.accepted.len() + acceptance.failures.len()
                                ));
                            }
                            for (id, e) in &acceptance.failures {
                                eprintln!("scarpa-agent for {}: proposal '{}' was not accepted: {e}", plan.display(), id);
                                exit_code = 1;
                            }
                            for out in &acceptance.accepted {
                                if ra.jsonl {
                                    write_stdout_line(
                                        &json!({
                                            "type": "accepted",
                                            "proposal_id": out.proposal.id,
                                            "approver": ra.approver,
                                            "actor": out.proposal.actor,
                                            "before_sha256": out.before_sha256,
                                            "after_sha256": out.after_sha256,
                                            "affected_ids": out.proposal.accepted.as_ref().map(|a| a.affected_ids.clone()).unwrap_or_default(),
                                        })
                                        .to_string(),
                                    );
                                } else {
                                    write_stdout_line(&format!(
                                        "[accepted] {} by {} — after={} ({})",
                                        out.proposal.id,
                                        ra.approver,
                                        short_sha(&out.after_sha256),
                                        out.proposal.accepted.as_ref().map(|a| a.register.clone()).unwrap_or_default()
                                    ));
                                }
                                // Reflect the changed plan in the summary for the caller.
                                report.summary.plan_changed = true;
                                report.summary.plan_after_sha256 = Some(out.after_sha256.clone());
                            }
                        }
                    }
                }
            }
        }
    }

    if !report.ok {
        // Typed stderr line for the fatal error (the event stream/summary already shows it).
        if let Some((err, _)) = report.errors().into_iter().find(|(_, fatal)| *fatal) {
            eprintln!("scarpa-agent for {count_plan}: {err}");
        }
    } else if !ra.jsonl && report.summary.proposal_ids.is_empty() && !report.summary.plan_changed {
        write_stdout_line("[note] the plan file was not changed");
    }
    exit_code
}

// ---------------------------------------------------------------------------------------------
// script
// ---------------------------------------------------------------------------------------------

struct ScriptArgs {
    file: Option<PathBuf>,
    plan: Option<PathBuf>,
    agent: Option<String>,
    permissions: Option<String>,
    allow_commands: Vec<String>,
    preview: bool,
    propose: bool,
    max_ops: Option<u64>,
    timeout_ms: Option<u64>,
    max_commands: Option<u64>,
    name: Option<String>,
    audit: Option<PathBuf>,
    proposals: Option<PathBuf>,
    session: Option<String>,
    agents_dirs: Vec<PathBuf>,
    workspace: Option<PathBuf>,
    loop_exe: Option<PathBuf>,
    json: bool,
}

fn cmd_script(args: &[String]) -> i32 {
    let mut sa = ScriptArgs {
        file: None,
        plan: None,
        agent: None,
        permissions: None,
        allow_commands: Vec::new(),
        preview: false,
        propose: false,
        max_ops: None,
        timeout_ms: None,
        max_commands: None,
        name: None,
        audit: None,
        proposals: None,
        session: None,
        agents_dirs: Vec::new(),
        workspace: None,
        loop_exe: None,
        json: false,
    };
    let mut positionals: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let (flag, inline) = split_flag(&args[i]);
        let parsed: AgentResult<()> = (|| {
            match flag {
                "--file" => sa.file = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
                "--plan" => sa.plan = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
                "--agent" => sa.agent = Some(flag_value(args, &mut i, inline, flag)?),
                "--permissions" => sa.permissions = Some(flag_value(args, &mut i, inline, flag)?),
                "--allow-command" => sa.allow_commands.push(flag_value(args, &mut i, inline, flag)?),
                "--preview" => {
                    reject_inline(inline, flag)?;
                    sa.preview = true;
                }
                "--propose" => {
                    reject_inline(inline, flag)?;
                    sa.propose = true;
                }
                "--max-ops" => {
                    let v = flag_value(args, &mut i, inline, flag)?;
                    sa.max_ops = Some(parse_positive_u64(&v, flag)?);
                }
                "--timeout-ms" => {
                    let v = flag_value(args, &mut i, inline, flag)?;
                    sa.timeout_ms = Some(parse_positive_u64(&v, flag)?);
                }
                "--max-commands" => {
                    let v = flag_value(args, &mut i, inline, flag)?;
                    sa.max_commands = Some(parse_positive_u64(&v, flag)?);
                }
                "--name" => sa.name = Some(flag_value(args, &mut i, inline, flag)?),
                "--audit" => sa.audit = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
                "--proposals" => sa.proposals = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
                "--session" => sa.session = Some(flag_value(args, &mut i, inline, flag)?),
                "--agents-dir" => sa.agents_dirs.push(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
                "--workspace" => sa.workspace = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
                "--loop-exe" => sa.loop_exe = Some(PathBuf::from(flag_value(args, &mut i, inline, flag)?)),
                "--json" => {
                    reject_inline(inline, flag)?;
                    sa.json = true;
                }
                other if !other.starts_with("--") => positionals.push(args[i].clone()),
                other => return Err(AgentError::usage(format!("unknown option {other} for script"))),
            }
            Ok(())
        })();
        if let Err(e) = parsed {
            return report_err("script", &e);
        }
        i += 1;
    }
    if let Err(e) = no_positionals(&positionals, "script") {
        return report_err("script", &e);
    }
    let file_arg = match &sa.file {
        Some(f) => f.clone(),
        None => return report_err("script", &AgentError::usage("script needs --file X.rhai")),
    };
    let file_display = file_arg.display().to_string();
    let plan_arg = match &sa.plan {
        Some(p) => p.clone(),
        None => return report_err(&file_display, &AgentError::usage("script needs --plan PLAN.scarpa")),
    };
    let plan_display = plan_arg.display().to_string();

    // CLI flag consistency (usage errors exit 2).
    let flag_check: AgentResult<()> = (|| {
        if sa.preview && sa.propose {
            return Err(AgentError::usage("--preview and --propose are mutually exclusive"));
        }
        if sa.agent.is_some() {
            if sa.permissions.is_some()
                || !sa.allow_commands.is_empty()
                || sa.preview
                || sa.propose
                || sa.max_ops.is_some()
                || sa.timeout_ms.is_some()
                || sa.max_commands.is_some()
            {
                return Err(AgentError::usage(
                    "with --agent the agent's own spec policy is authoritative; do not combine it with --permissions/--allow-command/--preview/--propose/--max-ops/--timeout-ms/--max-commands",
                ));
            }
        }
        if sa.permissions.is_some() && (sa.preview || sa.propose) {
            return Err(AgentError::usage(
                "--permissions cannot be combined with --preview/--propose",
            ));
        }
        Ok(())
    })();
    if let Err(e) = flag_check {
        return report_err(&plan_display, &e);
    }

    let prepared: AgentResult<(ToolContext, String, String)> = (|| {
        let plan = canonical_plan(&plan_arg)?;
        let workspace = canonical_workspace(sa.workspace.as_deref(), &plan)?;
        let (exe, catalog) = load_loop_and_catalog(sa.loop_exe.as_deref())?;
        let catalog = Arc::new(catalog);
        let source = std::fs::read_to_string(&file_arg).map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("cannot read script '{}': {e}", file_arg.display()),
            )
        })?;
        let name = match &sa.name {
            Some(n) => {
                if !is_token(n) {
                    return Err(AgentError::usage(format!("--name must be a token, got {n:?}")));
                }
                n.clone()
            }
            None => sanitize_token(
                file_arg
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
                    .as_str(),
                "script",
            ),
        };

        let (policy, session_default_agent) = match &sa.agent {
            Some(agent_id) => {
                let registry = load_registry(&workspace, &sa.agents_dirs, &catalog)?;
                let spec = registry.require(agent_id)?.clone();
                if !spec.tools.code_mode {
                    return Err(AgentError::new(
                        codes::PERMISSION_DENIED,
                        format!("agent '{agent_id}' does not enable tools.code_mode; its spec forbids run_script"),
                    ));
                }
                (AgentPolicy::from_spec(&spec), spec.id.clone())
            }
            None => {
                let mode = match (&sa.permissions, sa.preview, sa.propose) {
                    (Some(p), _, _) => match p.as_str() {
                        "never" | "preview" => CommitMode::Never,
                        "confirm" | "propose" => CommitMode::Confirm,
                        "auto" => CommitMode::Auto,
                        other => {
                            return Err(AgentError::usage(format!(
                                "--permissions must be never|confirm|auto, got {other:?}"
                            )))
                        }
                    },
                    (None, true, false) => CommitMode::Never,
                    (None, false, true) => CommitMode::Confirm,
                    (None, false, false) => CommitMode::Confirm,
                    (None, true, true) => unreachable!("checked above"),
                };
                if !sa.allow_commands.is_empty() && mode != CommitMode::Auto {
                    return Err(AgentError::usage(
                        "--allow-command is only valid with --permissions auto",
                    ));
                }
                if mode == CommitMode::Auto && sa.allow_commands.is_empty() {
                    return Err(AgentError::usage(
                        "--permissions auto requires at least one --allow-command NAME",
                    ));
                }
                let mut perms = Permissions::for_standalone_script(mode, sa.allow_commands.clone());
                if let Some(v) = sa.max_ops {
                    if !(1..=10_000_000).contains(&v) {
                        return Err(AgentError::usage("--max-ops must be between 1 and 10000000"));
                    }
                    perms.max_script_ops = v;
                }
                if let Some(v) = sa.timeout_ms {
                    if !(50..=3_600_000).contains(&v) {
                        return Err(AgentError::usage("--timeout-ms must be between 50 and 3600000"));
                    }
                    perms.timeout_ms = v;
                }
                if let Some(v) = sa.max_commands {
                    if !(1..=10_000).contains(&v) {
                        return Err(AgentError::usage("--max-commands must be between 1 and 10000"));
                    }
                    perms.max_commands_per_run = v as usize;
                }
                if mode == CommitMode::Auto {
                    for allowed in &perms.commit_command_allow {
                        let cmd = catalog.find(allowed).ok_or_else(|| {
                            AgentError::usage(format!("--allow-command names unknown command '{allowed}'"))
                        })?;
                        if !cmd.envelope_executable() {
                            return Err(AgentError::usage(format!(
                                "--allow-command names '{allowed}', which is not executable through the command envelope"
                            )));
                        }
                        if cmd.is_destructive() || scarpa_agent::spec::is_destructive_name(allowed) {
                            return Err(AgentError::usage(format!(
                                "--allow-command names destructive command '{allowed}', which can never be auto-committed"
                            )));
                        }
                    }
                }
                (AgentPolicy::standalone_script(&name, perms), name.clone())
            }
        };
        let session_id = parse_session_id(sa.session.clone(), &session_default_agent)?;
        let audit_path = sa
            .audit
            .clone()
            .unwrap_or_else(|| default_audit_path(&workspace));
        let proposals_path = sa
            .proposals
            .clone()
            .unwrap_or_else(|| default_proposals_path(&workspace));
        let audit = AuditLog::open(&audit_path)?;
        let proposals = ProposalStore::open(&proposals_path)?;
        let cancel = Arc::new(AtomicBool::new(false));
        let timeout = Duration::from_millis(policy.permissions.timeout_ms);
        let loop_cli = LoopCli::new(exe, timeout, Some(cancel.clone()));
        let ctx = ToolContext::new(
            policy,
            plan,
            workspace,
            loop_cli,
            catalog,
            audit,
            proposals,
            session_id,
            SessionContext::empty(),
            cancel,
        );
        Ok((ctx, source, name))
    })();
    let (ctx, source, name) = match prepared {
        Ok(v) => v,
        Err(e) => {
            let path = if e.code == codes::UNKNOWN_AGENT {
                sa.agent.clone().unwrap_or_else(|| file_display.clone())
            } else if e.message.contains("script '") {
                file_display.clone()
            } else {
                plan_display.clone()
            };
            return report_err(&path, &e);
        }
    };

    let outcome = run_script(&ctx, &source, &name);
    if sa.json {
        let mut content = outcome.to_tool_content();
        if let Some(obj) = content.as_object_mut() {
            obj.insert("script_id".into(), json!(outcome.script_id));
            obj.insert(
                "proposals_path".into(),
                json!(ctx.proposals.path().display().to_string()),
            );
            obj.insert("audit_path".into(), json!(ctx.audit.path().display().to_string()));
        }
        write_stdout_line(&serde_json::to_string(&content).unwrap_or_else(|_| "{}".into()));
    } else {
        if !outcome.output.is_empty() {
            print!("{}", outcome.output);
            if !outcome.output.ends_with('\n') {
                println!();
            }
        }
        if outcome.ok {
            if let Some(p) = &outcome.proposal {
                let names = grouped_command_summary(p.commands.iter().map(|c| c.name.as_str()));
                write_stdout_line(&format!(
                    "[proposal] {} pending — {} command(s): {} — base {}",
                    p.id,
                    p.commands.len(),
                    names,
                    short_sha(&p.base_sha256)
                ));
                write_stdout_line(&format!(
                    "[done] ok — plan file was NOT changed; accept with `scarpa-agent proposals accept {} --proposals {}`",
                    p.id,
                    ctx.proposals.path().display()
                ));
            } else if !outcome.committed.is_empty() {
                let total: usize = outcome
                    .committed
                    .iter()
                    .map(|c| {
                        c.get("affected_ids")
                            .and_then(Value::as_array)
                            .map(|a| a.len())
                            .unwrap_or(0)
                    })
                    .sum();
                let last = outcome
                    .committed
                    .last()
                    .and_then(|c| c.get("after_sha256"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                write_stdout_line(&format!(
                    "[commit] auto {} batch(es) committed — {total} affected id(s), plan after={}",
                    outcome.committed.len(),
                    short_sha(last)
                ));
                write_stdout_line(&format!(
                    "[done] ok — {} operation(s), {} batch(es) committed",
                    outcome.operations,
                    outcome.committed.len()
                ));
            } else {
                write_stdout_line(&format!(
                    "[done] ok — {} operation(s), no commits",
                    outcome.operations
                ));
            }
            if let Some(v) = &outcome.value {
                write_stdout_line(&format!(
                    "[value] {}",
                    truncate_text(&serde_json::to_string(v).unwrap_or_default(), 2000)
                ));
            }
        }
    }
    if !outcome.ok {
        let err = outcome
            .error
            .clone()
            .unwrap_or_else(|| AgentError::new(codes::SCRIPT_ERROR, "script failed"));
        let path = if err.message.contains("script error") || err.code == codes::SCRIPT_ERROR {
            file_display.clone()
        } else {
            plan_display.clone()
        };
        return report_err(&path, &err);
    }
    0
}

// ---------------------------------------------------------------------------------------------
// proposals
// ---------------------------------------------------------------------------------------------

fn cmd_proposals(args: &[String]) -> i32 {
    let Some(sub) = args.first().map(|s| s.as_str()) else {
        return report_err("proposals", &AgentError::usage("proposals needs a subcommand: list, accept ID or reject ID"));
    };
    let mut proposals_path: Option<PathBuf> = None;
    let mut plan_override: Option<PathBuf> = None;
    let mut audit_path: Option<PathBuf> = None;
    let mut approver = "human:cli".to_string();
    let mut reason: Option<String> = None;
    let mut workspace: Option<PathBuf> = None;
    let mut loop_exe: Option<PathBuf> = None;
    let mut json_out = false;
    let mut positionals: Vec<String> = Vec::new();
    let mut i = 0;
    let rest = &args[1..];
    while i < rest.len() {
        let (flag, inline) = split_flag(&rest[i]);
        let parsed: AgentResult<()> = (|| {
            match flag {
                "--proposals" => proposals_path = Some(PathBuf::from(flag_value(rest, &mut i, inline, flag)?)),
                "--plan" => plan_override = Some(PathBuf::from(flag_value(rest, &mut i, inline, flag)?)),
                "--audit" => audit_path = Some(PathBuf::from(flag_value(rest, &mut i, inline, flag)?)),
                "--approver" => approver = flag_value(rest, &mut i, inline, flag)?,
                "--reason" => reason = Some(flag_value(rest, &mut i, inline, flag)?),
                "--workspace" => workspace = Some(PathBuf::from(flag_value(rest, &mut i, inline, flag)?)),
                "--loop-exe" => loop_exe = Some(PathBuf::from(flag_value(rest, &mut i, inline, flag)?)),
                "--json" => {
                    reject_inline(inline, flag)?;
                    json_out = true;
                }
                other if !other.starts_with("--") => positionals.push(rest[i].clone()),
                other => return Err(AgentError::usage(format!("unknown option {other} for proposals"))),
            }
            Ok(())
        })();
        if let Err(e) = parsed {
            return report_err("proposals", &e);
        }
        i += 1;
    }
    let default_ws = || {
        workspace
            .clone()
            .or_else(|| {
                plan_override
                    .as_ref()
                    .and_then(|p| p.parent())
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(Path::to_path_buf)
            })
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."))
    };
    match sub {
        "list" => {
            if let Err(e) = no_positionals(&positionals, "proposals list") {
                return report_err("proposals", &e);
            }
            let path = proposals_path.unwrap_or_else(|| default_proposals_path(&default_ws()));
            match ProposalStore::open(&path).and_then(|s| s.list()) {
                Ok(list) => {
                    if json_out {
                        write_stdout_line(
                            &serde_json::to_string_pretty(&json!({
                                "schema": "scarpa.agent.proposals.list/1",
                                "proposals": list,
                            }))
                            .unwrap_or_else(|_| "{}".into()),
                        );
                    } else {
                        print!("{}", scarpa_agent::proposals::format_proposals_list(&list));
                    }
                    0
                }
                Err(e) => report_err(&path.display().to_string(), &e),
            }
        }
        "accept" | "reject" => {
            if positionals.len() != 1 {
                return report_err(
                    "proposals",
                    &AgentError::usage(format!("proposals {sub} needs exactly one proposal ID")),
                );
            }
            let id = positionals[0].clone();
            let path = proposals_path.unwrap_or_else(|| default_proposals_path(&default_ws()));
            let store = match ProposalStore::open(&path) {
                Ok(s) => s,
                Err(e) => return report_err(&path.display().to_string(), &e),
            };
            let proposal = match store.get(&id) {
                Ok(Some(p)) => p,
                Ok(None) => {
                    return report_err(
                        &path.display().to_string(),
                        &AgentError::new(codes::PROPOSAL_NOT_FOUND, format!("unknown proposal '{id}'")),
                    )
                }
                Err(e) => return report_err(&path.display().to_string(), &e),
            };
            if sub == "reject" {
                let ws = workspace.clone().unwrap_or_else(|| {
                    Path::new(&proposal.plan)
                        .parent()
                        .map(Path::to_path_buf)
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or_else(|| PathBuf::from("."))
                });
                let audit_p = audit_path.unwrap_or_else(|| default_audit_path(&ws));
                let audit = match AuditLog::open(&audit_p) {
                    Ok(a) => a,
                    Err(e) => return report_err(&audit_p.display().to_string(), &e),
                };
                match store.reject(&id, &approver, reason.as_deref(), &audit) {
                    Ok(updated) => {
                        if json_out {
                            write_stdout_line(&serde_json::to_string_pretty(&updated).unwrap_or_else(|_| "{}".into()));
                        } else {
                            write_stdout_line(&format!("rejected {id} by {approver} — the plan file was not changed"));
                        }
                        0
                    }
                    Err(e) => report_err(&path.display().to_string(), &e),
                }
            } else {
                // An explicit --plan is a human override; without it, accept validates the
                // stored proposal.plan against the proposal store's workspace itself (so the
                // CLI must not canonicalize and pass the untrusted stored path as an override).
                let err_path = plan_override
                    .clone()
                    .unwrap_or_else(|| PathBuf::from(&proposal.plan))
                    .display()
                    .to_string();
                let ws = match &workspace {
                    Some(w) => w.clone(),
                    None => match &plan_override {
                        Some(p) => p
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty())
                            .map(Path::to_path_buf)
                            .unwrap_or_else(|| PathBuf::from(".")),
                        None => match scarpa_agent::proposals::store_workspace(&path) {
                            Ok(w) => w,
                            Err(e) => return report_err(&err_path, &e),
                        },
                    },
                };
                let audit_p = audit_path.unwrap_or_else(|| default_audit_path(&ws));
                let audit = match AuditLog::open(&audit_p) {
                    Ok(a) => a,
                    Err(e) => return report_err(&audit_p.display().to_string(), &e),
                };
                let exe = match resolve_loop_exe(loop_exe.as_deref()) {
                    Ok(e) => e,
                    Err(e) => return report_err(&err_path, &e),
                };
                let loop_cli = LoopCli::new(exe, Duration::from_secs(60), None);
                match store.accept(&id, plan_override.as_deref(), &approver, &loop_cli, &audit) {
                    Ok(out) => {
                        if json_out {
                            write_stdout_line(
                                &serde_json::to_string_pretty(&json!({
                                    "ok": true,
                                    "proposal": out.proposal,
                                    "plan": out.plan_path.display().to_string(),
                                    "before_sha256": out.before_sha256,
                                    "after_sha256": out.after_sha256,
                                    "batch_result": out.batch_result,
                                }))
                                .unwrap_or_else(|_| "{}".into()),
                            );
                        } else {
                            let acc = out.proposal.accepted.as_ref();
                            write_stdout_line(&format!(
                                "accepted {id} by {approver} — actor {}, {} command(s), affected=[{}], before={} after={}",
                                out.proposal.actor,
                                out.proposal.commands.len(),
                                acc.map(|a| a.affected_ids.join(", ")).unwrap_or_default(),
                                short_sha(&out.before_sha256),
                                short_sha(&out.after_sha256)
                            ));
                            if let Some(a) = acc {
                                write_stdout_line(&format!("plan {} — {}", out.plan_path.display(), a.register));
                            }
                        }
                        0
                    }
                    Err(e) => report_err(&err_path, &e),
                }
            }
        }
        other => report_err(
            "proposals",
            &AgentError::usage(format!("unknown proposals subcommand '{other}' (expected list, accept or reject)")),
        ),
    }
}
