//! Proposal lifecycle: pending proposals never write; accept is atomic with actor/approver
//! provenance; reject discards; stale/failed/repeated decisions are refused typed.

mod common;

use common::*;
use scarpa_agent::audit::AuditLog;
use scarpa_agent::error::codes;
use scarpa_agent::loop_cli::LoopCli;
use scarpa_agent::proposals::{
    default_audit_path, lock_path_for, Acceptance, Proposal, ProposalState, ProposalStore,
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
fn tampered_proposals_are_refused_type_before_any_write_and_audited() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-tamper", 0);
    let original = fs::read_to_string(proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();

    let tamper = |name: &str, mutate: &dyn Fn(&mut Value)| {
        let mut file: Value = serde_json::from_str(&original).unwrap();
        let p = file["proposals"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|p| p["id"] == id.as_str())
            .expect("proposal in store");
        mutate(p);
        write_json(&proposals_path(&ws.ws), &file);
        let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
        let err = store
            .accept(&id, None, "human:cli", &loop_cli(), &audit)
            .unwrap_err();
        assert_eq!(err.code, codes::PROPOSAL_INVALID, "{name}: {err}");
        assert!(err.message.contains("integrity check"), "{name}: {}", err.message);
        assert_eq!(before, plan_sha(&ws.plan), "{name}: tampered accept must not write the plan");
        let reopened = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
        assert_eq!(reopened.get(&id).unwrap().unwrap().state, ProposalState::Pending, "{name}");
        let records = audit_records(&audit_path(&ws.ws));
        let last = records.last().unwrap();
        assert_eq!(last["event"], "proposal_accept_failed", "{name}");
        assert_eq!(last["error"]["code"], "ProposalInvalid", "{name}");
        assert_eq!(last["proposal_id"], id.as_str(), "{name}");
    };

    // 1. Commands changed but stored preview kept: passes structural checks, then the fresh
    //    preview disagrees with the stored preview fingerprint.
    tamper("commands-substituted", &|p| {
        p["commands"][0]["args"]["b_um"] = json!([999999, 0]);
    });
    // 2. Forged actor kind.
    tamper("actor-kind", &|p| {
        p["actor_kind"] = json!("human");
        p["actor"] = json!("human:drafter");
    });
    // 3. Actor label does not match actor_kind:agent_id.
    tamper("actor-label", &|p| {
        p["actor"] = json!("agent:someone-else");
    });
    // 4. Non-token agent id / script path trick.
    tamper("agent-id", &|p| {
        p["agent_id"] = json!("../evil");
    });
    // 5. Unknown argument smuggled into a valid command.
    tamper("unknown-arg", &|p| {
        p["commands"][0]["args"]["evil"] = json!(1);
    });
    // 6. Command not in the catalog.
    tamper("unknown-command", &|p| {
        p["commands"][0]["name"] = json!("drawing.ghost");
    });
    // 7. Non-envelope CLI verb.
    tamper("cli-only-command", &|p| {
        p["commands"][0]["name"] = json!("report");
    });
    // 8. Wrong command version.
    tamper("bad-version", &|p| {
        p["commands"][0]["version"] = json!(9);
    });
    // 9. Stored preview altered (preview.ok false / after hash changed).
    tamper("preview-after", &|p| {
        p["preview"]["change"]["after_sha256"] = json!("0".repeat(64));
    });
    // 10. Base hash in the preview differs from base_sha256.
    tamper("preview-before", &|p| {
        p["preview"]["change"]["before_sha256"] = json!("1".repeat(64));
    });

    // Restore the pristine store: the original proposal is still valid and accepts cleanly.
    write_file(&proposals_path(&ws.ws), &original);
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let out = store.accept(&id, None, "human:cli", &loop_cli(), &audit).expect("pristine proposal accepts");
    assert_eq!(out.proposal.state, ProposalState::Accepted);
    assert_ne!(before, plan_sha(&ws.plan));
}

#[test]
fn rename_failure_during_accept_keeps_plan_and_proposal_consistent() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-rename", 0);
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Hold the plan open with FILE_SHARE_READ only (1): exec-batch can read the plan and
        // write its temp output, but replacing the plan by rename fails with a sharing
        // violation - the race/failure path after the batch was produced.
        let held = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(1)
            .open(&ws.plan)
            .expect("hold plan");
        let err = store.accept(&id, None, "human:cli", &loop_cli(), &audit).unwrap_err();
        assert_eq!(err.code, codes::IO, "{err}");
        assert_eq!(before, plan_sha(&ws.plan), "failed rename must leave the plan byte-identical");
        assert_eq!(
            store.get(&id).unwrap().unwrap().state,
            ProposalState::Pending,
            "proposal must stay pending"
        );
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
            .rev()
            .find(|r| r["event"] == "proposal_accept_failed")
            .expect("rename failure audited");
        assert_eq!(failed["error"]["code"], "Io");
        assert_eq!(failed["proposal_id"], id.as_str());
        drop(held);
    }
    #[cfg(not(windows))]
    {
        eprintln!("rename-failure injection is Windows-specific (share-mode lock); covered by lock tests on this platform");
        assert_eq!(before, plan_sha(&ws.plan));
    }

    // Once the obstacle is gone the same pending proposal accepts normally.
    let out = store.accept(&id, None, "human:cli", &loop_cli(), &audit).expect("accept after failure cleared");
    assert_eq!(out.proposal.state, ProposalState::Accepted);
    assert_ne!(before, plan_sha(&ws.plan));
    assert!(report_text(&ws.plan).contains("lines=1"));
}

