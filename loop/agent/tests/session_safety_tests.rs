//! Review 008a safety regressions (library level):
//! - `--allow-commit` eligibility: failed / budget-exceeded / timed-out / cancelled runs never
//!   auto-accept (proposals stay pending, plan untouched); completed runs do.
//! - `read: false`: no plan-derived context and no plan reads at all.

mod common;

use common::*;
use scarpa_agent::codemode::run_script;
use scarpa_agent::context::{build_context, SessionContext};
use scarpa_agent::error::codes;
use scarpa_agent::provider::{
    CompletionRequest, CompletionResponse, ModelProvider, ToolCall,
};
use scarpa_agent::sensor::execute_sensor;
use scarpa_agent::session::{AgentEvent, AgentSession};
use scarpa_agent::spec::{AgentSpec, CommitMode, Permissions};
use scarpa_agent::tools::{build_tool_surface, ToolKind};
use serde_json::{json, Value};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn commit_line_call() -> ToolCall {
    ToolCall::new(
        "call-1",
        "drawing_line_create",
        json!({ "layer": "curves", "a_um": [0, 0], "b_um": [50000, 0], "mode": "commit" }),
    )
}

/// First turn: immediate commit tool call. Later turns: sleep `delay` ms, then return a tool
/// call (so the run deadline / cancel flag is observed before that tool executes).
struct SlowSecondTurnProvider {
    calls: usize,
    delay: Duration,
    cancel_slot: Option<Arc<Mutex<Option<Arc<AtomicBool>>>>>,
}

impl ModelProvider for SlowSecondTurnProvider {
    fn name(&self) -> &str {
        "slow-second-turn"
    }
    fn complete(&mut self, _request: &CompletionRequest) -> scarpa_agent::AgentResult<CompletionResponse> {
        self.calls += 1;
        if self.calls == 1 {
            return Ok(CompletionResponse {
                text: String::new(),
                tool_calls: vec![commit_line_call()],
                usage: None,
                finish_reason: Some("tool_calls".into()),
            });
        }
        if let Some(slot) = &self.cancel_slot {
            if let Some(flag) = slot.lock().unwrap().clone() {
                flag.store(true, Ordering::SeqCst);
            }
        } else {
            std::thread::sleep(self.delay);
        }
        Ok(CompletionResponse {
            text: "late reply".into(),
            tool_calls: vec![ToolCall::new("call-2", "report", json!({}))],
            usage: None,
            finish_reason: Some("tool_calls".into()),
        })
    }
}

fn assert_failed_run_not_accepted(
    session: &AgentSession,
    report: &scarpa_agent::session::RunReport,
    plan: &std::path::Path,
    ws: &std::path::Path,
    expected_stop: &str,
) {
    assert!(!report.ok, "run must have failed");
    assert!(!report.accept_eligible());
    assert_eq!(report.summary.stop_reason, expected_stop);
    assert_eq!(report.summary.proposal_ids.len(), 1, "the earlier commit created a proposal");
    let before = plan_sha(plan);
    let err = session
        .accept_run_proposals(report, Some(plan), "human:cli")
        .unwrap_err();
    assert_eq!(err.code, codes::RUN_FAILED, "{err}");
    assert!(err.message.contains("did not complete successfully"), "{}", err.message);
    assert_eq!(before, plan_sha(plan), "a failed run must never change the plan via --allow-commit");
    // The proposal still exists, pending, and can be accepted explicitly by a human decision.
    let store = scarpa_agent::proposals::ProposalStore::open(&proposals_path(ws)).unwrap();
    let id = &report.summary.proposal_ids[0];
    let p = store.get(id).unwrap().unwrap();
    assert_eq!(p.state, scarpa_agent::ProposalState::Pending);
    let audit = scarpa_agent::audit::AuditLog::open(&audit_path(ws)).unwrap();
    let cli = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), Duration::from_secs(30), None);
    let out = store.accept(id, Some(plan), "human:explicit", &cli, &audit).unwrap();
    assert_eq!(out.proposal.state, scarpa_agent::ProposalState::Accepted);
    assert_ne!(before, plan_sha(plan), "explicit accept still works");
}

