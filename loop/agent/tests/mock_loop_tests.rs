//! Mock-provider tool loop, permission gate behaviour, budgets, timeout and cancel.

mod common;

use common::*;
use scarpa_agent::error::codes;
use scarpa_agent::provider::{
    CompletionRequest, CompletionResponse, ModelProvider, ToolCall,
};
use scarpa_agent::session::AgentEvent;
use scarpa_agent::spec::AgentSpec;
use serde_json::{json, Value};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn load_builtin(id: &str) -> AgentSpec {
    let path = builtin_agents_dir().join(format!("{id}.json"));
    AgentSpec::parse_with_catalog(&fs::read_to_string(path).unwrap(), None, &catalog()).expect("builtin spec")
}

fn event_types(report: &scarpa_agent::session::RunReport) -> Vec<&'static str> {
    report.events.iter().map(|e| e.event_type()).collect()
}

#[test]
fn drafter_mock_loop_proposes_without_writing_and_audits_everything() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let spec = load_builtin("drafter");
    let scen = scenario(
        json!([
            { "text": "Reading the plan.", "tool_calls": [ { "name": "report", "args": {} } ] },
            { "text": "Previewing then proposing a line.", "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [60000, 0], "mode": "preview" } },
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [60000, 0], "mode": "commit" } }
            ] },
            { "text": "Line queued as a pending proposal; the plan was not changed.", "tool_calls": [] }
        ]),
        "Done.",
    );
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-drafter", mock(&scen));
    let report = session.run("Draw a 60 mm line on layer curves", &Default::default());

    assert!(report.ok, "run failed: {:?}", report.errors());
    assert_eq!(report.summary.stop_reason, "completed");
    assert_eq!(report.summary.steps, 3);
    assert_eq!(report.summary.tool_calls, 3);
    assert_eq!(report.summary.proposal_ids, vec!["p-s-drafter-1"]);
    assert_eq!(report.summary.commands_queued, 1);
    assert!(!report.summary.plan_changed);
    assert_eq!(before, plan_sha(&ws.plan), "confirm mode must never write the plan");
    assert!(report.texts().iter().any(|t| t.contains("pending proposal")));

    let types = event_types(&report);
    assert_eq!(types[0], "session");
    assert_eq!(types[1], "context");
    assert!(types.contains(&"tool_call"));
    assert!(types.contains(&"preview"));
    assert!(types.contains(&"proposal"));
    assert!(types.contains(&"tool_result"));
    assert_eq!(types.last(), Some(&"done"));
    let proposals: Vec<_> = report.proposals();
    assert_eq!(proposals.len(), 1);

    // Proposal record fields and preview.
    let store = scarpa_agent::proposals::ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let list = store.list().unwrap();
    assert_eq!(list.len(), 1);
    let p = &list[0];
    assert_eq!(p.id, "p-s-drafter-1");
    assert_eq!(p.agent_id, "drafter");
    assert_eq!(p.actor, "agent:drafter");
    assert_eq!(p.actor_kind, "agent");
    assert_eq!(p.session, "s-drafter");
    assert_eq!(p.seq, 1);
    assert_eq!(p.state, scarpa_agent::ProposalState::Pending);
    assert_eq!(p.base_sha256, before);
    assert_eq!(p.commands.len(), 1);
    assert_eq!(p.commands[0].name, "drawing.line.create");
    assert_eq!(p.commands[0].args, json!({ "layer": "curves", "a_um": [0, 0], "b_um": [60000, 0] }));
    assert_eq!(p.preview["ok"], true);
    assert_eq!(p.preview["result"]["entity_id"], "e13");
    assert_eq!(p.preview["affected_ids"], json!(["e13"]));
    assert!(p.preview["register"].as_str().unwrap().starts_with("FACTS 0 / DERIVED 12"));
    assert!(p.preview["change"].is_object());
    assert!(p.preview["before_sha256"].is_string());
    assert!(p.preview["after_sha256"].is_string());

    // Audit log: append-only JSONL with the required fields on every record.
    let records = audit_records(&audit_path(&ws.ws));
    assert!(records.len() >= 6, "audit records: {}", records.len());
    let mut last_seq = 0u64;
    for r in &records {
        assert_eq!(r["schema"], "scarpa.agent.audit/1");
        assert_eq!(r["session"], "s-drafter");
        assert_eq!(r["actor"], "agent:drafter");
        assert!(r["tool"].is_string());
        assert!(r.get("args").is_some());
        assert!(r["ts"].as_str().unwrap().ends_with('Z'));
        let seq = r["seq"].as_u64().unwrap();
        assert!(seq > last_seq, "audit seq must increase: {seq} after {last_seq}");
        last_seq = seq;
    }
    let tool_calls: Vec<&Value> = records.iter().filter(|r| r["event"] == "tool_call").collect();
    assert_eq!(tool_calls.len(), 3);
    assert!(tool_calls.iter().any(|r| r["tool"] == "report"));
    let commit_call = tool_calls
        .iter()
        .find(|r| r["tool"] == "drawing.line.create" && r["proposal_id"].as_str().is_some())
        .expect("commit tool_call record carries proposal id");
    assert_eq!(commit_call["proposal_id"], "p-s-drafter-1");
    assert!(commit_call["preview"].is_object());
    let proposals_audit: Vec<&Value> = records.iter().filter(|r| r["event"] == "proposal").collect();
    assert_eq!(proposals_audit.len(), 1);
    assert_eq!(proposals_audit[0]["proposal_id"], "p-s-drafter-1");
    assert_eq!(proposals_audit[0]["preview"]["affected_ids"], json!(["e13"]));
    assert!(records.iter().any(|r| r["event"] == "preview" && r["tool"] == "drawing.line.create"));
}