#[test]
fn concurrent_accepts_serialize_and_only_one_wins() {
    use std::sync::{Arc, Barrier};
    for round in 0..3 {
        let ws = temp_ws();
        let before = plan_sha(&ws.plan);
        let session = format!("s-race-{round}");
        let id = propose_one(&ws, &session, 0);
        let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
        let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
        let barrier = Arc::new(Barrier::new(2));
        let mut handles = Vec::new();
        for who in 0..2 {
            let store = store.clone();
            let audit = audit.clone();
            let barrier = barrier.clone();
            let id = id.clone();
            let cli = loop_cli();
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                store.accept(&id, None, &format!("human:thread-{who}"), &cli, &audit)
            }));
        }
        let results: Vec<_> = handles.into_iter().map(|h| h.join().expect("thread")).collect();
        let wins = results.iter().filter(|r| r.is_ok()).count();
        assert_eq!(wins, 1, "exactly one concurrent accept must win: {results:?}");
        let loser = results.iter().find(|r| r.is_err()).unwrap();
        let err = loser.as_ref().unwrap_err();
        assert!(
            matches!(err.code.as_str(), "ProposalState" | "ProposalBusy"),
            "loser must be refused typed: {err}"
        );
        // The plan was changed exactly once (one line added), never twice.
        let report = report_text(&ws.plan);
        assert!(report.contains("entities total=13 confirmed=13 proposed=0"), "round {round}: {report}");
        assert!(report.contains("lines=1"), "round {round}: {report}");
        assert_ne!(before, plan_sha(&ws.plan));
        let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
        let p = store.get(&id).unwrap().unwrap();
        assert_eq!(p.state, ProposalState::Accepted);
        let records = audit_records(&audit_path(&ws.ws));
        assert_eq!(
            records.iter().filter(|r| r["event"] == "proposal_accepted").count(),
            1,
            "exactly one acceptance audit record"
        );
        // Lock file is cleaned up after the race.
        assert!(!lock_path_for(&proposals_path(&ws.ws)).exists());
    }
}

#[test]
fn held_store_lock_refuses_add_accept_and_reject_typed() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-lock", 0);
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let lock = lock_path_for(&proposals_path(&ws.ws));
    assert!(!lock.exists());
    // Simulate another process (fresh lock file).
    write_file(&lock, "pid=999999 ts=fresh\n");

    let err = store.accept(&id, None, "human:cli", &loop_cli(), &audit).unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_BUSY, "{err}");
    assert!(err.message.contains("locked by another"), "{}", err.message);
    let err = store.reject(&id, "human:cli", None, &audit).unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_BUSY, "{err}");
    let err = store
        .add(Proposal {
            id: "p-s-lock-2".into(),
            agent_id: "drafter".into(),
            session: "s-lock".into(),
            seq: 2,
            created_at: "t".into(),
            actor: "agent:drafter".into(),
            actor_kind: "agent".into(),
            plan: ws.plan.display().to_string(),
            source: "tool".into(),
            script: None,
            commands: vec![proposed_line("curves", 0)],
            preview: json!({}),
            base_sha256: before.clone(),
            state: ProposalState::Pending,
            accepted: None,
            rejected: None,
        })
        .unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_BUSY, "{err}");
    assert_eq!(before, plan_sha(&ws.plan));
    assert_eq!(store.get(&id).unwrap().unwrap().state, ProposalState::Pending);
    assert!(lock.exists(), "a foreign fresh lock must not be removed by a refused caller");

    // Releasing the lock lets the operation proceed.
    fs::remove_file(&lock).unwrap();
    let out = store.accept(&id, None, "human:cli", &loop_cli(), &audit).expect("accept after lock released");
    assert_eq!(out.proposal.state, ProposalState::Accepted);
    assert!(!lock.exists(), "lock cleaned up after accept");
}

