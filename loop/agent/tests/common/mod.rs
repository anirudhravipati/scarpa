//! Shared helpers for `scarpa-agent` integration tests.
//!
//! Tests use the real Blood authority (`build/scarpa-loop`, `.exe` on Windows), real plan
//! fixtures copied into temporary workspaces, and the real compiled `scarpa-agent` binary for
//! CLI tests. Nothing is mocked except the model provider. Binary names are platform-aware via
//! `std::env::consts::EXE_SUFFIX`; Windows `.cmd` helpers are `cfg(windows)`-only with Unix
//! equivalents or cfg-gated skips.

#![allow(dead_code)]

use scarpa_agent::audit::AuditLog;
use scarpa_agent::catalog::{resolve_loop_exe, CommandCatalog};
use scarpa_agent::context::SessionContext;
use scarpa_agent::loop_cli::LoopCli;
use scarpa_agent::proposals::{ProposalStore, ProposedCommand};
use scarpa_agent::provider::MockProvider;
use scarpa_agent::session::{AgentSession, SessionConfig};
use scarpa_agent::spec::{AgentSpec, CommitMode, Permissions};
use scarpa_agent::tools::{AgentPolicy, ToolContext};
use scarpa_agent::util::{normalize_path, sha256_file};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("loop")
        .parent()
        .expect("repo")
        .to_path_buf()
}

/// Platform-aware executable name (`<base>.exe` on Windows, bare `<base>` elsewhere).
pub fn exe_name(base: &str) -> String {
    format!("{base}{}", std::env::consts::EXE_SUFFIX)
}

pub fn loop_exe() -> PathBuf {
    let exe = resolve_loop_exe(None).unwrap_or_else(|e| {
        panic!(
            "{} is required for integration tests ({e}); build the Blood scarpa-loop authority first",
            exe_name("scarpa-loop")
        )
    });
    exe
}

pub fn sense_exe() -> Option<PathBuf> {
    let p = repo_root().join("build").join(exe_name("scarpa-sense"));
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

pub fn builtin_agents_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("agents")
}

pub fn catalog() -> Arc<CommandCatalog> {
    Arc::new(CommandCatalog::load_from_exe(&loop_exe()).expect("catalog"))
}

/// A temporary workspace with a copy of the committed schema-9 (migrates to 10) plan fixture.
pub struct TestWs {
    pub dir: TempDir,
    pub ws: PathBuf,
    pub plan: PathBuf,
}

pub fn temp_ws() -> TestWs {
    let dir = tempfile::tempdir().expect("tempdir");
    let ws = normalize_path(&fs::canonicalize(dir.path()).expect("canonical ws"));
    let plan = ws.join("plan.scarpa");
    fs::copy(
        repo_root().join("loop").join("tests").join("fixtures").join("plan-schema9.scarpa"),
        &plan,
    )
    .expect("copy plan fixture");
    TestWs { dir, ws, plan }
}

pub fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("mkdir");
    }
    fs::write(path, content).expect("write");
}

pub fn write_json(path: &Path, value: &Value) {
    write_file(path, &serde_json::to_string_pretty(value).expect("json"));
}

pub fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("read json")).expect("parse json")
}

pub fn plan_sha(plan: &Path) -> String {
    sha256_file(plan).expect("sha")
}

pub fn proposals_path(ws: &Path) -> PathBuf {
    ws.join(".scarpa-agent").join("proposals.json")
}

pub fn audit_path(ws: &Path) -> PathBuf {
    ws.join(".scarpa-agent").join("audit.jsonl")
}

pub fn audit_records(path: &Path) -> Vec<Value> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).expect("audit line json"))
        .collect()
}

/// A minimal strict spec value; tests override tools/permissions/context.
pub fn base_spec(id: &str) -> Value {
    json!({
        "schema": "scarpa.agent/1",
        "id": id,
        "name": "Test Agent",
        "version": 1,
        "description": "Integration test agent.",
        "model": { "provider": "mock", "model": "scripted" },
        "instructions": "You are a test agent. Act only through tools.",
        "tools": { "commands": ["drawing.*", "layer.create", "layer.set"], "queries": ["report", "commands"], "sensors": [], "code_mode": false },
        "permissions": { "read": true, "preview": true, "commit": "confirm", "max_commands_per_run": 100, "max_script_ops": 100000, "timeout_ms": 10000, "max_tool_calls": 32 },
        "context": { "selection": true, "active_space": true, "report": true, "nearby": true, "conventions": true }
    })
}