#[test]
fn checker_is_read_only_and_unknown_tools_are_refused_typed() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let spec = load_builtin("checker");
    let scen = scenario(
        json!([
            { "text": "Report first.", "tool_calls": [ { "name": "report", "args": {} } ] },
            { "text": "Trying a mutating tool that is not mine.", "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": "commit" } },
                { "name": "run_script", "args": { "script": "1" } },
                { "name": "report", "args": { "unexpected": true } }
            ] },
            { "text": "All refused; nothing changed.", "tool_calls": [] }
        ]),
        "",
    );
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-checker", mock(&scen));
    let report = session.run("Critique the plan", &Default::default());
    assert!(report.ok, "refusals are non-fatal");
    assert_eq!(before, plan_sha(&ws.plan));
    assert!(report.proposals().is_empty());
    let errs = report.errors();
    assert_eq!(errs.len(), 3, "{errs:?}");
    assert!(errs.iter().all(|(_, fatal)| !fatal));
    assert_eq!(errs[0].0.code, codes::COMMAND_NOT_ALLOWED);
    assert!(errs[0].0.message.contains("not available to this agent"));
    assert!(errs[1].0.message.contains("run_script"));
    assert_eq!(errs[2].0.code, codes::INVALID_ARGS);
    let store = scarpa_agent::proposals::ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    assert!(store.list().unwrap().is_empty());
    let records = audit_records(&audit_path(&ws.ws));
    assert!(!records.iter().any(|r| r["event"] == "proposal" || r["event"] == "commit"));
    // the checker's audit records carry actor agent:checker
    assert!(records.iter().all(|r| r["actor"] == "agent:checker"));
}

