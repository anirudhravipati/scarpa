//! Proposal lifecycle: pending proposals never write; accept is atomic with actor/approver
//! provenance; reject discards; stale/failed/repeated decisions are refused typed.

mod common;

use common::*;
use scarpa_agent::audit::AuditLog;
use scarpa_agent::error::codes;
use scarpa_agent::loop_cli::LoopCli;
use scarpa_agent::proposals::{
    default_audit_path, Acceptance, Proposal, ProposalState, ProposalStore, ProposedCommand,
};
use scarpa_agent::spec::AgentSpec;
use serde_json::{json, Value};
use std::fs;
use std::time::Duration;

fn load_builtin(id: &str) -> AgentSpec {
    let path = builtin_agents_dir().join(format!("{id}.json"));
    AgentSpec::parse_with_catalog(&fs::read_to_string(path).unwrap(), None, &catalog()).expect("builtin spec")
}

/// Run a one-proposal drafter scenario and return the pending proposal id.
fn propose_one(ws: &TestWs, session: &str, y: i64) -> String {
    let spec = load_builtin("drafter");
    let scen = scenario(
        json!([
            { "tool_calls": [ { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, y], "b_um": [50000, y], "mode": "commit" } } ] },
            { "text": "One proposal queued.", "tool_calls": [] }
        ]),
        "",
    );
    let mut s = spawn_session(spec, &ws.ws, &ws.plan, session, mock(&scen));
    let report = s.run("propose", &Default::default());
    assert!(report.ok, "{:?}", report.errors());
    report.summary.proposal_ids[0].clone()
}

fn loop_cli() -> LoopCli {
    LoopCli::new(loop_exe(), Duration::from_secs(30), None)
}

fn report_text(plan: &std::path::Path) -> String {
    loop_cli().report(plan).unwrap()
}

fn accepted_proposal(store: &ProposalStore, id: &str) -> Proposal {
    store.get(id).unwrap().unwrap()
}

