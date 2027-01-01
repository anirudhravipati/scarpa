//! Independent property loops for the agent SDK: JSON round-trips of proposal/audit records,
//! arbitrary JSON/spec and glob fuzzing, pure permission predicates, read:false context
//! leakage, sandbox source fuzzing, and a seeded proposal state-machine loop.

mod common;

use common::*;
use proptest::prelude::*;
use scarpa_agent::audit::{AuditRecord, AUDIT_SCHEMA};
use scarpa_agent::codemode::run_script;
use scarpa_agent::context::{build_context, render_context_bounded, SessionContext, MAX_CONTEXT_BYTES};
use scarpa_agent::error::codes;
use scarpa_agent::glob::{pattern_matches, validate_pattern};
use scarpa_agent::proposals::{
    Acceptance, Proposal, ProposalState, ProposalStore, ProposedCommand, Rejection,
    PROPOSALS_SCHEMA,
};
use scarpa_agent::spec::{is_destructive_name, AgentSpec, CommitMode, Permissions, DESTRUCTIVE_COMMANDS};
use serde_json::{json, Map, Value};
use std::fs;
use std::time::Duration;

fn small_json() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(|n| json!(n)),
        "[ -~]{0,16}".prop_map(Value::String),
        prop::collection::vec(any::<bool>(), 0..3)
            .prop_map(|v| Value::Array(v.into_iter().map(Value::Bool).collect())),
        prop::collection::vec(("[a-z]{1,3}", "[ -~]{0,8}"), 0..3).prop_map(|pairs| {
            let mut m = Map::new();
            for (k, v) in pairs {
                m.insert(k, Value::String(v));
            }
            Value::Object(m)
        }),
    ]
}

fn small_json_any() -> impl Strategy<Value = Value> {
    small_json()
}

fn arb_proposal() -> impl Strategy<Value = Proposal> {
    let g1 = (
        "[a-z0-9-]{1,12}",
        "[a-z0-9-]{1,10}",
        "[a-z0-9-]{1,10}",
        0u64..1000,
        "[0-9T:Z-]{10,20}",
        "[a-z:0-9-]{1,20}",
    );
    let g2 = (
        0usize..2,
        "[ -~]{0,30}",
        "[a-z]{1,8}",
        prop::option::of("[ -~]{0,20}"),
        prop::collection::vec(("[a-z.]{1,20}", any::<u32>(), small_json()), 0..4),
        small_json_any(),
    );
    let g3 = (
        "[0-9a-f]{64}",
        0usize..3,
        prop::option::of("[a-z:]{1,12}"),
        any::<bool>(),
        any::<bool>(),
        "[0-9a-f]{64}",
    );
    let g4 = (
        prop::collection::vec("[a-z0-9-]{1,6}", 0..4),
        "[A-Z0-9 /]{0,30}",
        small_json_any(),
        prop::option::of("[ -~]{0,20}"),
    );
    (g1, g2, g3, g4).prop_map(|(a, b, c, d)| {
        let (id, agent_id, session, seq, created_at, actor) = a;
        let (actor_kind_idx, plan, source, script, command_specs, preview) = b;
        let (base_sha, state_idx, approver, has_accept, has_reject, accepted_sha) = c;
        let (affected, register, accept_result, reason) = d;
        let commands: Vec<ProposedCommand> = command_specs
            .into_iter()
            .map(|(name, version, args)| ProposedCommand { name, version, args })
            .collect();
        let state = [ProposalState::Pending, ProposalState::Accepted, ProposalState::Rejected][state_idx];
        let accepted = if has_accept {
            Some(Acceptance {
                approver: approver.clone().unwrap_or_else(|| "human:cli".into()),
                accepted_at: "2027-01-01T00:00:00Z".into(),
                before_sha256: base_sha.clone(),
                after_sha256: accepted_sha.clone(),
                affected_ids: affected.clone(),
                register: register.clone(),
                result: accept_result.clone(),
            })
        } else {
            None
        };
        let rejected = if has_reject {
            Some(Rejection {
                rejected_at: "2027-01-01T00:00:00Z".into(),
                approver: approver.unwrap_or_else(|| "human:cli".into()),
                reason: reason.clone(),
            })
        } else {
            None
        };
        let actor_kind = if actor_kind_idx == 0 { "agent" } else { "script" };
        Proposal {
            id,
            agent_id,
            session,
            seq,
            created_at,
            actor,
            actor_kind: actor_kind.to_string(),
            plan,
            source,
            script,
            commands,
            preview,
            base_sha256: base_sha,
            state,
            accepted,
            rejected,
        }
    })
}