#[test]
fn audit_write_failure_after_commit_reports_acceptance_honestly() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-auditfail", 0);
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    // Open the audit log at a path that does not exist yet, then make that path a directory so
    // the final audit append fails after the plan and store were already committed.
    let bad_audit_path = ws.ws.join("audit-now-a-directory");
    let audit = AuditLog::open(&bad_audit_path).unwrap();
    fs::create_dir_all(&bad_audit_path).unwrap();
    let err = store.accept(&id, None, "human:cli", &loop_cli(), &audit).unwrap_err();
    assert_eq!(err.code, codes::IO, "{err}");
    assert!(err.message.contains("was accepted and the plan was updated"), "{}", err.message);
    assert!(err.message.contains("audit record could not be written"), "{}", err.message);
    // The acceptance stands; the error says so instead of pretending nothing happened.
    assert_ne!(before, plan_sha(&ws.plan));
    assert!(report_text(&ws.plan).contains("lines=1"));
    let reopened = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    assert_eq!(reopened.get(&id).unwrap().unwrap().state, ProposalState::Accepted);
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

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn rewrite_stored_proposal(ws: &TestWs, id: &str, mutate: impl FnOnce(&mut Value)) {
    let mut file: Value = read_json(&proposals_path(&ws.ws));
    let p = file["proposals"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["id"].as_str() == Some(id))
        .expect("proposal in store");
    mutate(p);
    write_json(&proposals_path(&ws.ws), &file);
}

fn make_junction(link: &std::path::Path, target: &std::path::Path) -> bool {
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
                return std::fs::symlink_metadata(link)
                    .map(|md| scarpa_agent::sensor::is_link_like(&md))
                    .unwrap_or(false);
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        // Unix equivalent of a directory junction: a directory symbolic link.
        std::os::unix::fs::symlink(target, link).is_ok()
            && std::fs::symlink_metadata(link)
                .map(|md| scarpa_agent::sensor::is_link_like(&md))
                .unwrap_or(false)
    }
}

#[test]
fn stale_lock_is_broken_but_fresh_legacy_lock_is_kept() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-lock-stale", 0);
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let lock = lock_path_for(&proposals_path(&ws.ws));

    // A fresh legacy lock file (no v1 header, fresh mtime) is treated as live: untouched + busy.
    write_file(&lock, "pid=999999 ts=fresh\n");
    press_lock_busy(&store, &id, &loop_cli(), &audit, &lock, "legacy fresh");
    assert_eq!(fs::read_to_string(&lock).unwrap(), "pid=999999 ts=fresh\n");
    fs::remove_file(&lock).unwrap();

    // A stale v1 lock (created_ms older than 120 s) is broken by the next accept.
    write_file(
        &lock,
        &format!("v1 pid=1 nonce=stale-old created_ms={}\n", now_ms().saturating_sub(130_000)),
    );
    let out = store.accept(&id, None, "human:cli", &loop_cli(), &audit).expect("stale lock broken");
    assert_eq!(out.proposal.state, ProposalState::Accepted);
    assert_ne!(before, plan_sha(&ws.plan));
    assert!(!lock.exists(), "accepted operation removes its own lock");
    let records = audit_records(&audit_path(&ws.ws));
    assert_eq!(records.iter().filter(|r| r["event"] == "proposal_accepted").count(), 1);
}

fn press_lock_busy(
    store: &ProposalStore,
    id: &str,
    cli: &LoopCli,
    audit: &AuditLog,
    lock: &std::path::Path,
    label: &str,
) {
    let err = store.accept(id, None, "human:cli", cli, audit).unwrap_err();
    assert_eq!(err.code, codes::PROPOSAL_BUSY, "{label}: {err}");
    assert!(lock.exists(), "{label}: a refused caller must keep the foreign lock");
    assert_eq!(store.get(id).unwrap().unwrap().state, ProposalState::Pending, "{label}");
}

