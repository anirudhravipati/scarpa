//! Code mode (sandboxed Rhai): zero-side-effect previews, proposal batching, policy gates,
//! sandbox limits (operation/time/cancel/recursion/no OS APIs), JSON helpers, determinism.

mod common;

use common::*;
use scarpa_agent::codemode::{run_script, MAX_SCRIPT_OUTPUT_BYTES};
use scarpa_agent::error::codes;
use scarpa_agent::loop_cli::LoopCli;
use scarpa_agent::proposals::ProposalStore;
use scarpa_agent::spec::CommitMode;
use serde_json::{json, Value};
use std::fs;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

#[test]
fn preview_is_zero_side_effects_and_audited_with_script_id() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "probe",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-prev",
    );
    let src = r#"
        let a = preview("drawing.line.create", #{ layer: "curves", a_um: [0, 0], b_um: [5000, 0] });
        let b = preview("drawing.line.create", "{\"layer\":\"curves\",\"a_um\":[0,0],\"b_um\":[5000,0]}");
        let bad = preview("drawing.erase", #{ id: "e999" });
        #{ a_ok: a.ok, a_id: a.change.affected_ids[0], same: a.change.affected_ids[0] == b.change.affected_ids[0],
           bad_ok: bad.ok, bad_code: bad.error.code, bad_msg: bad.error.message, side_effects: a.side_effects }
    "#;
    let out = run_script(&ctx, src, "probe");
    assert!(out.ok, "{:?}", out.error);
    assert!(out.proposal.is_none());
    assert!(out.committed.is_empty());
    assert_eq!(before, plan_sha(&ws.plan), "preview must not change the plan");
    let v = out.value.clone().unwrap();
    assert_eq!(v["a_ok"], true);
    assert_eq!(v["a_id"], "e13");
    assert_eq!(v["same"], true);
    assert_eq!(v["side_effects"], "none");
    assert_eq!(v["bad_ok"], false);
    assert_eq!(v["bad_code"], "LoopFailed");
    assert!(v["bad_msg"].as_str().unwrap().contains("e999"), "{v}");
    assert_eq!(out.operations >= 1, true);

    // Nothing committed: store and plan untouched.
    assert!(ProposalStore::open(&proposals_path(&ws.ws)).unwrap().list().unwrap().is_empty());
    let records = audit_records(&audit_path(&ws.ws));
    assert_eq!(records[0]["event"], "script_start");
    assert_eq!(records.last().unwrap()["event"], "script_end");
    let script_id = records[0]["script"].as_str().unwrap().to_string();
    assert!(script_id.starts_with("probe#"));
    assert!(records.iter().all(|r| r["script"] == script_id.as_str()));
    assert!(records.iter().all(|r| r["actor"] == "script:probe"));
    let previews: Vec<&Value> = records.iter().filter(|r| r["event"] == "script_preview").collect();
    assert_eq!(previews.len(), 3, "every preview call is audited, cache hits included");
    assert_eq!(previews[0]["tool"], "drawing.line.create");
    assert_eq!(previews[0]["ok"], true);
    assert_eq!(previews[2]["ok"], false);
    assert_eq!(previews[2]["error"]["code"], "LoopFailed");
}