fn arb_audit_record() -> impl Strategy<Value = AuditRecord> {
    let g1 = (
        "[a-z./0-9]{1,20}",
        "[0-9T:Z-]{10,20}",
        "[a-z0-9-]{1,10}",
        0u64..100_000,
    );
    let g2 = (
        "[a-z:0-9-]{1,20}",
        "[a-z_]{1,20}",
        "[a-z._-]{0,20}",
        small_json_any(),
    );
    let non_null = || small_json().prop_filter("Option<Value> Some(null) is not round-trippable as Some", |v| !v.is_null());
    let g3 = (
        prop::option::of(non_null()),
        prop::option::of("p-[a-z0-9-]{1,14}"),
        prop::option::of("[a-z]#[0-9]{1,4}"),
        prop::option::of(any::<bool>()),
    );
    let g4 = (
        prop::option::of(("[A-Za-z]{1,20}", "[ -~]{0,30}")),
        prop::option::of(non_null()),
        prop::option::of("[a-z:]{1,12}"),
    );
    (g1, g2, g3, g4).prop_map(|(a, b, c, d)| {
        let (schema, ts, session, seq) = a;
        let (actor, event, tool, args) = b;
        let (preview, proposal_id, script, ok) = c;
        let (error, detail, approver) = d;
        let error = error.map(|(code, message)| scarpa_agent::AgentError { code, message });
        AuditRecord {
            schema,
            ts,
            session,
            seq,
            actor,
            event,
            tool,
            args,
            preview,
            proposal_id,
            script,
            ok,
            error,
            detail,
            approver,
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn proposal_records_roundtrip_json_losslessly(p in arb_proposal()) {
        let text = serde_json::to_string(&p).expect("serialize proposal");
        let back: Proposal = serde_json::from_str(&text).expect("deserialize proposal");
        prop_assert_eq!(&back, &p);
        let summary = p.summary();
        let summary_roundtrip: scarpa_agent::proposals::ProposalSummary =
            serde_json::from_str(&serde_json::to_string(&summary).unwrap()).unwrap();
        prop_assert_eq!(summary_roundtrip, summary);
        if p.accepted.is_none() {
            prop_assert!(!text.contains("\"accepted\":"));
        }
        if p.rejected.is_none() {
            prop_assert!(!text.contains("\"rejected\":"));
        }
        if p.script.is_none() {
            prop_assert!(!text.contains("\"script\":"), "None script must be omitted as a key: {text}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn audit_records_roundtrip_json_losslessly(r in arb_audit_record()) {
        let text = serde_json::to_string(&r).expect("serialize audit record");
        prop_assert!(!text.contains('\n'), "a JSONL record must be one line");
        let back: AuditRecord = serde_json::from_str(&text).expect("deserialize audit record");
        prop_assert_eq!(&back, &r);
        if r.preview.is_none() {
            prop_assert!(!text.contains("\"preview\":"));
        }
        if r.error.is_none() {
            prop_assert!(!text.contains("\"error\":"));
        }
        if r.proposal_id.is_none() {
            prop_assert!(!text.contains("\"proposal_id\":"));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    #[test]
    fn arbitrary_json_values_never_panic_spec_validation_and_refuse_typed(
        value in small_json_any(),
    ) {
        match AgentSpec::from_value(&value) {
            Ok(spec) => {
                // Extremely unlikely from random values, but if accepted it must obey invariants.
                if spec.permissions.commit == CommitMode::Auto {
                    prop_assert!(!spec.permissions.commit_command_allow.is_empty());
                } else {
                    prop_assert!(spec.permissions.commit_command_allow.is_empty());
                }
                prop_assert!(spec.permissions.preview == false || spec.permissions.read);
            }
            Err(e) => {
                prop_assert_eq!(e.code, codes::INVALID_SPEC);
                prop_assert!(!e.message.is_empty());
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    #[test]
    fn arbitrary_json_objects_never_panic_spec_validation_and_refuse_typed(
        pairs in prop::collection::vec(("[a-zA-Z_]{1,10}", small_json()), 0..6),
    ) {
        let mut obj = Map::new();
        for (k, v) in pairs {
            obj.insert(k, v);
        }
        let value = Value::Object(obj);
        match AgentSpec::from_value(&value) {
            Ok(_) => {}
            Err(e) => prop_assert_eq!(e.code, codes::INVALID_SPEC),
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn validated_globs_match_reference_and_parse_agrees_with_validation(
        pat in prop::collection::vec(
            prop::sample::select(vec!['a', 'b', '.', '*', '-', '_', '1', ' ', '\t', '\n', 'é', '/', ':']),
            0..10,
        ).prop_map(|v| v.into_iter().collect::<String>()),
        name in "[a-z0-9._-]{0,10}",
    ) {
        let ok = validate_pattern(&pat).is_ok();
        // Spec parsing accepts exactly the validated patterns (for commands list).
        let mut v = base_spec("glob-prop");
        v["tools"]["commands"] = json!([pat]);
        let spec_res = AgentSpec::from_value(&v);
        prop_assert_eq!(spec_res.is_ok(), ok, "pattern {:?}", pat);
        if ok {
            if pat == "*" {
                prop_assert!(pattern_matches(&pat, &name));
            } else if let Some(prefix) = pat.strip_suffix('*') {
                prop_assert_eq!(pat.matches('*').count(), 1);
                prop_assert!(!prefix.is_empty());
                prop_assert!(!prefix.starts_with('.'));
                prop_assert!(!prefix.contains(".."));
                prop_assert!(prefix.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')));
                prop_assert_eq!(pattern_matches(&pat, &name), name.starts_with(prefix));
            } else {
                // Exact command name: no star, token-like alphabet, no edge dots, no "..".
                prop_assert!(!pat.contains('*'));
                prop_assert!(!pat.starts_with('.'));
                prop_assert!(!pat.ends_with('.'));
                prop_assert!(!pat.contains(".."));
                prop_assert!(pat.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')));
                prop_assert_eq!(pattern_matches(&pat, &name), pat == name);
            }
        } else {
            let err = spec_res.err().unwrap();
            prop_assert_eq!(err.code, codes::INVALID_SPEC);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn auto_allows_exact_non_destructive_membership_only(
        allowlist in prop::collection::vec("[a-z][a-z0-9.]{0,12}", 0..5),
        cmd in "[a-z][a-z0-9.]{0,12}",
        mode_idx in 0usize..3,
    ) {
        let mode = [CommitMode::Never, CommitMode::Confirm, CommitMode::Auto][mode_idx % 3];
        let perms = Permissions::for_standalone_script(mode, allowlist.clone());
        let expected = mode == CommitMode::Auto
            && allowlist.iter().any(|a| a == &cmd)
            && !is_destructive_name(&cmd);
        prop_assert_eq!(perms.auto_allows(&cmd), expected);
        if is_destructive_name(&cmd) {
            prop_assert!(!perms.auto_allows(&cmd));
        }
        if mode != CommitMode::Auto {
            prop_assert!(!perms.auto_allows(&cmd));
        }
        for d in DESTRUCTIVE_COMMANDS {
            let p = Permissions::for_standalone_script(CommitMode::Auto, vec![d.to_string()]);
            prop_assert!(!p.auto_allows(d));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    #[test]
    fn read_false_context_never_contains_plan_or_report_markers_and_is_bounded(
        a in "[A-Z]{5}",
        b in "[A-Z]{5}",
        c in "[A-Z]{5}",
        d in "[A-Z]{5}",
        e in "[A-Z]{5}",
        f in "[A-Z]{5}",
        conv_len in 0usize..2000,
        prop_n in 0usize..7,
    ) {
        let mut v = base_spec("ctx-prop-blind");
        v["permissions"] = json!({"read": false, "preview": false, "commit": "never"});
        v["tools"]["commands"] = json!([]);
        v["tools"]["queries"] = json!(["commands"]);
        v["tools"]["sensors"] = json!([]);
        v["tools"]["code_mode"] = json!(false);
        v["context"] = json!({"selection": true, "active_space": true, "report": true, "nearby": true, "conventions": true});
        let spec = AgentSpec::from_value(&v).expect("blind spec parses");

        let plan_marker = format!("PLANMARK-{a}");
        let report_marker = format!("REPORTMARK-{b}");
        let notes_marker = format!("NOTESMARK-{d}");
        let sel_marker = format!("SELMARK-{e}");
        let space_marker = format!("SPACEMARK-{f}");
        let conv_marker = format!("CONVMARK-{c}");
        let plan = json!({
            "schema": "scarpa.plan/1",
            "name": plan_marker,
            "layers": [{"name": format!("{a}-layer")}],
            "entities": [{"id": sel_marker, "kind": "line", "layer": "l", "state": "confirmed"}],
            "sheets": [{"id": space_marker, "entities": []}]
        });
        let report = format!("plan {report_marker}\nregister FACTS 1 / DERIVED 2\n");
        let ctx = SessionContext {
            selection: vec![sel_marker.clone()],
            active_space: Some(space_marker.clone()),
            conventions: Some(format!("{conv_marker} {}", "c ".repeat(conv_len / 2))),
            notes: Some(notes_marker.clone()),
        };
        let recent: Vec<scarpa_agent::proposals::ProposalSummary> = (0..prop_n)
            .map(|i| scarpa_agent::proposals::ProposalSummary {
                id: format!("p-s-{i}"),
                agent_id: "a".into(),
                session: "s".into(),
                seq: i as u64 + 1,
                state: ProposalState::Pending,
                actor: "agent:a".into(),
                created_at: "t".into(),
                command_count: 1,
                commands: vec![format!("cmd-{a}")],
                affected_ids: vec![sel_marker.clone()],
                register: format!("register-{b}"),
                base_sha256: "x".into(),
                source: "tool".into(),
            })
            .collect();
        let value = build_context(&spec, &plan, Some(&report), &ctx, &recent);
        let text = render_context_bounded(&value, MAX_CONTEXT_BYTES);
        prop_assert!(text.len() <= MAX_CONTEXT_BYTES);
        let parsed: Value = serde_json::from_str(&text).expect("valid JSON");
        for forbidden in [&plan_marker, &report_marker, &notes_marker, &sel_marker, &space_marker] {
            prop_assert!(!text.contains(forbidden.as_str()), "leaked {} in {}", forbidden, text);
        }
        prop_assert!(!text.contains("FACTS 1"));
        for key in ["plan", "report", "selection", "active_space", "nearby", "recent_proposals"] {
            prop_assert!(parsed.get(key).is_none(), "forbidden key {key}");
        }
        prop_assert_eq!(parsed["read_permission"].clone(), json!(false));
        for key in parsed.as_object().unwrap().keys() {
            prop_assert!(
                matches!(key.as_str(), "read_permission" | "note" | "conventions" | "project_notes"),
                "unexpected key {key} in blind context"
            );
        }
        prop_assert_eq!(parsed["conventions"]["text"].as_str().unwrap().starts_with(&conv_marker), true);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]
    #[test]
    fn code_mode_random_sources_never_panic_and_never_write_the_plan(
        tokens in prop::collection::vec(
            prop::sample::select(vec![
                "1", "+", "let", "x", "=", ";", "print(\"a\")", "while", "true", "for", "i",
                "in", "0..3", "{", "}", "(", ")", "sleep", "eval", "\"x\"", "#", "if", "throw",
                "commit(\"drawing.line.create\", #{ layer: \"curves\", a_um: [0,0], b_um: [1,0] })",
                "import \"std\"", "let s = \"\"", "s += \"é\"", "x[0]", "x.foo()", "1.5", "null",
            ]),
            0..12,
        ),
    ) {
        let src = tokens.join("\n");
        let ws = temp_ws();
        let before = plan_sha(&ws.plan);
        let mut perms = standalone_permissions(CommitMode::Confirm, &[]);
        perms.max_script_ops = 5_000;
        perms.timeout_ms = 1_000;
        let ctx = standalone_ctx(&ws.ws, &ws.plan, "fuzz", perms, "s-fuzz");
        let out = run_script(&ctx, &src, "fuzz");
        prop_assert_eq!(before.clone(), plan_sha(&ws.plan), "confirm-mode script changed the plan for {:?}", src);
        prop_assert!(out.script_id.starts_with("fuzz#"));
        if let Some(err) = &out.error {
            prop_assert!(!err.code.is_empty());
            prop_assert!(!err.message.is_empty());
            prop_assert!(
                matches!(err.code.as_str(), "ScriptError" | "BudgetExceeded" | "Timeout" | "Cancelled"),
                "unexpected error code {} for {:?}: {}",
                err.code, src, err.message
            );
        }
        let audit = audit_path(&ws.ws);
        if audit.exists() {
            for line in fs::read_to_string(&audit).unwrap().lines().filter(|l| !l.trim().is_empty()) {
                let rec: Value = serde_json::from_str(line).expect("audit line is JSON");
                prop_assert_eq!(rec["schema"].clone(), json!(AUDIT_SCHEMA));
            }
        }
    }
}

/// Seeded deterministic state-machine loop over the real proposal store + Blood authority.
#[test]
fn seeded_proposal_state_machine_loop_preserves_invariants() {
    // Deterministic 64-bit LCG (fixed seed, no wall clock / external randomness).
    let mut seed: u64 = 0x5CA2_A10F_1234_5678;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };

    let ws = temp_ws();
    let spec_v = {
        let mut v = base_spec("state-machine");
        v["tools"]["commands"] = json!(["drawing.*"]);
        v["permissions"]["max_commands_per_run"] = json!(100);
        v
    };
    let spec = {
        let cat = catalog();
        let s = AgentSpec::from_value(&spec_v).unwrap();
        s.validate_against(&cat).unwrap();
        s
    };
    let pp = proposals_path(&ws.ws);
    let ap = audit_path(&ws.ws);
    let loop_cli = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), Duration::from_secs(30), None);

    let mut created: Vec<(String, ProposalState)> = Vec::new();
    let mut plan_now = plan_sha(&ws.plan);
    let mut accepted_ever = 0usize;
    let mut stale_copy_written = false;

    for step in 0..16usize {
        let op = next() % 7;
        match op {
            0 => {
                // Propose a fresh line on the current plan.
                let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-sm-loop");
                let tool = scarpa_agent::tools::build_tool_surface(&spec, &catalog())
                    .unwrap()
                    .into_iter()
                    .find(|t| t.name == "drawing_line_create")
                    .unwrap();
                let y = (step as i64) * 1000 + 1;
                let out = ctx.execute_tool(
                    &tool,
                    &json!({"layer": "curves", "a_um": [0, y], "b_um": [10000, y], "mode": "commit"}),
                );
                assert!(out.ok, "step {step} propose failed: {:?}", out.error);
                let p = out.proposal.expect("proposal");
                assert_eq!(p.state, ProposalState::Pending);
                assert_eq!(p.base_sha256, plan_now);
                assert_eq!(p.id, ProposalStore::proposal_id("s-sm-loop", (created.len() + 1) as u64));
                assert_eq!(plan_sha(&ws.plan), plan_now, "step {step} proposal must not write");
                created.push((p.id, ProposalState::Pending));
            }
            1 => {
                // Accept a pending proposal (or hit unknown id when none pending).
                let pending: Vec<usize> = created
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, s))| *s == ProposalState::Pending)
                    .map(|(i, _)| i)
                    .collect();
                if let Some(&idx) = pending.get(next() % pending.len().max(1)) {
                    let id = created[idx].0.clone();
                    let store = ProposalStore::open(&pp).unwrap();
                    let audit = scarpa_agent::audit::AuditLog::open(&ap).unwrap();
                    let out = store.accept(&id, None, "human:machine", &loop_cli, &audit);
                    match out {
                        Ok(o) => {
                            assert_eq!(o.proposal.state, ProposalState::Accepted);
                            assert_eq!(o.after_sha256, plan_sha(&ws.plan));
                            assert_ne!(plan_now, o.after_sha256, "step {step}: accept must change plan");
                            created[idx].1 = ProposalState::Accepted;
                            accepted_ever += 1;
                            plan_now = o.after_sha256;
                        }
                        Err(e) => {
                            // A previously accepted proposal made other pending ones stale.
                            assert_eq!(e.code, codes::STALE_BASE, "step {step}: {e}");
                            assert_eq!(plan_sha(&ws.plan), plan_now);
                        }
                    }
                } else {
                    let store = ProposalStore::open(&pp).unwrap();
                    let audit = scarpa_agent::audit::AuditLog::open(&ap).unwrap();
                    let err = store
                        .accept("p-s-sm-loop-999999", None, "human:machine", &loop_cli, &audit)
                        .unwrap_err();
                    assert_eq!(err.code, codes::PROPOSAL_NOT_FOUND);
                }
            }
            2 => {
                // Reject a pending proposal (or unknown).
                let pending: Vec<usize> = created
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, s))| *s == ProposalState::Pending)
                    .map(|(i, _)| i)
                    .collect();
                if let Some(&idx) = pending.get(next() % pending.len().max(1)) {
                    let id = created[idx].0.clone();
                    let before_plan = plan_sha(&ws.plan);
                    let store = ProposalStore::open(&pp).unwrap();
                    let audit = scarpa_agent::audit::AuditLog::open(&ap).unwrap();
                    let p = store.reject(&id, "human:machine", Some("loop"), &audit).unwrap();
                    assert_eq!(p.state, ProposalState::Rejected);
                    assert_eq!(plan_sha(&ws.plan), before_plan);
                    created[idx].1 = ProposalState::Rejected;
                } else {
                    let store = ProposalStore::open(&pp).unwrap();
                    let audit = scarpa_agent::audit::AuditLog::open(&ap).unwrap();
                    let err = store
                        .reject("p-s-sm-loop-999998", "human:machine", None, &audit)
                        .unwrap_err();
                    assert_eq!(err.code, codes::PROPOSAL_NOT_FOUND);
                }
            }
            3 => {
                // Duplicate accept of a terminal proposal is refused without changing the plan.
                let terminal: Vec<String> = created
                    .iter()
                    .filter(|(_, s)| *s != ProposalState::Pending)
                    .map(|(id, _)| id.clone())
                    .collect();
                if let Some(id) = terminal.get(next() % terminal.len().max(1)) {
                    let before = plan_sha(&ws.plan);
                    let store = ProposalStore::open(&pp).unwrap();
                    let audit = scarpa_agent::audit::AuditLog::open(&ap).unwrap();
                    let err = store
                        .accept(id, None, "human:machine", &loop_cli, &audit)
                        .unwrap_err();
                    assert_eq!(err.code, codes::PROPOSAL_STATE, "step {step}: {err}");
                    assert_eq!(plan_sha(&ws.plan), before);
                }
            }
            4 => {
                // Accept against a stale plan copy: refused StaleBase, real plan untouched.
                if !stale_copy_written {
                    fs::write(ws.ws.join("stale-copy.scarpa"), b"not the base plan").unwrap();
                    stale_copy_written = true;
                }
                let pending: Vec<String> = created
                    .iter()
                    .filter(|(_, s)| *s == ProposalState::Pending)
                    .map(|(id, _)| id.clone())
                    .collect();
                if let Some(id) = pending.get(next() % pending.len().max(1)) {
                    let before = plan_sha(&ws.plan);
                    let stale_plan = fs::canonicalize(ws.ws.join("stale-copy.scarpa")).unwrap();
                    let store = ProposalStore::open(&pp).unwrap();
                    let audit = scarpa_agent::audit::AuditLog::open(&ap).unwrap();
                    let err = store
                        .accept(id, Some(&stale_plan), "human:machine", &loop_cli, &audit)
                        .unwrap_err();
                    assert_eq!(err.code, codes::STALE_BASE, "step {step}: {err}");
                    assert_eq!(plan_sha(&ws.plan), before);
                    assert_eq!(fs::read(ws.ws.join("stale-copy.scarpa")).unwrap(), b"not the base plan");
                    let p = ProposalStore::open(&pp).unwrap().get(id).unwrap().unwrap();
                    assert_eq!(p.state, ProposalState::Pending);
                }
            }
            5 => {
                // Duplicate reject of a terminal proposal refused.
                let terminal: Vec<String> = created
                    .iter()
                    .filter(|(_, s)| *s != ProposalState::Pending)
                    .map(|(id, _)| id.clone())
                    .collect();
                if let Some(id) = terminal.get(next() % terminal.len().max(1)) {
                    let before = plan_sha(&ws.plan);
                    let store = ProposalStore::open(&pp).unwrap();
                    let audit = scarpa_agent::audit::AuditLog::open(&ap).unwrap();
                    let err = store.reject(id, "human:machine", None, &audit).unwrap_err();
                    assert_eq!(err.code, codes::PROPOSAL_STATE);
                    assert_eq!(plan_sha(&ws.plan), before);
                }
            }
            _ => {
                // Unknown id operations are typed and change nothing.
                let before = plan_sha(&ws.plan);
                let store = ProposalStore::open(&pp).unwrap();
                let audit = scarpa_agent::audit::AuditLog::open(&ap).unwrap();
                let err = store
                    .accept(&format!("p-unknown-{step}"), None, "human:machine", &loop_cli, &audit)
                    .unwrap_err();
                assert_eq!(err.code, codes::PROPOSAL_NOT_FOUND);
                let err = store
                    .reject(&format!("p-unknown-{step}"), "human:machine", None, &audit)
                    .unwrap_err();
                assert_eq!(err.code, codes::PROPOSAL_NOT_FOUND);
                assert_eq!(plan_sha(&ws.plan), before);
            }
        }

        // ---- invariants after every step ------------------------------------------------
        assert_eq!(plan_sha(&ws.plan), plan_now, "step {step}: plan hash drifted");
        if let Ok(time) = fs::metadata(&ws.plan).and_then(|m| m.modified()) {
            let _ = time; // plan exists and is readable
        }
        if pp.exists() {
            let file: Value = serde_json::from_str(&fs::read_to_string(&pp).unwrap()).unwrap();
            assert_eq!(file["schema"], PROPOSALS_SCHEMA);
            let store = ProposalStore::open(&pp).unwrap();
            let list = store.list().unwrap();
            assert_eq!(list.len(), created.len(), "step {step}");
            for (id, expected_state) in &created {
                let got = list.iter().find(|p| &p.id == id).expect("proposal kept");
                assert_eq!(got.state, *expected_state, "step {step}: state of {id}");
                assert_eq!(got.session, "s-sm-loop");
                assert_eq!(got.actor, "agent:state-machine");
                if got.state == ProposalState::Accepted {
                    let acc = got.accepted.as_ref().expect("acceptance");
                    assert_eq!(acc.approver, "human:machine");
                    assert_eq!(acc.after_sha256.len(), 64);
                    assert_eq!(acc.before_sha256.len(), 64);
                }
            }
            assert_eq!(store.peek_next_seq().unwrap(), created.len() as u64 + 1);
        } else {
            assert!(created.is_empty());
        }
        if ap.exists() {
            let mut last_seq = 0u64;
            for line in fs::read_to_string(&ap).unwrap().lines().filter(|l| !l.trim().is_empty()) {
                let rec: Value = serde_json::from_str(line).expect("audit line JSON");
                assert_eq!(rec["schema"], AUDIT_SCHEMA);
                let seq = rec["seq"].as_u64().unwrap();
                assert!(seq > last_seq, "step {step}: audit seq not increasing");
                last_seq = seq;
            }
        }
        assert!(
            accepted_ever <= created.len(),
            "accepted count cannot exceed created proposals"
        );
    }
    assert!(!created.is_empty(), "seeded loop should have proposed something");
    // Every accepted proposal changed the plan; rejections never did (invariant by construction).
    let _ = ws;
}