#[test]
fn stored_plan_path_outside_the_store_workspace_is_refused_unless_plan_is_given() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-planpath", 0);
    let pristine = fs::read_to_string(proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();

    let outside = tempfile::tempdir().unwrap();
    let outside_plan = outside.path().join("elsewhere.scarpa");
    fs::copy(&ws.plan, &outside_plan).unwrap();
    let outside_before = plan_sha(&outside_plan);
    let outside_s = outside_plan.display().to_string();

    let cases: Vec<(&str, String, &str, &str)> = vec![
        ("outside workspace", outside_s.clone(), codes::PROPOSAL_INVALID, "outside the proposal store workspace"),
        ("relative path", "plan.scarpa".to_string(), codes::PROPOSAL_INVALID, "not an absolute path"),
        (
            "dotdot component",
            format!("{}/../plan.scarpa", ws.ws.display()),
            codes::PROPOSAL_INVALID,
            "contains '..'",
        ),
        ("workspace directory itself", ws.ws.display().to_string(), codes::PROPOSAL_INVALID, "names the workspace directory"),
        (
            "missing file inside workspace",
            ws.ws.join("missing.scarpa").display().to_string(),
            codes::IO,
            "cannot open plan",
        ),
    ];
    for (label, tampered_plan, expected_code, needle) in &cases {
        rewrite_stored_proposal(&ws, &id, |p| p["plan"] = json!(tampered_plan));
        let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
        let err = store
            .accept(&id, None, "human:cli", &loop_cli(), &audit)
            .unwrap_err();
        assert_eq!(err.code, *expected_code, "{label}: {err}");
        assert!(err.message.contains(needle), "{label}: expected `{needle}` in {}", err.message);
        assert_eq!(before, plan_sha(&ws.plan), "{label}: workspace plan untouched");
        assert_eq!(outside_before, plan_sha(&outside_plan), "{label}: outside plan untouched");
        let pending = ProposalStore::open(&proposals_path(&ws.ws)).unwrap().get(&id).unwrap().unwrap();
        assert_eq!(pending.state, ProposalState::Pending, "{label}");
        let records = audit_records(&audit_path(&ws.ws));
        let last = records.last().unwrap();
        assert_eq!(last["event"], "proposal_accept_failed", "{label}");
        assert_eq!(last["error"]["code"], *expected_code, "{label}");
    }

    // With the stored plan tampered to the outside file, an EXPLICIT --plan override still
    // works (human choice): it writes the override, never the workspace plan implicitly.
    write_file(&proposals_path(&ws.ws), &pristine);
    rewrite_stored_proposal(&ws, &id, |p| p["plan"] = json!(outside_s));
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let out = store
        .accept(&id, Some(&outside_plan), "human:cli", &loop_cli(), &audit)
        .expect("explicit plan override");
    assert_eq!(
        fs::canonicalize(&out.plan_path).unwrap(),
        fs::canonicalize(&outside_plan).unwrap(),
        "accepted override path resolves to the explicit --plan file"
    );
    assert_eq!(out.plan_path.file_name(), outside_plan.file_name());
    assert!(out.plan_path.is_absolute());
    assert_eq!(before, plan_sha(&ws.plan), "override writes only the override");
    assert_ne!(outside_before, plan_sha(&outside_plan));
    assert_eq!(out.proposal.state, ProposalState::Accepted);
}

#[test]
fn stored_plan_through_a_junction_inside_the_workspace_is_refused() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-planjunc", 0);
    let outside = tempfile::tempdir().unwrap();
    let outside_plan = outside.path().join("via-junction.scarpa");
    fs::copy(&ws.plan, &outside_plan).unwrap();
    let outside_before = plan_sha(&outside_plan);
    let junction = ws.ws.join("junc");
    if make_junction(&junction, outside.path()) {
        let via = junction.join("via-junction.scarpa");
        rewrite_stored_proposal(&ws, &id, |p| p["plan"] = json!(via.display().to_string()));
        let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
        let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
        let err = store
            .accept(&id, None, "human:cli", &loop_cli(), &audit)
            .unwrap_err();
        assert_eq!(err.code, codes::PROPOSAL_INVALID, "{err}");
        assert!(err.message.contains("proposal.plan"), "{}", err.message);
        assert!(
            err.message.contains("confined") || err.message.contains("junction") || err.message.contains("symbolic link"),
            "{}",
            err.message
        );
        assert_eq!(before, plan_sha(&ws.plan));
        assert_eq!(outside_before, plan_sha(&outside_plan), "outside plan must be untouched");
        let pending = ProposalStore::open(&proposals_path(&ws.ws)).unwrap().get(&id).unwrap().unwrap();
        assert_eq!(pending.state, ProposalState::Pending);
    } else {
        eprintln!("junctions unavailable on this host; stored-plan junction check skipped");
    }
}