#[test]
fn confirm_mode_loop_queues_fifty_lines_as_one_proposal_and_never_writes() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let perms = standalone_permissions(CommitMode::Confirm, &[]);
    let ctx = standalone_ctx(&ws.ws, &ws.plan, "lines50", perms, "s-lines");
    let src = r#"
        let queued = 0;
        let skipped = 0;
        let pid = "";
        for i in 0..50 {
            let args = #{ layer: "curves", a_um: [0, i * 1000], b_um: [20000, i * 1000] };
            let p = preview("drawing.line.create", args);
            if p.ok {
                let r = commit("drawing.line.create", args);
                if r.ok { queued += 1; pid = r.proposal_id; } else { skipped += 1; }
            } else { skipped += 1; }
        }
        #{ queued: queued, skipped: skipped, pid: pid }
    "#;
    let out = run_script(&ctx, src, "lines50");
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(out.value.clone().unwrap()["queued"], 50);
    assert_eq!(out.value.clone().unwrap()["skipped"], 0);
    assert_eq!(out.value.clone().unwrap()["pid"], "p-s-lines-1");
    assert_eq!(before, plan_sha(&ws.plan), "confirm mode script must never write the plan");

    let p = out.proposal.expect("one proposal for the whole script");
    assert_eq!(p.id, "p-s-lines-1");
    assert_eq!(p.seq, 1);
    assert_eq!(p.session, "s-lines");
    assert_eq!(p.actor, "script:lines50");
    assert_eq!(p.agent_id, "lines50");
    assert_eq!(p.actor_kind, "script");
    assert_eq!(p.source, "script");
    assert!(p.script.is_some());
    assert_eq!(p.base_sha256, before);
    assert_eq!(p.commands.len(), 50);
    assert_eq!(p.state, scarpa_agent::ProposalState::Pending);
    let affected: Vec<&str> = p.preview["affected_ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(affected.len(), 50);
    assert_eq!(affected[0], "e13");
    assert_eq!(affected[49], "e62");
    assert_eq!(p.preview["result"]["results"].as_array().unwrap().len(), 50);
    let register = p.preview["register"].as_str().unwrap();
    assert!(register.starts_with("FACTS 0 / DERIVED "), "{register}");
    assert!(register.contains("PROPOSED 0"), "{register}");

    // Exactly one pending proposal in the store; counters reflect queued commands.
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    assert_eq!(store.list().unwrap().len(), 1);
    assert_eq!(ctx.counters_snapshot().commands, 50);
    assert_eq!(ctx.counters_snapshot().auto_committed, 0);
    assert_eq!(ctx.counters_snapshot().proposals, vec!["p-s-lines-1"]);

    // Audit: every preview/commit carries the script id and proposal id.
    let records = audit_records(&audit_path(&ws.ws));
    let script_id = records[0]["script"].as_str().unwrap().to_string();
    assert!(records.iter().all(|r| r["script"] == script_id.as_str()));
    let commits: Vec<&Value> = records.iter().filter(|r| r["event"] == "script_commit").collect();
    assert_eq!(commits.len(), 50);
    assert!(commits.iter().all(|r| r["proposal_id"] == "p-s-lines-1" && r["ok"] == true && r["actor"] == "script:lines50"));
    let previews: Vec<&Value> = records.iter().filter(|r| r["event"] == "script_preview").collect();
    // 50 explicit preview() calls + 50 per-commit previews (cache hits are still audited) + 1 final batch preview.
    assert_eq!(previews.len(), 101);
    let proposals_audit: Vec<&Value> = records.iter().filter(|r| r["event"] == "proposal").collect();
    assert_eq!(proposals_audit.len(), 1);
    assert_eq!(proposals_audit[0]["proposal_id"], "p-s-lines-1");
    assert_eq!(proposals_audit[0]["preview"]["affected_ids"].as_array().unwrap().len(), 50);
    let end = records.last().unwrap();
    assert_eq!(end["event"], "script_end");
    assert_eq!(end["proposal_id"], "p-s-lines-1");
    assert_eq!(end["detail"]["queued_commands"], 50);

    // Accepting the proposal executes all 50 commands with actor kind script.
    let audit = scarpa_agent::audit::AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let loop_cli = LoopCli::new(loop_exe(), Duration::from_secs(30), None);
    let accepted = store.accept("p-s-lines-1", None, "human:cli", &loop_cli, &audit).unwrap();
    assert_eq!(accepted.proposal.state, scarpa_agent::ProposalState::Accepted);
    assert_eq!(accepted.batch_result["results"].as_array().unwrap().len(), 50);
    assert_eq!(accepted.batch_result["results"][0]["actor"], json!({"kind": "script", "id": "lines50"}));
    let report = loop_cli.report(&ws.plan).unwrap();
    assert!(report.contains("entities total=62 confirmed=62 proposed=0"), "{report}");
    assert!(report.contains("lines=50"), "{report}");
}