#[test]
fn budget_exceeded_run_is_not_eligible_for_allow_commit() {
    let ws = temp_ws();
    let mut specv = base_spec("allow-budget");
    specv["permissions"]["max_tokens_per_run"] = json!(500);
    let spec = spec_from_value(&specv);
    // Token budget: turn 1 commits a line and reports 1000 tokens; the budget check fires at the
    // top of the next iteration, before turn 2 -> failed run with a pending proposal.
    let scen = json!({
        "schema": "scarpa.agent.mock/1",
        "usage": { "prompt_tokens": 600, "completion_tokens": 400, "total_tokens": 1000 },
        "turns": [
            { "text": "Proposing one line.", "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [50000, 0], "mode": "commit" } }
            ] },
            { "text": "never reached", "tool_calls": [] }
        ]
    });
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-allow-budget", mock(&scen));
    let report = session.run("Draw a line", &Default::default());
    assert_failed_run_not_accepted(&session, &report, &ws.plan, &ws.ws, codes::BUDGET_EXCEEDED);
    assert!(report.events.iter().any(|e| matches!(e, AgentEvent::Error { error, fatal: true } if error.code == codes::BUDGET_EXCEEDED)));
}

#[test]
fn timed_out_run_is_not_eligible_for_allow_commit() {
    let ws = temp_ws();
    let mut specv = base_spec("allow-timeout");
    // Generous enough for the first committing turn even under parallel test load, while the
    // slow second provider call still crosses the deadline before its tool can run.
    specv["permissions"]["timeout_ms"] = json!(1000);
    let spec = spec_from_value(&specv);
    let provider = Box::new(SlowSecondTurnProvider {
        calls: 0,
        delay: Duration::from_millis(1500),
        cancel_slot: None,
    });
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-allow-timeout", provider);
    let report = session.run("Draw a line", &Default::default());
    assert_failed_run_not_accepted(&session, &report, &ws.plan, &ws.ws, codes::TIMEOUT);
}

#[test]
fn cancelled_run_is_not_eligible_for_allow_commit() {
    let ws = temp_ws();
    let spec = spec_from_value(&base_spec("allow-cancel"));
    let slot: Arc<Mutex<Option<Arc<AtomicBool>>>> = Arc::new(Mutex::new(None));
    let provider = Box::new(SlowSecondTurnProvider {
        calls: 0,
        delay: Duration::ZERO,
        cancel_slot: Some(slot.clone()),
    });
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-allow-cancel", provider);
    *slot.lock().unwrap() = Some(session.cancel_handle());
    let report = session.run("Draw a line", &Default::default());
    assert_failed_run_not_accepted(&session, &report, &ws.plan, &ws.ws, codes::CANCELLED);
}

#[test]
fn completed_run_is_eligible_and_accepts_through_the_normal_path() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let spec = spec_from_value(&base_spec("allow-ok"));
    let scen = scenario(
        json!([
            { "text": "Proposing.", "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [50000, 0], "mode": "commit" } }
            ] },
            { "text": "Done.", "tool_calls": [] }
        ]),
        "",
    );
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-allow-ok", mock(&scen));
    let report = session.run("Draw a line", &Default::default());
    assert!(report.ok);
    assert!(report.accept_eligible());
    assert_eq!(before, plan_sha(&ws.plan));
    let acceptance = session
        .accept_run_proposals(&report, Some(&ws.plan), "human:approver")
        .expect("completed run is eligible");
    assert!(acceptance.failures.is_empty(), "{:?}", acceptance.failures);
    assert_eq!(acceptance.accepted.len(), 1);
    let out = &acceptance.accepted[0];
    assert_eq!(out.proposal.state, scarpa_agent::ProposalState::Accepted);
    assert_eq!(out.proposal.accepted.as_ref().unwrap().approver, "human:approver");
    assert_ne!(before, plan_sha(&ws.plan));
    let report_text = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), Duration::from_secs(10), None)
        .report(&ws.plan)
        .unwrap();
    assert!(report_text.contains("entities total=13 confirmed=13 proposed=0"), "{report_text}");
}

// ---------------------------------------------------------------------------------------------
// read: false
// ---------------------------------------------------------------------------------------------

struct CapturingProvider {
    requests: Arc<Mutex<Vec<CompletionRequest>>>,
}

impl ModelProvider for CapturingProvider {
    fn name(&self) -> &str {
        "capturing"
    }
    fn complete(&mut self, request: &CompletionRequest) -> scarpa_agent::AgentResult<CompletionResponse> {
        self.requests.lock().unwrap().push(request.clone());
        Ok(CompletionResponse {
            text: "Acknowledged.".into(),
            tool_calls: vec![],
            usage: None,
            finish_reason: Some("stop".into()),
        })
    }
}