#[test]
fn commit_never_refuses_commit_but_allows_preview() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let mut specv = base_spec("previewer");
    specv["permissions"]["commit"] = json!("never");
    let spec = spec_from_value(&specv);
    let scen = scenario(
        json!([
            { "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": "preview" } },
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": "commit" } }
            ] },
            { "text": "Preview worked, commit refused.", "tool_calls": [] }
        ]),
        "",
    );
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-never", mock(&scen));
    let report = session.run("Try", &Default::default());
    assert!(report.ok);
    assert_eq!(before, plan_sha(&ws.plan));
    assert!(report.proposals().is_empty());
    let errs = report.errors();
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].0.code, codes::PERMISSION_DENIED);
    assert!(errs[0].0.message.contains("commit policy 'never'"));
    // preview still succeeded
    let tool_results: Vec<_> = report
        .events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::ToolResult { ok, result, .. } => Some((*ok, result.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(tool_results.len(), 2);
    assert!(tool_results[0].0);
    assert_eq!(tool_results[0].1["mode"], "preview");
    assert!(!tool_results[1].0);
    assert_eq!(tool_results[1].1["error"]["code"], "PermissionDenied");
    let store = scarpa_agent::proposals::ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn failed_preview_returns_typed_error_and_does_not_queue() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let spec = spec_from_value(&base_spec("careful"));
    let scen = scenario(
        json!([
            { "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "no-such-layer", "a_um": [0, 0], "b_um": [1000, 0], "mode": "commit" } },
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [0, 0], "mode": "preview" } }
            ] },
            { "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": "commit" } }
            ] },
            { "text": "Corrected after the typed error.", "tool_calls": [] }
        ]),
        "",
    );
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-retry", mock(&scen));
    let report = session.run("Try and correct", &Default::default());
    assert!(report.ok);
    assert_eq!(before, plan_sha(&ws.plan));
    let errs = report.errors();
    assert_eq!(errs.len(), 2, "{errs:?}");
    assert!(errs[0].0.message.contains("layer"), "{}", errs[0].0.message);
    assert!(errs[1].0.message.to_ascii_lowercase().contains("degenerate") || errs[1].0.code == codes::LOOP_FAILED, "{}", errs[1].0.message);
    // Only the corrected commit created a proposal.
    assert_eq!(report.summary.proposal_ids, vec!["p-s-retry-1"]);
    let store = scarpa_agent::proposals::ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    assert_eq!(store.list().unwrap()[0].commands.len(), 1);
}

#[test]
fn auto_commit_executes_only_exact_allowlisted_non_destructive_commands() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let mut specv = base_spec("auto-drafter");
    specv["permissions"]["commit"] = json!("auto");
    specv["permissions"]["commit_command_allow"] = json!(["drawing.line.create"]);
    let spec = spec_from_value(&specv);
    let scen = scenario(
        json!([
            { "text": "Committing an allowlisted line.", "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [50000, 0], "mode": "commit" } }
            ] },
            { "text": "Trying a non-allowlisted and a destructive command.", "tool_calls": [
                { "name": "layer_create", "args": { "name": "new-layer", "mode": "commit" } },
                { "name": "drawing_erase", "args": { "id": "e1", "mode": "commit" } }
            ] },
            { "text": "Only the allowlisted line was written.", "tool_calls": [] }
        ]),
        "",
    );
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-auto", mock(&scen));
    let report = session.run("Draw and try more", &Default::default());
    assert!(report.ok, "{:?}", report.errors());
    let after = plan_sha(&ws.plan);
    assert_ne!(before, after, "allowlisted auto commit must write the plan");
    assert!(report.summary.plan_changed);
    assert_eq!(report.summary.auto_committed, 1);
    assert!(report.summary.proposal_ids.is_empty());
    let errs = report.errors();
    assert_eq!(errs.len(), 2, "{errs:?}");
    assert!(errs.iter().all(|(e, fatal)| e.code == codes::PERMISSION_DENIED && !*fatal));
    assert!(errs[0].0.message.contains("layer.create"));
    assert!(errs[1].0.message.contains("drawing.erase"));

    // The plan really gained one line (12 -> 13 entities), and nothing was erased.
    let report_text = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), Duration::from_secs(10), None)
        .report(&ws.plan)
        .unwrap();
    assert!(report_text.contains("entities total=13 confirmed=13 proposed=0"), "{report_text}");
    assert!(report_text.contains("lines=1"), "{report_text}");

    // commit=auto does not use the proposal store; it audits commit records instead.
    let store = scarpa_agent::proposals::ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    assert!(store.list().unwrap().is_empty());
    let records = audit_records(&audit_path(&ws.ws));
    let commits: Vec<&Value> = records.iter().filter(|r| r["event"] == "commit").collect();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0]["actor"], "agent:auto-drafter");
    assert_eq!(commits[0]["tool"], "drawing.line.create");
    assert_eq!(commits[0]["args"]["commands"][0]["name"], "drawing.line.create");
    assert_eq!(commits[0]["ok"], true);
    assert_eq!(commits[0]["detail"]["after_sha256"], after);
    assert!(commits[0]["preview"]["ok"] == true);
    // The destructive command's refusal is audited too, with a typed error.
    let refused: Vec<&Value> = records
        .iter()
        .filter(|r| r["event"] == "tool_call" && r["ok"] == false)
        .collect();
    assert_eq!(refused.len(), 2);

    // commit=auto event emitted for the direct write.
    assert!(report.events.iter().any(|e| matches!(e, AgentEvent::Commit { .. })));
}