#[test]
fn accept_executes_batch_atomically_with_actor_and_approver_provenance() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-accept", 0);
    assert_eq!(id, "p-s-accept-1");
    assert_eq!(before, plan_sha(&ws.plan), "proposal alone must not change the plan");

    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let out = store
        .accept(&id, None, "human:architect", &loop_cli(), &audit)
        .expect("accept");

    let after = plan_sha(&ws.plan);
    assert_ne!(before, after);
    assert_eq!(out.before_sha256, before);
    assert_eq!(out.after_sha256, after);
    assert_eq!(out.plan_path, ws.plan);
    assert_eq!(out.proposal.state, ProposalState::Accepted);
    let acc: &Acceptance = out.proposal.accepted.as_ref().expect("acceptance provenance");
    assert_eq!(acc.approver, "human:architect");
    assert_eq!(acc.before_sha256, before);
    assert_eq!(acc.after_sha256, after);
    assert_eq!(acc.affected_ids, vec!["e13"]);
    assert!(acc.register.starts_with("FACTS 0 / DERIVED "), "{}", acc.register);
    assert!(acc.register.contains("PROPOSED 0"), "{}", acc.register);
    assert_eq!(acc.register, out.batch_result["register"].as_str().unwrap());
    assert!(acc.accepted_at.ends_with('Z'));
    // The batch result records the agent actor on the executed command.
    assert_eq!(out.batch_result["ok"], true);
    assert_eq!(out.batch_result["mode"], "commit");
    assert_eq!(out.batch_result["results"][0]["actor"], json!({"kind": "agent", "id": "drafter"}));
    assert_eq!(out.batch_result["results"][0]["result"]["entity_id"], "e13");
    assert_eq!(out.batch_result["before_sha256"], before);
    assert_eq!(out.batch_result["after_sha256"], after);

    // The plan really gained the confirmed line on layer curves.
    let report = report_text(&ws.plan);
    assert!(report.contains("entities total=13 confirmed=13 proposed=0"), "{report}");
    assert!(report.contains("lines=1"), "{report}");

    // Store is persisted (a fresh handle sees the accepted state).
    let reopened = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let p = accepted_proposal(&reopened, &id);
    assert_eq!(p.state, ProposalState::Accepted);
    assert_eq!(p.accepted.as_ref().unwrap().approver, "human:architect");

    // Audit: the accept continues the proposal's session and records actor + approver.
    let records = audit_records(&audit_path(&ws.ws));
    let accepted_rec = records.last().unwrap();
    assert_eq!(accepted_rec["event"], "proposal_accepted");
    assert_eq!(accepted_rec["session"], "s-accept");
    assert_eq!(accepted_rec["actor"], "agent:drafter");
    assert_eq!(accepted_rec["approver"], "human:architect");
    assert_eq!(accepted_rec["proposal_id"], id);
    assert_eq!(accepted_rec["tool"], "proposals.accept");
    assert_eq!(accepted_rec["ok"], true);
    assert_eq!(accepted_rec["detail"]["batch_result"]["after_sha256"], after);
    assert_eq!(accepted_rec["preview"]["after_sha256"], after);
    // Sequence numbers continue per session without gaps.
    let seqs: Vec<u64> = records
        .iter()
        .filter(|r| r["session"] == "s-accept")
        .map(|r| r["seq"].as_u64().unwrap())
        .collect();
    let mut sorted = seqs.clone();
    sorted.sort_unstable();
    assert_eq!(seqs, sorted);
    assert_eq!(seqs, (1..=seqs.len() as u64).collect::<Vec<_>>());

    // Accepted proposal cannot be accepted or rejected again.
    let err = store.accept(&id, None, "human:architect", &loop_cli(), &audit).unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_STATE);
    assert!(err.message.contains("is accepted"), "{}", err.message);
    let err = store.reject(&id, "human:architect", None, &audit).unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_STATE);
    assert_eq!(after, plan_sha(&ws.plan), "refused decisions must not touch the plan");
}

#[test]
fn stale_base_is_refused_and_leaves_plan_and_proposal_untouched() {
    let ws = temp_ws();
    let id1 = propose_one(&ws, "s-stale", 0);
    let id2 = propose_one(&ws, "s-stale", 5000);
    assert_eq!(id2, "p-s-stale-2");
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();

    store.accept(&id1, None, "human:cli", &loop_cli(), &audit).unwrap();
    let after_first = plan_sha(&ws.plan);
    let err = store.accept(&id2, None, "human:cli", &loop_cli(), &audit).unwrap_err();
    assert_eq!(err.code, codes::STALE_BASE);
    assert!(err.message.contains("stale base"), "{}", err.message);
    assert!(err.message.contains(&id2));
    assert_eq!(after_first, plan_sha(&ws.plan), "stale accept must not write");
    assert_eq!(accepted_proposal(&store, &id2).state, ProposalState::Pending);
    // The stale failure is visible in the audit log.
    let records = audit_records(&audit_path(&ws.ws));
    let failed = records
        .iter()
        .find(|r| r["event"] == "proposal_accept_failed" && r["proposal_id"] == id2.as_str())
        .expect("accept failure audit");
    assert_eq!(failed["ok"], false);
    assert_eq!(failed["error"]["code"], "StaleBase");
    assert_eq!(failed["approver"], "human:cli");

    // Rejecting the now-stale proposal is allowed and discards it without touching the plan.
    let rejected = store.reject(&id2, "human:cli", Some("superseded"), &audit).unwrap();
    assert_eq!(rejected.state, ProposalState::Rejected);
    let rej = rejected.rejected.as_ref().unwrap();
    assert_eq!(rej.approver, "human:cli");
    assert_eq!(rej.reason.as_deref(), Some("superseded"));
    assert_eq!(after_first, plan_sha(&ws.plan));
    let last = audit_records(&audit_path(&ws.ws)).pop().unwrap();
    assert_eq!(last["event"], "proposal_rejected");
    assert_eq!(last["proposal_id"], id2);
    assert_eq!(last["args"]["reason"], "superseded");
    // Rejecting again is refused typed.
    let err = store.reject(&id2, "human:cli", None, &audit).unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_STATE);
}