fn user_message(request: &CompletionRequest) -> String {
    match request.messages.iter().find(|m| matches!(m, scarpa_agent::provider::ChatMessage::User { .. })) {
        Some(scarpa_agent::provider::ChatMessage::User { content }) => content.clone(),
        _ => panic!("no user message"),
    }
}

fn extract_context(user: &str) -> Value {
    let marker = "never from pixels):\n";
    let start = user.find(marker).expect("context marker") + marker.len();
    let end = user.find("\n\nArchitect request:\n").expect("request marker");
    serde_json::from_str(&user[start..end]).expect("context JSON")
}

fn blind_spec() -> AgentSpec {
    let v = json!({
        "schema": "scarpa.agent/1",
        "id": "blind",
        "name": "Blind",
        "version": 1,
        "model": { "provider": "mock", "model": "scripted" },
        "instructions": "You cannot read the plan.",
        "tools": { "commands": [], "queries": ["commands"], "sensors": [], "code_mode": false },
        "permissions": { "read": false, "preview": false, "commit": "never", "max_commands_per_run": 1, "max_script_ops": 1, "timeout_ms": 10000 },
        "context": { "selection": true, "active_space": true, "report": true, "nearby": true, "conventions": true },
        "memory": { "project_notes": "secret-notes.md" }
    });
    spec_from_value(&v)
}

#[test]
fn read_false_sends_no_plan_derived_context_and_never_reads_the_plan() {
    let ws = temp_ws();
    // Garbage plan bytes: any export-json/report call would fail, proving none is made.
    write_file(&ws.plan, "this is not a plan file at all");
    write_file(&ws.ws.join("secret-notes.md"), "TOP SECRET WORKSPACE NOTES");
    write_file(&ws.ws.join("plan.conventions.md"), "AUTOMATIC ADJACENT CONVENTION");
    write_file(&ws.ws.join("human-conventions.md"), "Caller supplied convention: label sheets.");

    let spec = blind_spec();
    // Host-side context loading respects read=false for workspace reads (adjacent conventions
    // and project notes are not read); an explicit human file is still allowed.
    let mut ctx = SessionContext {
        selection: vec!["e1".into(), "e2".into()],
        active_space: Some("layout1".into()),
        conventions: None,
        notes: None,
    };
    session_load_texts(&ws, &spec, &mut ctx, None);
    assert!(ctx.conventions.is_none(), "adjacent conventions must not be read with read=false");
    assert!(ctx.notes.is_none(), "project notes must not be read with read=false");
    let mut explicit = SessionContext::default();
    session_load_texts(&ws, &spec, &mut explicit, Some(&ws.ws.join("human-conventions.md")));
    assert!(explicit.conventions.as_deref().unwrap().contains("label sheets"));
    assert!(explicit.notes.is_none());

    let requests: Arc<Mutex<Vec<CompletionRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let provider = Box::new(CapturingProvider { requests: requests.clone() });
    let mut config = scarpa_agent::session::SessionConfig::new(&ws.ws, &ws.plan, "s-blind");
    config.loop_exe = Some(loop_exe());
    let mut session = AgentSession::spawn_with(spec, config, provider, catalog()).unwrap();
    let context = SessionContext {
        selection: vec!["e1".into(), "e2".into()],
        active_space: Some("layout1".into()),
        conventions: Some("Caller supplied convention: label sheets.".into()),
        notes: Some("these notes must not appear".into()),
    };
    let report = session.run("Summarise the plan", &context);
    assert!(report.ok, "read=false run must succeed without touching the (invalid) plan: {:?}", report.errors());
    assert!(report.summary.tool_calls == 0);

    let captured = requests.lock().unwrap();
    assert_eq!(captured.len(), 1);
    let user = user_message(&captured[0]);
    let ctx_json = extract_context(&user);
    // Nothing plan-derived is present.
    for forbidden in ["plan", "report", "selection", "active_space", "nearby", "recent_proposals"] {
        assert!(ctx_json.get(forbidden).is_none(), "read=false leaked `{forbidden}`: {ctx_json}");
    }
    assert_eq!(ctx_json["read_permission"], false);
    assert!(ctx_json["note"].as_str().unwrap().contains("permissions.read is false"));
    // Caller conventions may still be included as instructions; project notes are not read.
    assert!(ctx_json["conventions"]["text"].as_str().unwrap().contains("label sheets"));
    assert!(ctx_json["project_notes"]["text"].is_null());
    assert!(ctx_json["project_notes"]["provided"] == false);
    // No plan bytes, plan name, secret notes or automatic conventions leak into the request.
    let whole = format!("{:?}", captured[0].messages);
    for secret in ["TOP SECRET", "AUTOMATIC ADJACENT", "this is not a plan", "ui0-curves-demo", "e1"] {
        assert!(!whole.contains(secret), "read=false request leaked `{secret}`: {whole}");
    }
    // The tool list contains only the catalog query, not plan queries/sensors.
    let names: Vec<&str> = captured[0].tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, vec!["commands"]);
    let ctx_event = report
        .events
        .iter()
        .find_map(|e| match e {
            AgentEvent::Context { bytes, .. } => Some(*bytes),
            _ => None,
        })
        .unwrap();
    assert!(ctx_event < 2048, "blind context should be tiny, got {ctx_event} bytes");

    // read=false: the plan is never hashed or read, so the RunReport, Done event and its summary
    // carry no plan hashes at all (not even null fields), plan_changed stays false.
    let garbage_hash = scarpa_agent::util::sha256_hex(&fs::read(&ws.plan).unwrap());
    assert_eq!(garbage_hash.len(), 64);
    assert!(report.summary.plan_before_sha256.is_none());
    assert!(report.summary.plan_after_sha256.is_none());
    assert!(!report.summary.plan_changed);
    let summary_value = serde_json::to_value(&report.summary).unwrap();
    assert!(summary_value.get("plan_before_sha256").is_none(), "{summary_value}");
    assert!(summary_value.get("plan_after_sha256").is_none(), "{summary_value}");
    assert_eq!(summary_value["plan_changed"], false);
    let done_summary = report
        .events
        .iter()
        .find_map(|e| match e {
            AgentEvent::Done { ok, summary } => Some((*ok, summary.clone())),
            _ => None,
        })
        .expect("Done event");
    assert!(done_summary.0);
    let done_value = serde_json::to_value(&done_summary.1).unwrap();
    assert!(done_value.get("plan_before_sha256").is_none(), "Done summary carries plan hash field: {done_value}");
    assert!(done_value.get("plan_after_sha256").is_none(), "Done summary carries plan hash field: {done_value}");
    assert_eq!(done_value["plan_changed"], false);
    // The full event stream (Done included) carries no plan hash, plan name, report text or
    // any hash-named field.
    let events_text = serde_json::to_string(&report.events).unwrap();
    let short_hash = &garbage_hash[..12];
    for forbidden in [
        garbage_hash.as_str(),
        short_hash,
        "plan_before_sha256",
        "plan_after_sha256",
        "ui0-curves-demo",
        "DERIVED",
        "this is not a plan",
    ] {
        assert!(!events_text.contains(forbidden), "events leaked `{forbidden}`: {events_text}");
    }
}