#[test]
fn custom_store_directory_resolves_plan_inside_parent_workspace() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let id = propose_one(&ws, "s-customstore", 0);
    let custom_dir = ws.ws.join("state");
    fs::create_dir_all(&custom_dir).unwrap();
    let custom_store = custom_dir.join("props.json");
    fs::copy(proposals_path(&ws.ws), &custom_store).unwrap();
    let store = ProposalStore::open(&custom_store).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    // store_workspace(ws/state/props.json) == ws, and ws/plan.scarpa is a plain file inside it.
    let out = store
        .accept(&id, None, "human:cli", &loop_cli(), &audit)
        .expect("custom store under workspace accepts stored plan inside that workspace");
    assert_eq!(out.proposal.state, ProposalState::Accepted);
    assert_ne!(before, plan_sha(&ws.plan));
    assert!(report_text(&ws.plan).contains("lines=1"));
}

#[test]
fn concurrent_accept_from_separate_processes_writes_the_plan_exactly_once() {
    use std::process::{Command, Stdio};
    for round in 0..2 {
        let ws = temp_ws();
        let before = plan_sha(&ws.plan);
        let session = format!("s-proc-race-{round}");
        let id = propose_one(&ws, &session, 0);
        let loop_arg = loop_exe().display().to_string();
        let mut children = Vec::new();
        for _ in 0..5 {
            let child = Command::new(env!("CARGO_BIN_EXE_scarpa-agent"))
                .args([
                    "proposals",
                    "accept",
                    &id,
                    "--workspace",
                    &ws.ws.display().to_string(),
                    "--loop-exe",
                    &loop_arg,
                    "--approver",
                    "human:proc",
                ])
                .current_dir(&ws.ws)
                .env_remove("SCARPA_AGENTS_DIR")
                .env_remove("SCARPA_MOCK_SCENARIO")
                .env_remove("SCARPA_BUILTIN_AGENTS_DIR")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("spawn scarpa-agent accept");
            children.push(child);
        }
        let mut successes = 0;
        let mut failures = Vec::new();
        for child in children {
            let out = child.wait_with_output().expect("wait child");
            let code = out.status.code();
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            if code == Some(0) {
                successes += 1;
            } else {
                assert_eq!(code, Some(1), "round {round}: unexpected exit {code:?}; stderr: {stderr}");
                assert!(
                    stderr.contains("ProposalBusy") || stderr.contains("ProposalState"),
                    "round {round}: loser must be typed busy/state: {stderr}"
                );
                failures.push(stderr);
            }
        }
        assert_eq!(successes, 1, "round {round}: exactly one process wins; failures: {failures:?}");
        assert_eq!(failures.len(), 4);
        let report = report_text(&ws.plan);
        assert!(report.contains("entities total=13 confirmed=13 proposed=0"), "round {round}: {report}");
        assert!(report.contains("lines=1"), "round {round}: {report}");
        assert_ne!(before, plan_sha(&ws.plan));
        let records = audit_records(&audit_path(&ws.ws));
        let accepted_count = records.iter().filter(|r| r["event"] == "proposal_accepted").count();
        assert_eq!(accepted_count, 1, "round {round}: exactly one acceptance audit record");
        let acc = records.iter().find(|r| r["event"] == "proposal_accepted").unwrap();
        assert_eq!(acc["approver"], "human:proc");
        let proj: Value = read_json(&proposals_path(&ws.ws));
        assert_eq!(proj["proposals"][0]["state"], "accepted");
        assert!(!lock_path_for(&proposals_path(&ws.ws)).exists(), "round {round}: lock cleaned up");
    }
}