#[test]
fn tool_call_and_command_budgets_stop_or_refuse_typed() {
    // Tool-call cap: fatal, typed, run stops.
    let ws = temp_ws();
    let mut specv = base_spec("cap-tools");
    specv["permissions"]["max_tool_calls"] = json!(1);
    let spec = spec_from_value(&specv);
    let scen = scenario(
        json!([
            { "tool_calls": [ { "name": "report", "args": {} }, { "name": "report", "args": {} } ] },
            { "text": "never reached", "tool_calls": [] }
        ]),
        "",
    );
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-cap1", mock(&scen));
    let report = session.run("x", &Default::default());
    assert!(!report.ok);
    assert_eq!(report.summary.stop_reason, codes::BUDGET_EXCEEDED);
    assert_eq!(report.summary.tool_calls, 1);
    assert!(report.summary.stop_message.as_deref().unwrap().contains("max_tool_calls"));
    assert!(report.events.iter().any(|e| matches!(e, AgentEvent::Error { error, fatal: true } if error.code == codes::BUDGET_EXCEEDED)));
    assert!(!report.texts().iter().any(|t| t.contains("never reached")));

    // Command budget: second commit refused non-fatally; first proposal stands.
    let ws2 = temp_ws();
    let before = plan_sha(&ws2.plan);
    let mut specv2 = base_spec("cap-commands");
    specv2["permissions"]["max_commands_per_run"] = json!(1);
    let spec2 = spec_from_value(&specv2);
    let scen2 = scenario(
        json!([
            { "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": "commit" } },
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 1000], "b_um": [1000, 1000], "mode": "commit" } }
            ] },
            { "text": "One proposal only.", "tool_calls": [] }
        ]),
        "",
    );
    let mut session2 = spawn_session(spec2, &ws2.ws, &ws2.plan, "s-cap2", mock(&scen2));
    let report2 = session2.run("x", &Default::default());
    assert!(report2.ok);
    assert_eq!(before, plan_sha(&ws2.plan));
    assert_eq!(report2.summary.proposal_ids.len(), 1);
    let errs = report2.errors();
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].0.code, codes::BUDGET_EXCEEDED);
    assert!(errs[0].0.message.contains("max_commands_per_run (1)"));
    let store = scarpa_agent::proposals::ProposalStore::open(&proposals_path(&ws2.ws)).unwrap();
    assert_eq!(store.list().unwrap().len(), 1);
}

#[test]
fn token_budget_is_enforced_when_provider_reports_usage() {
    let ws = temp_ws();
    let mut specv = base_spec("token-cap");
    specv["permissions"]["max_tokens_per_run"] = json!(500);
    let spec = spec_from_value(&specv);
    let scen = json!({
        "schema": "scarpa.agent.mock/1",
        "usage": { "prompt_tokens": 400, "completion_tokens": 600, "total_tokens": 1000 },
        "turns": [
            { "text": "first turn", "tool_calls": [ { "name": "report", "args": {} } ] },
            { "text": "second turn must not be requested", "tool_calls": [] }
        ]
    });
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-tokens", mock(&scen));
    let report = session.run("x", &Default::default());
    assert!(!report.ok);
    assert_eq!(report.summary.stop_reason, codes::BUDGET_EXCEEDED);
    assert_eq!(report.summary.tokens_used, 1000);
    assert_eq!(report.summary.steps, 1);
    assert!(report.summary.stop_message.as_deref().unwrap().contains("token budget"));
    assert!(!report.texts().iter().any(|t| t.contains("second turn")));
}

struct SlowProvider {
    delay: Duration,
    calls: usize,
}

impl ModelProvider for SlowProvider {
    fn name(&self) -> &str {
        "slow-test"
    }
    fn complete(&mut self, _request: &CompletionRequest) -> scarpa_agent::AgentResult<CompletionResponse> {
        self.calls += 1;
        std::thread::sleep(self.delay);
        Ok(CompletionResponse {
            text: "slow reply".to_string(),
            tool_calls: vec![ToolCall::new("call-slow-1", "report", json!({}))],
            usage: None,
            finish_reason: Some("tool_calls".into()),
        })
    }
}