#[test]
fn read_false_run_never_opens_plan_bytes_and_done_has_no_hashes() {
    let ws = temp_ws();
    let plan_hash = plan_sha(&ws.plan);
    let spec = blind_spec();
    let scen = scenario(
        json!([
            { "tool_calls": [ { "name": "commands", "args": {} } ] },
            { "text": "Blind run done.", "tool_calls": [] }
        ]),
        "",
    );
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-blind-noread", mock(&scen));

    // On Windows hold the plan open with no sharing at all (share_mode(0)): any attempt to open
    // and read/hash the plan bytes during the run would fail. The run must still succeed.
    #[cfg(windows)]
    let exclusive = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&ws.plan)
            .expect("hold plan exclusively")
    };
    let report = session.run("Summarize", &Default::default());
    #[cfg(windows)]
    drop(exclusive);

    assert!(report.ok, "read=false run must not open plan bytes: {:?}", report.errors());
    assert_eq!(report.summary.stop_reason, "completed");
    assert_eq!(report.summary.tool_calls, 1);
    assert!(report.summary.plan_before_sha256.is_none());
    assert!(report.summary.plan_after_sha256.is_none());
    assert!(!report.summary.plan_changed);
    let summary_text = serde_json::to_string(&report.summary).unwrap();
    let events_text = serde_json::to_string(&report.events).unwrap();
    let short = &plan_hash[..12];
    for hay in [&summary_text, &events_text] {
        for forbidden in [plan_hash.as_str(), short, "plan_before_sha256", "plan_after_sha256"] {
            assert!(!hay.contains(forbidden), "leaked `{forbidden}`: {hay}");
        }
    }
    // The audit log for the run carries no plan hash either (no plan read happened).
    let records = audit_records(&audit_path(&ws.ws));
    for r in &records {
        let text = serde_json::to_string(r).unwrap();
        assert!(!text.contains(&plan_hash) && !text.contains(short), "audit leaked plan hash: {text}");
    }
    // The plan itself was untouched (we held it exclusively the whole run).
    assert_eq!(plan_hash, plan_sha(&ws.plan));
}