#[test]
fn commit_batch_queues_maps_and_json_strings_in_one_proposal_and_refuses_bad_entries() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "batch",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-batch",
    );
    let src = r#"
        let r1 = commit_batch([
            #{ name: "drawing.line.create", args: #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] } },
            #{ name: "drawing.line.create", args: #{ layer: "curves", a_um: [0, 1000], b_um: [1000, 1000] } }
        ]);
        let r2 = commit_batch("[{\"name\":\"layer.create\",\"args\":{\"name\":\"agentlayer\"}}]");
        let bad_preview = commit_batch([#{ name: "drawing.line.create", args: #{ layer: "nope", a_um: [0, 0], b_um: [1, 0] } }]);
        let bad_parse = commit_batch([#{ name: "layer.create", extra: 1 }]);
        let bad_unknown = commit_batch([#{ name: "drawing.ghost", args: #{} }]);
        let bad_kind = commit_batch(42);
        #{ r1_ok: r1.ok, r1_queued: r1.queued, r2_ok: r2.ok, r2_queued: r2.queued, pid: r2.proposal_id,
           total: r2.queued_total,
           bad_preview_ok: bad_preview.ok, bad_preview_code: bad_preview.error.code,
           bad_parse_ok: bad_parse.ok, bad_parse_code: bad_parse.error.code,
           bad_unknown_ok: bad_unknown.ok, bad_unknown_code: bad_unknown.error.code,
           bad_kind_ok: bad_kind.ok, bad_kind_code: bad_kind.error.code }
    "#;
    let out = run_script(&ctx, src, "batch");
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.clone().unwrap();
    assert_eq!(v["r1_ok"], true);
    assert_eq!(v["r1_queued"], 2);
    assert_eq!(v["r2_ok"], true);
    assert_eq!(v["r2_queued"], 1);
    assert_eq!(v["pid"], "p-s-batch-1");
    assert_eq!(v["total"], 3);
    assert_eq!(v["bad_preview_ok"], false);
    assert_eq!(v["bad_preview_code"], "LoopFailed");
    assert_eq!(v["bad_parse_ok"], false);
    assert_eq!(v["bad_parse_code"], "InvalidArgs");
    assert_eq!(v["bad_unknown_ok"], false);
    assert_eq!(v["bad_unknown_code"], "UnknownCommand");
    assert_eq!(v["bad_kind_ok"], false);
    assert_eq!(v["bad_kind_code"], "InvalidArgs");

    let p = out.proposal.expect("one proposal");
    assert_eq!(p.commands.len(), 3, "only the valid calls were queued");
    let names: Vec<&str> = p.commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["drawing.line.create", "drawing.line.create", "layer.create"]);
    assert_eq!(p.commands[2].args["name"], "agentlayer");
    assert_eq!(p.preview["affected_ids"].as_array().unwrap().len(), 2);
    assert_eq!(p.preview["result"]["results"].as_array().unwrap().len(), 3);
    assert_eq!(before, plan_sha(&ws.plan));
    assert_eq!(ProposalStore::open(&proposals_path(&ws.ws)).unwrap().list().unwrap().len(), 1);
}

#[test]
fn script_runtime_error_discards_queued_commits_atomically() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "failing",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-fail",
    );
    let src = r#"
        let r = commit("drawing.line.create", #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] });
        if !r.ok { throw "commit failed"; }
        throw "boom after queueing";
    "#;
    let out = run_script(&ctx, src, "failing");
    assert!(!out.ok);
    let err = out.error.unwrap();
    assert_eq!(err.code, codes::SCRIPT_ERROR);
    assert!(err.message.contains("boom after queueing"), "{}", err.message);
    assert!(out.proposal.is_none(), "a failed script creates no proposal");
    assert!(out.committed.is_empty());
    assert_eq!(before, plan_sha(&ws.plan));
    assert!(ProposalStore::open(&proposals_path(&ws.ws)).unwrap().list().unwrap().is_empty());
    let records = audit_records(&audit_path(&ws.ws));
    // The queued commit is audited, but with NO proposal_id (no proposal exists), marked
    // discarded, and script_end says discarded. No proposal record exists.
    let discarded = records
        .iter()
        .find(|r| r["event"] == "script_commit")
        .expect("queued commit audit record");
    assert_eq!(discarded["ok"], false);
    assert!(discarded.get("proposal_id").is_none(), "no proposal id when the proposal does not exist: {discarded}");
    assert_eq!(discarded["detail"]["discarded"], true);
    assert_eq!(discarded["detail"]["queued"], true);
    assert_eq!(discarded["script"], records[0]["script"]);
    assert_eq!(discarded["actor"], "script:failing");
    assert_eq!(discarded["tool"], "drawing.line.create");
    assert!(discarded["preview"].is_object());
    assert!(!records.iter().any(|r| r["event"] == "proposal"));
    let end = records.last().unwrap();
    assert_eq!(end["event"], "script_end");
    assert_eq!(end["ok"], false);
    assert_eq!(end["error"]["code"], "ScriptError");
    assert_eq!(end["detail"]["queued_commands_discarded"], 1);
}

#[test]
fn never_policy_refuses_commits_but_allows_preview() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "readonly",
        standalone_permissions(CommitMode::Never, &[]),
        "s-never",
    );
    let src = r#"
        let p = preview("drawing.line.create", #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] });
        let c = commit("drawing.line.create", #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] });
        let b = commit_batch([#{ name: "drawing.line.create", args: #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] } }]);
        #{ p_ok: p.ok, c_ok: c.ok, c_code: c.error.code, b_ok: b.ok, b_code: b.error.code }
    "#;
    let out = run_script(&ctx, src, "readonly");
    assert!(out.ok);
    let v = out.value.clone().unwrap();
    assert_eq!(v["p_ok"], true);
    assert_eq!(v["c_ok"], false);
    assert_eq!(v["c_code"], "PermissionDenied");
    assert_eq!(v["b_ok"], false);
    assert_eq!(v["b_code"], "PermissionDenied");
    assert!(out.proposal.is_none());
    assert_eq!(before, plan_sha(&ws.plan));
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    assert!(store.list().unwrap().is_empty());
    let records = audit_records(&audit_path(&ws.ws));
    let refused: Vec<&Value> = records.iter().filter(|r| r["event"] == "script_commit").collect();
    assert_eq!(refused.len(), 2);
    assert!(refused.iter().all(|r| r["ok"] == false && r["error"]["code"] == "PermissionDenied"));
}

#[test]
fn auto_policy_commits_only_allowlisted_commands_directly_and_audits() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let perms = standalone_permissions(CommitMode::Auto, &["drawing.line.create"]);
    let ctx = standalone_ctx(&ws.ws, &ws.plan, "autoscript", perms, "s-auto");
    let src = r#"
        let a = commit("drawing.line.create", #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] });
        let b = commit("layer.create", #{ name: "should-not-exist" });
        let c = commit("drawing.erase", #{ id: "e1" });
        let d = commit_batch([
            #{ name: "drawing.line.create", args: #{ layer: "curves", a_um: [0, 5000], b_um: [1000, 5000] } },
            #{ name: "layer.create", args: #{ name: "mixed-refused" } }
        ]);
        let e = commit_batch([#{ name: "drawing.line.create", args: #{ layer: "curves", a_um: [0, 9000], b_um: [1000, 9000] } }]);
        #{ a_ok: a.ok, a_mode: a.mode, b_ok: b.ok, b_code: b.error.code, c_ok: c.ok, c_code: c.error.code,
           d_ok: d.ok, d_code: d.error.code, e_ok: e.ok, e_mode: e.mode }
    "#;
    let out = run_script(&ctx, src, "autoscript");
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.clone().unwrap();
    assert_eq!(v["a_ok"], true);
    assert_eq!(v["a_mode"], "auto");
    assert_eq!(v["b_ok"], false);
    assert_eq!(v["b_code"], "PermissionDenied");
    assert_eq!(v["c_ok"], false);
    assert_eq!(v["c_code"], "PermissionDenied");
    assert_eq!(v["d_ok"], false);
    assert_eq!(v["d_code"], "PermissionDenied");
    assert_eq!(v["e_ok"], true);
    assert_eq!(v["e_mode"], "auto");
    assert!(out.proposal.is_none());
    assert_eq!(out.committed.len(), 2, "a and e committed; d refused whole");
    assert_ne!(before, plan_sha(&ws.plan));

    // Two lines added, no layer from the refused commands, nothing erased.
    let report = LoopCli::new(loop_exe(), Duration::from_secs(10), None).report(&ws.plan).unwrap();
    assert!(report.contains("entities total=14 confirmed=14 proposed=0"), "{report}");
    assert!(report.contains("lines=2"), "{report}");
    assert!(!report.contains("should-not-exist"), "{report}");
    assert!(!report.contains("mixed-refused"), "{report}");
    assert!(report.contains("layer curves entities=12"), "{report}");

    assert!(ProposalStore::open(&proposals_path(&ws.ws)).unwrap().list().unwrap().is_empty());
    let records = audit_records(&audit_path(&ws.ws));
    let commits: Vec<&Value> = records.iter().filter(|r| r["event"] == "commit").collect();
    assert_eq!(commits.len(), 2);
    assert!(commits.iter().all(|r| r["actor"] == "script:autoscript" && r["ok"] == true && r["script"].is_string()));
    // Refusals are audited as failed script_commit records.
    let refused: Vec<&Value> = records.iter().filter(|r| r["event"] == "script_commit" && r["ok"] == false).collect();
    assert_eq!(refused.len(), 3, "b, c and d refusals");
    assert!(refused.iter().all(|r| r["error"]["code"] == "PermissionDenied"));
    // Preview/commit ordering: every commit has a preceding preview record for autoscript.
    let previews = records.iter().filter(|r| r["event"] == "script_preview").count();
    assert!(previews >= 5);
}

#[test]
fn sandbox_has_no_os_clock_random_module_or_process_apis() {
    let ws = temp_ws();
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "sandbox",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-sandbox",
    );
    let forbidden = [
        "timestamp()",
        "sleep(1)",
        "exit(0)",
        "rand()",
        "system(\"whoami\")",
        "read_file(\"C:/Windows/win.ini\")",
        "write_file(\"pwned.txt\", \"x\")",
        "import \"other\" as m; 1",
        "run(\"whoami\")",
    ];
    for call in forbidden {
        let src = format!("let x = {call}; x");
        let out = run_script(&ctx, &src, "sandbox");
        assert!(!out.ok, "script `{call}` must not run");
        assert_eq!(out.error.as_ref().unwrap().code, codes::SCRIPT_ERROR, "for `{call}`: {:?}", out.error);
    }
    // No file was created by any of the forbidden attempts.
    let entries: Vec<String> = fs::read_dir(&ws.ws)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!entries.iter().any(|n| n == "pwned.txt"), "{entries:?}");
    assert!(entries.iter().all(|n| n == "plan.scarpa" || n == ".scarpa-agent"), "{entries:?}");

    // Pure computation and the allowed host helpers work.
    let out = run_script(
        &ctx,
        r#"
            let total = 0;
            for i in 1..=10 { total += i; }
            let m = #{ sum: total, list: [1, 2, 3] };
            json_stringify(m)
        "#,
        "sandbox",
    );
    assert!(out.ok, "{:?}", out.error);
    let s = out.value.unwrap();
    let s = s.as_str().unwrap();
    assert!(s.contains("\"sum\":55"), "{s}");
}

#[test]
fn infinite_loop_is_stopped_by_operation_budget() {
    let ws = temp_ws();
    let mut perms = standalone_permissions(CommitMode::Confirm, &[]);
    perms.max_script_ops = 5_000;
    let ctx = standalone_ctx(&ws.ws, &ws.plan, "loop-ops", perms, "s-ops");
    let sha_before = plan_sha(&ws.plan);
    let start = Instant::now();
    let out = run_script(&ctx, "let x = 0; loop { x += 1; }", "loop-ops");
    let elapsed = start.elapsed();
    assert!(!out.ok);
    let err = out.error.unwrap();
    assert_eq!(err.code, codes::BUDGET_EXCEEDED, "{err}");
    assert!(err.message.contains("operation budget"), "{}", err.message);
    assert!(err.message.contains("5000"), "{}", err.message);
    assert!(elapsed < Duration::from_secs(5), "took {elapsed:?}");
    assert_eq!(plan_sha(&ws.plan), sha_before, "no plan change");

    // Rhai's eval() runs inside the same sandboxed engine and is bounded by the same limits.
    let start = Instant::now();
    let out = run_script(&ctx, "eval(\"let y = 0; loop { y += 1; }\")", "loop-ops");
    assert!(!out.ok, "eval must not escape the operation budget");
    assert!(matches!(out.error.as_ref().unwrap().code.as_str(), "BudgetExceeded" | "ScriptError"));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn infinite_loop_is_stopped_by_time_budget() {
    let ws = temp_ws();
    let mut perms = standalone_permissions(CommitMode::Confirm, &[]);
    perms.max_script_ops = 10_000_000;
    perms.timeout_ms = 120;
    let ctx = standalone_ctx(&ws.ws, &ws.plan, "loop-time", perms, "s-time");
    let start = Instant::now();
    let out = run_script(&ctx, "let x = 0; loop { x += 1; }", "loop-time");
    let elapsed = start.elapsed();
    assert!(!out.ok);
    let err = out.error.unwrap();
    assert_eq!(err.code, codes::TIMEOUT, "{}", err);
    assert!(err.message.contains("time budget"), "{}", err.message);
    assert!(elapsed >= Duration::from_millis(80), "stopped too early: {elapsed:?}");
    assert!(elapsed < Duration::from_secs(5), "took {elapsed:?}");
}

#[test]
fn runaway_recursion_is_bounded_and_typed() {
    let ws = temp_ws();
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "recurse",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-rec",
    );
    let start = Instant::now();
    let out = run_script(&ctx, "fn f(n) { f(n + 1) } f(0)", "recurse");
    assert!(!out.ok);
    let err = out.error.unwrap();
    assert_eq!(err.code, codes::SCRIPT_ERROR);
    assert!(err.message.to_ascii_lowercase().contains("call") || err.message.to_ascii_lowercase().contains("stack"), "{}", err.message);
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn cancellation_stops_a_running_infinite_script() {
    let ws = temp_ws();
    let mut perms = standalone_permissions(CommitMode::Confirm, &[]);
    perms.max_script_ops = 10_000_000;
    perms.timeout_ms = 60_000;
    let ctx = standalone_ctx(&ws.ws, &ws.plan, "cancel", perms, "s-cancel");
    let cancel = ctx.cancel.clone();
    let ctx2 = ctx.clone();
    let handle = std::thread::spawn(move || run_script(&ctx2, "let x = 0; loop { x += 1; }", "cancel"));
    std::thread::sleep(Duration::from_millis(120));
    cancel.store(true, Ordering::SeqCst);
    let out = handle.join().expect("script thread");
    assert!(!out.ok);
    assert_eq!(out.error.unwrap().code, codes::CANCELLED);
}

#[test]
fn script_output_and_return_value_are_capped() {
    let ws = temp_ws();
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "caps",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-caps",
    );
    let out = run_script(
        &ctx,
        r#"for i in 0..5000 { print("0123456789"); } let s = "x"; for i in 0..3000 { s += "abcdefghij"; } s"#,
        "caps",
    );
    assert!(out.ok, "{:?}", out.error);
    assert!(out.output_truncated);
    assert!(out.output.len() <= MAX_SCRIPT_OUTPUT_BYTES, "output bytes {}", out.output.len());
    assert!(out.output.contains("truncated"));
    let v = out.value.unwrap();
    assert_eq!(v["truncated"], true);
    assert_eq!(v["note"], "result exceeded the tool-result bound; this is not the full value");
}

#[test]
fn json_helpers_and_argument_forms_agree() {
    let ws = temp_ws();
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "json",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-json",
    );
    let src = r#"
        let parsed = json_parse("{\"a\":[1,2,3],\"b\":\"x\"}");
        let s = json_stringify(parsed);
        let back = json_parse(s);
        let bad = false;
        try { json_parse("{not json"); } catch (e) { bad = true; }
        let one = preview("layer.set", "{\"name\":\"curves\",\"visible\":true}");
        let two = preview("layer.set", #{ name: "curves", visible: true });
        let three = preview("layer.set", #{ name: "curves", visible: false });
        #{ s: s, len: back.a.len(), bad: bad, same: one.ok && two.ok && one.change.after_sha256 == two.change.after_sha256,
           differ: one.change.after_sha256 != three.change.after_sha256 }
    "#;
    let out = run_script(&ctx, src, "json");
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.unwrap();
    assert_eq!(v["s"], "{\"a\":[1,2,3],\"b\":\"x\"}");
    assert_eq!(v["len"], 3);
    assert_eq!(v["bad"], true);
    assert_eq!(v["same"], true);
    assert_eq!(v["differ"], true);

    // plan(), query(key) and report()
    let out = run_script(
        &ctx,
        r#"
            let p = plan();
            let q = query("plan_summary");
            let sel = query("selection");
            let conv = query("conventions");
            let cat = catalog();
            let line_cmd = cat[0];
            let has_drawing = cat.filter(|c| c.name == "drawing.line.create").len();
            #{ name: p.name, layers: p.layers.len(), sheets: p.sheets.len(), total: q.entity_counts.total,
               sel_len: sel.len(), conv_is_unit: conv == (), cat_len: cat.len(),
               first_has_args: line_cmd.args.len() > 0, has_drawing: has_drawing }
        "#,
        "json",
    );
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.unwrap();
    assert_eq!(v["name"], "ui0-curves-demo");
    assert_eq!(v["layers"], 3);
    assert_eq!(v["sheets"], 1);
    assert_eq!(v["total"], 12);
    assert_eq!(v["sel_len"], 0);
    assert_eq!(v["conv_is_unit"], true);
    assert!(v["cat_len"].as_u64().unwrap() >= 31);
    assert_eq!(v["has_drawing"], 1);

    let out = run_script(&ctx, "report()", "json");
    assert!(out.ok, "{:?}", out.error);
    let report = out.value.unwrap();
    let report = report.as_str().unwrap();
    assert!(report.contains("register FACTS 0 / DERIVED "), "{report}");
    assert!(report.contains("PROPOSED 0"), "{report}");
    assert!(report.contains("entities total=12 confirmed=12 proposed=0"), "{report}");

    // Unknown query key and unknown host errors are typed script errors.
    let out = run_script(&ctx, "query(\"nope\")", "json");
    assert!(!out.ok);
    let err = out.error.unwrap();
    assert_eq!(err.code, codes::SCRIPT_ERROR);
    assert!(err.message.contains("unknown key 'nope'"), "{}", err.message);
}

#[test]
fn agent_code_mode_respects_tools_commands_and_uses_agent_actor() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let mut specv = base_spec("code-agent");
    specv["tools"]["commands"] = json!(["drawing.line.create", "layer.set"]);
    specv["tools"]["code_mode"] = json!(true);
    let spec = spec_from_value(&specv);
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-agentcode");
    let src = r#"
        let allowed = preview("layer.set", #{ name: "curves", visible: true });
        let refused = preview("layer.create", #{ name: "sneaky" });
        let erase_preview = preview("drawing.erase", #{ id: "e1" });
        let cat = catalog();
        let erase_in_catalog = cat.filter(|c| c.name == "drawing.erase").len();
        let queued = commit("drawing.line.create", #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] });
        #{ allowed_ok: allowed.ok, refused_ok: refused.ok, refused_code: refused.error.code,
           erase_preview_ok: erase_preview.ok, erase_preview_code: erase_preview.error.code,
           erase_in_catalog: erase_in_catalog,
           queued_ok: queued.ok, pid: queued.proposal_id }
    "#;
    let out = run_script(&ctx, src, "code-agent-script");
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.unwrap();
    assert_eq!(v["allowed_ok"], true);
    assert_eq!(v["refused_ok"], false);
    assert_eq!(v["refused_code"], "CommandNotAllowed");
    // catalog() returns the full catalog for information only; tools.commands and the gate are
    // still authoritative for preview/commit.
    assert_eq!(v["erase_in_catalog"], 1);
    assert_eq!(v["erase_preview_ok"], false);
    assert_eq!(v["erase_preview_code"], "CommandNotAllowed");
    assert_eq!(v["queued_ok"], true);
    let p = out.proposal.expect("proposal");
    assert_eq!(p.actor, "agent:code-agent");
    assert_eq!(p.actor_kind, "agent");
    assert_eq!(p.agent_id, "code-agent");
    assert_eq!(before, plan_sha(&ws.plan));
}

#[test]
fn run_script_as_agent_tool_queues_one_proposal_event_in_mock_loop() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let mut specv = base_spec("script-agent");
    specv["tools"]["commands"] = json!(["drawing.line.create"]);
    specv["tools"]["code_mode"] = json!(true);
    let spec = spec_from_value(&specv);
    let script = r#"
        for i in 0..3 {
            commit("drawing.line.create", #{ layer: "curves", a_um: [0, i * 500], b_um: [8000, i * 500] });
        }
        print("queued 3");
        "queued 3"
    "#;
    let scen = scenario(
        json!([
            { "text": "Using code mode.", "tool_calls": [ { "name": "run_script", "args": { "script": script, "description": "three-lines" } } ] },
            { "text": "Queued one proposal with three lines.", "tool_calls": [] }
        ]),
        "",
    );
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-script-agent", mock(&scen));
    let report = session.run("Queue three lines", &Default::default());
    assert!(report.ok, "{:?}", report.errors());
    assert_eq!(before, plan_sha(&ws.plan));
    assert_eq!(report.summary.proposal_ids, vec!["p-s-script-agent-1"]);
    let proposals = report.proposals();
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0].commands.len(), 3);
    assert_eq!(proposals[0].actor, "agent:script-agent");
    assert_eq!(proposals[0].source, "script");
    assert!(proposals[0].script.as_deref().unwrap().starts_with("three-lines#"));
    // The tool result seen by the model carries the proposal summary and output.
    let mut saw_tool_result = false;
    for e in &report.events {
        if let scarpa_agent::session::AgentEvent::ToolResult { tool, ok, result, .. } = e {
            if tool == "run_script" {
                saw_tool_result = true;
                assert!(ok);
                assert_eq!(result["ok"], true);
                assert_eq!(result["output"], "queued 3\n");
                assert_eq!(result["value"], "queued 3");
                assert_eq!(result["proposal"]["id"], "p-s-script-agent-1");
                assert_eq!(result["proposal"]["command_count"], 3);
                assert_eq!(result["committed"], false);
            }
        }
    }
    assert!(saw_tool_result);
    // Audit: tool_call + nested script records all tied to the proposal id.
    let records = audit_records(&audit_path(&ws.ws));
    assert!(records.iter().any(|r| r["event"] == "tool_call" && r["tool"] == "run_script" && r["proposal_id"] == "p-s-script-agent-1"));
    assert!(records.iter().any(|r| r["event"] == "proposal" && r["proposal_id"] == "p-s-script-agent-1" && r["script"].is_string()));
    assert_ne!(records.iter().filter(|r| r["event"] == "script_commit").count(), 0);
}

#[test]
fn confirm_commits_preview_the_cumulative_batch_prefix_and_resolve_dependencies() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "prefix",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-prefix",
    );
    let src = r##"
        let a = commit("layer.create", #{ name: "batchlayer", color: "#112233" });
        // Depends on the layer queued by `a`: only valid when previewed against the pending batch prefix.
        let b = commit("drawing.line.create", #{ layer: "batchlayer", a_um: [0, 0], b_um: [5000, 0] });
        // Conflicts with the queued prefix (duplicate layer): refused, queue unchanged.
        let c = commit("layer.create", #{ name: "batchlayer" });
        let d = commit_batch([#{ name: "layer.create", args: #{ name: "batchlayer" } }]);
        // A second valid batch extending the prefix (new layer + line on it).
        let e = commit_batch([
            #{ name: "layer.create", args: #{ name: "otherlayer" } },
            #{ name: "drawing.line.create", args: #{ layer: "otherlayer", a_um: [0, 9000], b_um: [5000, 9000] } }
        ]);
        #{ a_ok: a.ok, a_index: a.queued_index, b_ok: b.ok, b_index: b.queued_index, b_batch: b.batch_size,
           b_own_id: b.preview.result.affected_ids[0],
           c_ok: c.ok, c_code: c.error.code, d_ok: d.ok, d_code: d.error.code,
           e_ok: e.ok, e_total: e.queued_total, pid: b.proposal_id, pid_e: e.proposal_id }
    "##;
    let out = run_script(&ctx, src, "prefix");
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.clone().unwrap();
    assert_eq!(v["a_ok"], true);
    assert_eq!(v["a_index"], 1);
    assert_eq!(v["b_ok"], true, "sequential dependency must resolve against the queued prefix: {v}");
    assert_eq!(v["b_index"], 2);
    assert_eq!(v["b_batch"], 2);
    assert_eq!(v["b_own_id"], "e13");
    assert_eq!(v["c_ok"], false);
    assert_eq!(v["d_ok"], false);
    assert!(v["c_code"].is_string() && v["d_code"].is_string());
    assert_eq!(v["e_ok"], true);
    assert_eq!(v["e_total"], 4);
    assert_eq!(v["pid"], "p-s-prefix-1");
    assert_eq!(v["pid_e"], "p-s-prefix-1");
    assert_eq!(before, plan_sha(&ws.plan), "confirm mode never writes");

    let p = out.proposal.expect("one proposal");
    assert_eq!(p.commands.len(), 4, "only the valid prefix extensions were queued");
    let names: Vec<&str> = p.commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["layer.create", "drawing.line.create", "layer.create", "drawing.line.create"]);
    assert_eq!(p.preview["affected_ids"], json!(["e13", "e14"]));
    assert_eq!(p.preview["result"]["results"].as_array().unwrap().len(), 4);

    // Audit: queued records carry the real proposal id (buffered until creation); refused
    // prefix previews are recorded with ok:false and no proposal id; the two dropped conflicts
    // never appear as queued records.
    let records = audit_records(&audit_path(&ws.ws));
    let commits: Vec<&Value> = records.iter().filter(|r| r["event"] == "script_commit").collect();
    let queued: Vec<&&Value> = commits.iter().filter(|r| r["detail"]["queued"] == true).collect();
    assert_eq!(queued.len(), 3, "a, b and e queued");
    for r in &queued {
        assert_eq!(r["ok"], true);
        assert_eq!(r["proposal_id"], "p-s-prefix-1");
        assert_eq!(r["detail"]["discarded"], false);
        assert_eq!(r["script"], records[0]["script"]);
    }
    let refused: Vec<&&Value> = commits.iter().filter(|r| r["ok"] == false).collect();
    assert_eq!(refused.len(), 2, "c and d refused");
    for r in &refused {
        assert!(r.get("proposal_id").is_none(), "no proposal id on a refused commit: {r}");
        assert_eq!(r["detail"]["queued"], false);
    }
    // 5 prefix previews (a, b, c, d, e) + 1 final batch preview.
    let previews = records.iter().filter(|r| r["event"] == "script_preview").count();
    assert_eq!(previews, 6);

    // Accepting applies layer.create + line on batchlayer + layer.create + line on otherlayer.
    let audit = scarpa_agent::audit::AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let loop_cli = LoopCli::new(loop_exe(), Duration::from_secs(30), None);
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let accepted = store.accept("p-s-prefix-1", None, "human:cli", &loop_cli, &audit).unwrap();
    assert_eq!(accepted.batch_result["results"].as_array().unwrap().len(), 4);
    let report = loop_cli.report(&ws.plan).unwrap();
    assert!(report.contains("entities total=14 confirmed=14 proposed=0"), "{report}");
    assert!(report.contains("lines=2"), "{report}");
    assert!(report.contains("layer batchlayer entities=1 visible=true locked=false"), "{report}");
    assert!(report.contains("layer otherlayer entities=1 visible=true locked=false"), "{report}");
}

#[test]
fn deterministic_output_preview_and_batch_in_two_fresh_workspaces() {
    let run_once = || {
        let ws = temp_ws();
        let ctx = standalone_ctx(
            &ws.ws,
            &ws.plan,
            "det",
            standalone_permissions(CommitMode::Confirm, &[]),
            "s-det",
        );
        let src = r#"
            let queued = 0;
            for i in 0..4 {
                let r = commit("drawing.line.create", #{ layer: "curves", a_um: [i * 100, 0], b_um: [i * 100, 700] });
                if r.ok { queued += 1; }
            }
            print("queued " + queued);
            queued
        "#;
        let out = run_script(&ctx, src, "det");
        assert!(out.ok, "{:?}", out.error);
        let p = out.proposal.unwrap();
        (out.output, out.value, out.operations, p.id, p.commands, p.preview, p.base_sha256)
    };
    let a = run_once();
    let b = run_once();
    assert_eq!(a, b);
    let _ = fs::metadata(".").is_ok();
}