#[test]
fn run_timeout_is_enforced_before_the_next_tool_call() {
    let ws = temp_ws();
    let mut specv = base_spec("timeout");
    specv["permissions"]["timeout_ms"] = json!(100);
    let spec = spec_from_value(&specv);
    let provider = Box::new(SlowProvider {
        delay: Duration::from_millis(180),
        calls: 0,
    });
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-timeout", provider);
    let start = Instant::now();
    let report = session.run("x", &Default::default());
    assert!(!report.ok);
    assert_eq!(report.summary.stop_reason, codes::TIMEOUT);
    assert_eq!(report.summary.tool_calls, 0, "the tool must not run after the deadline");
    assert!(report.summary.stop_message.as_deref().unwrap().contains("time budget"));
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(plan_sha(&ws.plan), plan_sha(&ws.plan));
}

#[test]
fn cancellation_before_run_stops_typed_without_calling_the_model() {
    let ws = temp_ws();
    let spec = spec_from_value(&base_spec("cancellable"));
    let scen = scenario(json!([{ "text": "should not appear", "tool_calls": [] }]), "");
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-cancel", mock(&scen));
    let cancel = session.cancel_handle();
    cancel.store(true, Ordering::SeqCst);
    let report = session.run("x", &Default::default());
    assert!(!report.ok);
    assert_eq!(report.summary.stop_reason, codes::CANCELLED);
    assert_eq!(report.summary.steps, 0, "provider must not be called after cancel");
    assert!(!report.texts().iter().any(|t| t.contains("should not appear")));

    // Cancel handle is a shared flag: clearing it lets a fresh run proceed.
    cancel.store(false, Ordering::SeqCst);
    let report2 = session.run("x", &Default::default());
    assert!(report2.ok);
}

#[test]
fn mock_run_is_deterministic_apart_from_timestamps_and_ids() {
    let run_once = || {
        let ws = temp_ws();
        let spec = load_builtin("drafter");
        let scen = scenario(
            json!([
                { "tool_calls": [ { "name": "report", "args": {} } ] },
                { "tool_calls": [ { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [10, 20], "b_um": [300, 400], "mode": "commit" } } ] },
                { "text": "Proposed.", "tool_calls": [] }
            ]),
            "",
        );
        let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-det", mock(&scen));
        let report = session.run("Draw", &Default::default());
        assert!(report.ok);
        let store = scarpa_agent::proposals::ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
        let p = store.list().unwrap().remove(0);
        let audit = audit_records(&audit_path(&ws.ws));
        let events: Vec<Value> = report
            .events
            .iter()
            .filter(|e| matches!(e, AgentEvent::Text { .. } | AgentEvent::ToolCall { .. } | AgentEvent::Preview { .. }))
            .map(|e| serde_json::to_value(e).unwrap())
            .collect();
        (p.commands, p.preview, p.id, events, audit.len())
    };
    let (cmds1, preview1, id1, events1, audit_len1) = run_once();
    let (cmds2, preview2, id2, events2, audit_len2) = run_once();
    assert_eq!(cmds1, cmds2);
    assert_eq!(preview1, preview2);
    assert_eq!(id1, id2);
    assert_eq!(events1, events2);
    assert_eq!(audit_len1, audit_len2);
}

#[test]
fn usage_tokens_without_total_use_prompt_plus_completion() {
    let ws = temp_ws();
    let mut specv = base_spec("usage-sum");
    specv["permissions"]["max_tokens_per_run"] = json!(100);
    let spec = spec_from_value(&specv);
    let scen = json!({
        "schema": "scarpa.agent.mock/1",
        "turns": [
            { "text": "a", "tool_calls": [ { "name": "report", "args": {} } ], "usage": { "prompt_tokens": 60, "completion_tokens": 50 } },
            { "text": "b", "tool_calls": [] }
        ]
    });
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-usage", mock(&scen));
    let report = session.run("x", &Default::default());
    // 110 > 100 is detected at the top of the next iteration, before turn 2.
    assert!(!report.ok);
    assert_eq!(report.summary.stop_reason, codes::BUDGET_EXCEEDED);
    assert_eq!(report.summary.tokens_used, 110);
    assert!(!report.texts().iter().any(|t| t == "b"));
    let _ = AtomicBool::new(false);
}