#[test]
fn reject_never_touches_the_plan_and_unknown_ids_are_typed() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-reject", 0);
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let updated = store.reject(&id, "human:architect", Some("not wanted"), &audit).unwrap();
    assert_eq!(updated.state, ProposalState::Rejected);
    assert!(updated.accepted.is_none());
    assert_eq!(before, plan_sha(&ws.plan));
    assert!(!report_text(&ws.plan).contains("lines=1"));

    let err = store.accept("p-does-not-exist", None, "human:cli", &loop_cli(), &audit).unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_NOT_FOUND);
    let err = store.reject("p-does-not-exist", "human:cli", None, &audit).unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_NOT_FOUND);
}

#[test]
fn failing_batch_on_accept_aborts_whole_batch_atomically_and_keeps_proposal_pending() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    // Handcraft a pending proposal whose preview is fine but whose second command fails at
    // commit time (duplicate layer name): exec-batch must abort the whole batch.
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let seq = store.peek_next_seq().unwrap();
    // proposal id is deterministic: p-<session>-<seq>
    let real_id = ProposalStore::proposal_id("s-badbatch", seq);
    let bad = Proposal {
        id: real_id.clone(),
        agent_id: "drafter".into(),
        session: "s-badbatch".into(),
        seq,
        created_at: "2027-01-01T00:00:00.000Z".into(),
        actor: "agent:drafter".into(),
        actor_kind: "agent".into(),
        plan: ws.plan.display().to_string(),
        source: "tool".into(),
        script: None,
        commands: vec![
            proposed_line("curves", 0),
            ProposedCommand {
                name: "layer.create".into(),
                version: 1,
                args: json!({ "name": "curves" }), // duplicate existing layer -> fails at commit
            },
        ],
        preview: json!({ "ok": true, "result": {}, "change": {}, "affected_ids": ["e13"], "register": "preview-only" }),
        base_sha256: before.clone(),
        state: ProposalState::Pending,
        accepted: None,
        rejected: None,
    };
    store.add(bad).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let err = store.accept(&real_id, None, "human:cli", &loop_cli(), &audit).unwrap_err();
    assert_eq!(err.code, codes::LOOP_FAILED, "{err}");
    assert!(err.message.contains("layer"), "{}", err.message);
    assert_eq!(before, plan_sha(&ws.plan), "a failing batch must leave the plan byte-identical");
    assert_eq!(accepted_proposal(&store, &real_id).state, ProposalState::Pending);
    // No temporary outputs left in the workspace.
    let leftovers: Vec<String> = fs::read_dir(&ws.ws)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".agent-accept-"))
        .collect();
    assert!(leftovers.is_empty(), "temp files left: {leftovers:?}");
    let records = audit_records(&audit_path(&ws.ws));
    let failed = records
        .iter()
        .find(|r| r["event"] == "proposal_accept_failed")
        .expect("failure audited");
    assert_eq!(failed["error"]["code"], "LoopFailed");
}

#[test]
fn accept_with_plan_override_writes_the_copy_only() {
    let ws = temp_ws();
    let copy = ws.ws.join("copy.scarpa");
    fs::copy(&ws.plan, &copy).unwrap();
    let original_before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-override", 0);
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let out = store.accept(&id, Some(&copy), "human:cli", &loop_cli(), &audit).unwrap();
    assert_eq!(out.plan_path, copy);
    assert_eq!(original_before, plan_sha(&ws.plan), "override plan only");
    assert_ne!(original_before, plan_sha(&copy));
    assert!(report_text(&copy).contains("entities total=13"));
    assert!(report_text(&ws.plan).contains("entities total=12"));
}