fn session_load_texts(ws: &TestWs, spec: &AgentSpec, ctx: &mut SessionContext, explicit: Option<&std::path::Path>) {
    let (conv, notes) =
        scarpa_agent::context::load_context_texts(&ws.ws, &ws.plan, spec, explicit).unwrap();
    if ctx.conventions.is_none() {
        ctx.conventions = conv;
    }
    if ctx.notes.is_none() {
        ctx.notes = notes;
    }
}

#[test]
fn read_false_plan_query_tool_is_unavailable_in_the_loop() {
    let ws = temp_ws();
    let spec = blind_spec();
    let scen = scenario(
        json!([
            { "tool_calls": [ { "name": "report", "args": {} }, { "name": "commands", "args": {} } ] },
            { "text": "Only the catalog was readable.", "tool_calls": [] }
        ]),
        "",
    );
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-blind-loop", mock(&scen));
    let report = session.run("Try to read the plan", &Default::default());
    assert!(report.ok);
    let errs = report.errors();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert_eq!(errs[0].0.code, codes::COMMAND_NOT_ALLOWED);
    assert!(errs[0].0.message.contains("report"));
    // `commands` worked (catalog only, no plan data). Its full catalog content exceeds the 8 KiB
    // event bound, so the streamed tool_result is the bounded marker, not the catalog itself.
    let mut oks = Vec::new();
    let mut results: Vec<Value> = Vec::new();
    for e in &report.events {
        if let AgentEvent::ToolResult { ok, result, .. } = e {
            oks.push(*ok);
            results.push(result.clone());
        }
    }
    assert_eq!(oks, vec![false, true]);
    assert_eq!(results[0]["ok"], false);
    assert_eq!(results[0]["error"]["code"], "CommandNotAllowed");
    assert_eq!(results[1]["truncated"], true);
    assert!(results[1].get("plan").is_none());
    assert!(!results[1].to_string().contains("drawing.line.create\"") || results[1]["original_bytes"].as_u64().unwrap() > 8000);
}

#[test]
fn read_false_build_context_unit_is_plan_free() {
    let spec = blind_spec();
    let plan = json!({"schema": "scarpa.plan/1", "name": "SECRET-PLAN", "layers": [], "entities": [{"id": "e1"}], "sheets": []});
    let report = "plan SECRET-PLAN\nregister FACTS 0 / DERIVED 99\n";
    let ctx = SessionContext {
        selection: vec!["e1".into()],
        active_space: Some("layout1".into()),
        conventions: Some("conv".into()),
        notes: Some("note".into()),
    };
    let recent = vec![scarpa_agent::proposals::ProposalSummary {
        id: "p-s-1".into(),
        agent_id: "a".into(),
        session: "s".into(),
        seq: 1,
        state: scarpa_agent::ProposalState::Pending,
        actor: "agent:a".into(),
        created_at: "t".into(),
        command_count: 1,
        commands: vec!["drawing.line.create".into()],
        affected_ids: vec!["e1".into()],
        register: "r".into(),
        base_sha256: "x".into(),
        source: "tool".into(),
    }];
    let value = build_context(&spec, &plan, Some(report), &ctx, &recent);
    let text = value.to_string();
    assert!(text.len() < 1024, "{text}");
    for forbidden in ["SECRET-PLAN", "DERIVED 99", "drawing.line.create", "affected_ids"] {
        assert!(!text.contains(forbidden), "leaked `{forbidden}`: {text}");
    }
    let obj = value.as_object().unwrap();
    for key in ["plan", "report", "selection", "active_space", "nearby", "recent_proposals"] {
        assert!(!obj.contains_key(key), "read=false context has key `{key}`");
    }
    assert_eq!(value["read_permission"], false);
    assert_eq!(value["project_notes"]["text"], Value::Null);
    assert_eq!(value["conventions"]["text"], "conv");
}