pub fn spec_from_value(value: &Value) -> AgentSpec {
    let cat = catalog();
    let spec = AgentSpec::from_value(value).expect("spec syntax");
    spec.validate_against(&cat).expect("spec against catalog");
    spec
}

pub fn scenario(turns: Value, final_text: &str) -> Value {
    json!({ "schema": "scarpa.agent.mock/1", "turns": turns, "final_text": final_text })
}

pub fn mock(scenario_value: &Value) -> Box<dyn scarpa_agent::provider::ModelProvider> {
    Box::new(MockProvider::from_scenario_json(&scenario_value.to_string()).expect("scenario"))
}

pub fn spawn_session(
    spec: AgentSpec,
    ws: &Path,
    plan: &Path,
    session_id: &str,
    provider: Box<dyn scarpa_agent::provider::ModelProvider>,
) -> AgentSession {
    let mut config = SessionConfig::new(ws, plan, session_id);
    config.loop_exe = Some(loop_exe());
    AgentSession::spawn_with(spec, config, provider, catalog()).expect("spawn session")
}

/// CLI invocation result.
pub struct CliOut {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

pub fn run_cli(ws: &Path, args: &[&str]) -> CliOut {
    let exe = env!("CARGO_BIN_EXE_scarpa-agent");
    let out = Command::new(exe)
        .args(args)
        .current_dir(ws)
        .env_remove("SCARPA_AGENTS_DIR")
        .env_remove("SCARPA_MOCK_SCENARIO")
        .env_remove("SCARPA_BUILTIN_AGENTS_DIR")
        .env_remove("SCARPA_SESSION")
        .output()
        .expect("run scarpa-agent");
    CliOut {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// Standalone script permissions for tests (all command names allowed by the standalone actor).
pub fn standalone_permissions(mode: CommitMode, allow: &[&str]) -> Permissions {
    Permissions::for_standalone_script(mode, allow.iter().map(|s| s.to_string()).collect())
}

/// A `ToolContext` equivalent to `scarpa-agent script` (standalone human-run script).
pub fn standalone_ctx(ws: &Path, plan: &Path, name: &str, perms: Permissions, session: &str) -> ToolContext {
    let cat = catalog();
    let audit = AuditLog::open(&audit_path(ws)).expect("audit");
    let proposals = ProposalStore::open(&proposals_path(ws)).expect("proposals");
    let cancel = Arc::new(AtomicBool::new(false));
    let loop_cli = LoopCli::new(loop_exe(), Duration::from_millis(perms.timeout_ms), Some(cancel.clone()));
    let policy = AgentPolicy::standalone_script(name, perms);
    ToolContext::new(
        policy,
        plan.to_path_buf(),
        ws.to_path_buf(),
        loop_cli,
        cat,
        audit,
        proposals,
        session.to_string(),
        SessionContext::empty(),
        cancel,
    )
}

/// An agent ToolContext built from a spec (for code-mode tests under an agent policy).
pub fn agent_ctx(spec: &AgentSpec, ws: &Path, plan: &Path, session: &str) -> ToolContext {
    let cat = catalog();
    let audit = AuditLog::open(&audit_path(ws)).expect("audit");
    let proposals = ProposalStore::open(&proposals_path(ws)).expect("proposals");
    let cancel = Arc::new(AtomicBool::new(false));
    let loop_cli = LoopCli::new(
        loop_exe(),
        Duration::from_millis(spec.permissions.timeout_ms),
        Some(cancel.clone()),
    );
    let policy = AgentPolicy::from_spec(spec);
    ToolContext::new(
        policy,
        plan.to_path_buf(),
        ws.to_path_buf(),
        loop_cli,
        cat,
        audit,
        proposals,
        session.to_string(),
        SessionContext::empty(),
        cancel,
    )
}

pub fn line_cmd(layer: &str, y: i64) -> Value {
    json!({ "name": "drawing.line.create", "args": { "layer": layer, "a_um": [0, y], "b_um": [50000, y] } })
}

pub fn proposed_line(layer: &str, y: i64) -> ProposedCommand {
    ProposedCommand {
        name: "drawing.line.create".into(),
        version: 1,
        args: json!({ "layer": layer, "a_um": [0, y], "b_um": [50000, y] }),
    }
}