#[test]
fn batch_proposal_of_several_commands_accepts_with_sequential_ids() {
    let ws = temp_ws();
    let spec = spec_from_value(&base_spec("batcher"));
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-batch");
    let outcome = ctx
        .gate_commit(
            vec![proposed_line("curves", 0), proposed_line("curves", 1000), proposed_line("curves", 2000)],
            "tool",
            None,
            None,
        )
        .expect("gate confirm returns proposal");
    let p = match outcome {
        scarpa_agent::tools::CommitOutcome::Proposed(p) => p,
        _ => panic!("expected proposal"),
    };
    assert_eq!(p.commands.len(), 3);
    assert_eq!(p.preview["affected_ids"], json!(["e13", "e14", "e15"]));
    assert_eq!(p.preview["result"]["results"].as_array().unwrap().len(), 3);
    assert_eq!(plan_sha(&ws.plan), p.base_sha256, "proposal did not write");

    let audit = AuditLog::open(&default_audit_path(&ws.ws)).unwrap();
    let out = ctx
        .proposals
        .accept(&p.id, None, "human:cli", &loop_cli(), &audit)
        .unwrap();
    let report = report_text(&ws.plan);
    assert!(report.contains("entities total=15 confirmed=15 proposed=0"), "{report}");
    assert!(report.contains("lines=3"), "{report}");
    assert_eq!(out.proposal.accepted.as_ref().unwrap().affected_ids, vec!["e13", "e14", "e15"]);
    assert_eq!(out.batch_result["results"].as_array().unwrap().len(), 3);
    // Accepting a second time after plan change is still a state error (not a second write).
    let err = ctx
        .proposals
        .accept(&p.id, None, "human:cli", &loop_cli(), &audit)
        .unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_STATE);
}

#[test]
fn duplicate_proposal_sequence_is_refused_and_store_roundtrips() {
    let ws = temp_ws();
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let seq = store.peek_next_seq().unwrap();
    assert_eq!(seq, 1);
    let mk = |seq: u64, id: &str| Proposal {
        id: id.into(),
        agent_id: "drafter".into(),
        session: "s".into(),
        seq,
        created_at: "t".into(),
        actor: "agent:drafter".into(),
        actor_kind: "agent".into(),
        plan: ws.plan.display().to_string(),
        source: "tool".into(),
        script: None,
        commands: vec![proposed_line("curves", 0)],
        preview: json!({"ok": true, "result": {}, "change": {}, "affected_ids": ["e13"], "register": ""}),
        base_sha256: plan_sha(&ws.plan),
        state: ProposalState::Pending,
        accepted: None,
        rejected: None,
    };
    store.add(mk(1, "p-s-1")).unwrap();
    assert_eq!(store.peek_next_seq().unwrap(), 2);
    // wrong sequence
    let err = store.add(mk(5, "p-s-5")).unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_STATE);
    // duplicate id
    let err = store.add(mk(2, "p-s-1")).unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_STATE);
    // persisted file is valid schema-tagged JSON
    let file: Value = read_json(&proposals_path(&ws.ws));
    assert_eq!(file["schema"], "scarpa.agent.proposals/1");
    assert_eq!(file["next_seq"], 2);
    assert_eq!(file["proposals"].as_array().unwrap().len(), 1);

    // A corrupted store is a typed IO error, not a panic.
    write_file(&proposals_path(&ws.ws), "{ not json");
    let err = ProposalStore::open(&proposals_path(&ws.ws)).unwrap_err();
    assert_eq!(err.code, codes::IO);
    write_file(&proposals_path(&ws.ws), r#"{"schema":"scarpa.agent.proposals/9","next_seq":1,"proposals":[]}"#);
    let err = ProposalStore::open(&proposals_path(&ws.ws)).unwrap_err();
    assert!(err.message.contains("schema"));
}