#[test]
fn load_context_texts_refuses_workspace_links_for_notes_and_adjacent_conventions() {
    // Covered with real junctions/symlinks where the OS permits; otherwise the plain-file
    // behaviour is asserted and the link case is documented as skipped.
    let ws = temp_ws();
    let outside = tempfile::tempdir().unwrap();
    write_file(&outside.path().join("notes.md"), "OUTSIDE NOTES");
    let mut specv = base_spec("notes-reader");
    specv["memory"] = json!({ "project_notes": "notesdir/notes.md" });
    let spec = spec_from_value(&specv);
    // Give the workspace real notes in a plain directory first: allowed.
    write_file(&ws.ws.join("notesdir").join("notes.md"), "INSIDE NOTES");
    let (_, notes) = scarpa_agent::context::load_context_texts(&ws.ws, &ws.plan, &spec, None).unwrap();
    assert!(notes.unwrap().contains("INSIDE NOTES"));

    // Replace notesdir with a junction to an outside directory when junctions are available.
    let notes_dir = ws.ws.join("notesdir");
    fs::remove_dir_all(&notes_dir).unwrap();
    let made = try_make_junction(&notes_dir, outside.path());
    if made {
        let err = scarpa_agent::context::load_context_texts(&ws.ws, &ws.plan, &spec, None).unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        assert!(err.message.contains("project notes"), "{}", err.message);
        assert!(err.message.contains("symbolic link") || err.message.contains("junction"), "{}", err.message);
    } else {
        eprintln!("junctions unavailable on this host; notes-junction check skipped");
    }

    // A plan-adjacent conventions file that is a file symlink is refused when supported.
    let outside_conv = outside.path().join("outside-conventions.md");
    write_file(&outside_conv, "OUTSIDE CONVENTIONS");
    let adjacent = ws.ws.join("plan.conventions.md");
    if try_make_file_symlink(&adjacent, &outside_conv) {
        let err = scarpa_agent::context::load_context_texts(&ws.ws, &ws.plan, &spec, None).unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        assert!(err.message.contains("plan-adjacent conventions"), "{}", err.message);
    } else {
        eprintln!("file symlinks unavailable on this host; adjacent-conventions symlink check skipped");
    }
}

#[test]
fn read_false_or_preview_false_actors_cannot_preview_commands_or_leak_plan_data() {
    // ---- 1. read:false, preview:false, commit:never, commands listed on the spec ------------
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let blind = spec_from_value(&{
        let mut v = base_spec("blind-commands");
        v["permissions"] = json!({"read": false, "preview": false, "commit": "never", "max_commands_per_run": 1, "max_script_ops": 1, "timeout_ms": 10000});
        v["tools"]["commands"] = json!(["drawing.*", "layer.create"]);
        v["tools"]["queries"] = json!(["commands"]);
        v["tools"]["sensors"] = json!([]);
        v["tools"]["code_mode"] = json!(false);
        v
    });
    assert!(!blind.permissions.read && !blind.permissions.preview);
    let surface = build_tool_surface(&blind, &catalog()).unwrap();
    let names: Vec<&str> = surface.iter().map(|t| t.name.as_str()).collect();
    // The surface may still enumerate the spec's command tools; every call is refused typed.
    assert!(names.contains(&"drawing_line_create"));
    assert!(names.contains(&"layer_create"));
    assert!(!names.contains(&"run_script"));
    assert!(!names.contains(&"report"));
    let line_tool = surface
        .iter()
        .find(|t| matches!(&t.kind, ToolKind::Command { command, .. } if command == "drawing.line.create"))
        .expect("drawing_line_create tool listed");
    let ctx = agent_ctx(&blind, &ws.ws, &ws.plan, "s-blind-cmd");

    for mode in ["preview", "commit"] {
        let out = ctx.execute_tool(line_tool, &json!({"layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": mode}));
        assert!(!out.ok, "mode={mode} must be refused: {}", out.content);
        let err = out.error.as_ref().expect("typed refusal");
        assert_eq!(err.code, codes::PERMISSION_DENIED, "mode={mode}: {err}");
        assert!(err.message.contains("read=false"), "mode={mode}: {}", err.message);
        // No plan-derived data: empty affected ids/register, no hashes, no result/change, no plan name.
        assert_eq!(out.content["preview"]["ok"], false);
        assert_eq!(out.content["preview"]["affected_ids"], json!([]));
        assert_eq!(out.content["preview"]["register"], "");
        let text = out.content.to_string();
        for forbidden in ["ui0-curves-demo", "DERIVED", "before_sha256", "after_sha256", "e13", "entity_id"] {
            assert!(!text.contains(forbidden), "mode={mode} leaked `{forbidden}`: {text}");
        }
        assert!(out.preview.as_ref().unwrap().get("change").is_none() || out.preview.as_ref().unwrap()["change"].is_null());
    }
    // Direct preview helpers and the permission gate refuse the same way.
    let pr = ctx
        .preview_single("drawing.line.create", &json!({"layer": "curves", "a_um": [0, 0], "b_um": [1, 0]}), None, false, "preview")
        .unwrap();
    assert!(!pr.ok);
    assert_eq!(pr.error.as_ref().unwrap().code, codes::PERMISSION_DENIED);
    assert!(pr.affected_ids.is_empty() && pr.register.is_empty() && pr.change.is_null() && pr.result.is_null());
    assert!(pr.before_sha256.is_none() && pr.after_sha256.is_none());
    let err = ctx.preview_batch(&[proposed_line("curves", 0)], None, false, "preview").unwrap_err();
    assert_eq!(err.code, codes::PERMISSION_DENIED, "{err}");
    let err = ctx.gate_commit(vec![proposed_line("curves", 0)], "tool", None, None).unwrap_err();
    assert_eq!(err.code, codes::PERMISSION_DENIED, "{err}");
    // Sensors are refused before any path resolution too.
    let err = execute_sensor(&ctx, "dxf", &json!({"input": "nope.dxf"})).unwrap_err();
    assert_eq!(err.code, codes::PERMISSION_DENIED, "{err}");
    assert!(err.message.contains("read=false"), "{}", err.message);
    assert_eq!(before, plan_sha(&ws.plan), "blind spec never modifies the plan");
    // Audit shows typed refused previews and no proposal.
    let records = audit_records(&audit_path(&ws.ws));
    let previews: Vec<&Value> = records.iter().filter(|r| r["event"] == "preview").collect();
    assert!(!previews.is_empty());
    assert!(previews.iter().all(|r| r["ok"] == false && r["error"]["code"] == "PermissionDenied"));
    assert!(!records.iter().any(|r| r["event"] == "proposal"));

    // Session loop with the same blind spec: command tool calls are refused non-fatally.
    let scen = scenario(
        json!([
            { "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": "preview" } },
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": "commit" } }
            ] },
            { "text": "Refused.", "tool_calls": [] }
        ]),
        "",
    );
    let mut session = spawn_session(blind.clone(), &ws.ws, &ws.plan, "s-blind-loop", mock(&scen));
    let report = session.run("Try to preview", &Default::default());
    assert!(report.ok);
    let errs = report.errors();
    assert_eq!(errs.len(), 2, "{errs:?}");
    assert!(errs.iter().all(|(e, fatal)| e.code == codes::PERMISSION_DENIED && !*fatal));
    assert_eq!(before, plan_sha(&ws.plan));
    // Preview / tool-result / proposal payloads carry no plan-derived data (the done summary
    // still carries the file before/after hashes, which are integrity values, not plan content).
    let streamed = serde_json::to_string(
        &report
            .events
            .iter()
            .filter(|e| matches!(e, AgentEvent::Preview { .. } | AgentEvent::ToolResult { .. } | AgentEvent::Proposal { .. }))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    for forbidden in ["ui0-curves-demo", "DERIVED", "\"e13\"", "before_sha256", "after_sha256", "entity_id"] {
        assert!(!streamed.contains(forbidden), "tool stream leaked `{forbidden}`: {streamed}");
    }

    // ---- 2. read:true, preview:false ---------------------------------------------------------
    let ws2 = temp_ws();
    let before2 = plan_sha(&ws2.plan);
    let no_preview = spec_from_value(&{
        let mut v = base_spec("no-preview");
        v["permissions"] = json!({"read": true, "preview": false, "commit": "never", "max_commands_per_run": 1, "max_script_ops": 1, "timeout_ms": 10000});
        v["tools"]["commands"] = json!(["drawing.*"]);
        v
    });
    assert!(no_preview.permissions.read && !no_preview.permissions.preview);
    let surface2 = build_tool_surface(&no_preview, &catalog()).unwrap();
    let line2 = surface2
        .iter()
        .find(|t| matches!(&t.kind, ToolKind::Command { command, .. } if command == "drawing.line.create"))
        .unwrap();
    let ctx2 = agent_ctx(&no_preview, &ws2.ws, &ws2.plan, "s-no-preview");
    for mode in ["preview", "commit"] {
        let out = ctx2.execute_tool(line2, &json!({"layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": mode}));
        assert!(!out.ok, "mode={mode}: {}", out.content);
        let err = out.error.as_ref().unwrap();
        assert_eq!(err.code, codes::PERMISSION_DENIED, "{mode}: {err}");
        assert!(err.message.contains("preview=false"), "{mode}: {}", err.message);
        let text = out.content.to_string();
        for forbidden in ["ui0-curves-demo", "DERIVED", "before_sha256", "after_sha256", "\"e13\""] {
            assert!(!text.contains(forbidden), "preview=false leaked `{forbidden}`: {text}");
        }
    }
    let err = ctx2.preview_batch(&[proposed_line("curves", 0)], None, false, "preview").unwrap_err();
    assert_eq!(err.code, codes::PERMISSION_DENIED, "{err}");
    let err = ctx2.gate_commit(vec![proposed_line("curves", 0)], "tool", None, None).unwrap_err();
    assert_eq!(err.code, codes::PERMISSION_DENIED, "{err}");
    assert_eq!(before2, plan_sha(&ws2.plan));

    // ---- 3. Code mode gating ----------------------------------------------------------------
    // read=false: run_script refuses the whole script (no plan()/report()/preview()/commit()).
    let mut blind_perms = Permissions::for_standalone_script(CommitMode::Never, vec![]);
    blind_perms.read = false;
    blind_perms.preview = false;
    let blind_ctx = standalone_ctx(&ws.ws, &ws.plan, "blind-script", blind_perms, "s-blind-script");
    let out = run_script(&blind_ctx, "plan()", "blind-script");
    assert!(!out.ok);
    let err = out.error.as_ref().expect("typed refusal");
    assert_eq!(err.code, codes::PERMISSION_DENIED, "{err}");
    assert!(err.message.contains("read=false"), "{}", err.message);
    assert!(out.output.is_empty() && out.value.is_none() && out.proposal.is_none());
    let records = audit_records(&audit_path(&ws.ws));
    let refused = records.iter().rev().find(|r| r["event"] == "script_end" && r["detail"]["refused"] == true).expect("refused script audit");
    assert_eq!(refused["ok"], false);
    assert_eq!(refused["error"]["code"], "PermissionDenied");
    // read=true, preview=false: the script runs for read-only work (plan()), preview() refused typed.
    let mut no_preview_perms = Permissions::for_standalone_script(CommitMode::Never, vec![]);
    no_preview_perms.preview = false;
    let np_ctx = standalone_ctx(&ws2.ws, &ws2.plan, "np-script", no_preview_perms, "s-np-script");
    let out = run_script(
        &np_ctx,
        r#"
            let p = preview("drawing.line.create", #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] });
            let b = commit_batch([#{ name: "drawing.line.create", args: #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] } }]);
            let q = plan();
            #{ p_ok: p.ok, p_code: p.error.code, b_ok: b.ok, b_code: b.error.code, plan_name: q.name }
        "#,
        "np-script",
    );
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.clone().unwrap();
    assert_eq!(v["p_ok"], false);
    assert_eq!(v["p_code"], "PermissionDenied");
    assert_eq!(v["b_ok"], false);
    assert_eq!(v["b_code"], "PermissionDenied");
    assert_eq!(v["plan_name"], "ui0-curves-demo");
    assert!(out.proposal.is_none());
    assert_eq!(before2, plan_sha(&ws2.plan));
}

fn try_make_junction(link: &std::path::Path, target: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if let Ok(s) = status {
            if s.success() {
                if let Ok(md) = fs::symlink_metadata(link) {
                    return scarpa_agent::sensor::is_link_like(&md);
                }
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        // Unix equivalent of a junction: a directory symbolic link.
        std::os::unix::fs::symlink(target, link).is_ok()
            && fs::symlink_metadata(link)
                .map(|md| scarpa_agent::sensor::is_link_like(&md))
                .unwrap_or(false)
    }
}

fn try_make_file_symlink(link: &std::path::Path, target: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if let Ok(s) = status {
            if s.success() {
                return fs::symlink_metadata(link).map(|md| scarpa_agent::sensor::is_link_like(&md)).unwrap_or(false);
            }
        }
        // Fall back to std's symlink_file (may need Developer Mode / elevation).
        std::os::windows::fs::symlink_file(target, link).is_ok()
            && fs::symlink_metadata(link).map(|md| scarpa_agent::sensor::is_link_like(&md)).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
            && fs::symlink_metadata(link)
                .map(|md| scarpa_agent::sensor::is_link_like(&md))
                .unwrap_or(false)
    }
}
