//! End-to-end CLI tests against the compiled `scarpa-agent` binary and the real
//! `scarpa-loop` authority: list/show, mock run (human + JSONL), --allow-commit, proposals
//! accept/reject, script (preview/propose/auto/agent/policy errors), exit codes and typed stderr.

mod common;

use common::*;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn loop_s() -> String {
    loop_exe().display().to_string()
}

fn single_scenario(ws: &TestWs, file: &str, layer: &str, y: i64) -> PathBuf {
    let p = ws.ws.join(file);
    write_json(
        &p,
        &scenario(
            json!([
                { "text": "Reading then proposing.", "tool_calls": [
                    { "name": "report", "args": {} },
                    { "name": "drawing_line_create", "args": { "layer": layer, "a_um": [0, y], "b_um": [50000, y], "mode": "commit" } }
                ] },
                { "text": "One pending proposal; plan unchanged.", "tool_calls": [] }
            ]),
            "Done.",
        ),
    );
    p
}

fn assert_ok(out: &CliOut, what: &str) {
    assert_eq!(out.code, Some(0), "{what}: exit {:?}\nstdout:\n{}\nstderr:\n{}", out.code, out.stdout, out.stderr);
    assert!(out.stderr.trim().is_empty(), "{what}: unexpected stderr: {}", out.stderr);
}

fn usage_err(out: &CliOut, what: &str) {
    assert_eq!(out.code, Some(2), "{what}: expected exit 2, got {:?}\nstderr: {}", out.code, out.stderr);
    assert!(out.stderr.starts_with("scarpa-agent for usage:"), "{what}: stderr {}", out.stderr);
}

fn typed_err(out: &CliOut, path_fragment: &str, code: &str) -> String {
    let err = out.stderr.trim();
    assert_eq!(out.code, Some(1), "expected exit 1, got {:?}; stderr: {err}", out.code);
    assert!(err.starts_with("scarpa-agent for "), "stderr must be typed: {err}");
    assert!(err.contains(path_fragment), "stderr should name `{path_fragment}`: {err}");
    assert!(err.contains(code), "stderr should carry `{code}`: {err}");
    err.to_string()
}

#[test]
fn cli_list_show_version_help_and_usage_errors() {
    let ws = temp_ws();
    // A project-local agent under <workspace>/agents is picked up automatically.
    write_json(
        &ws.ws.join("agents").join("local-note.json"),
        &{
            let mut v = base_spec("local-note");
            v["name"] = json!("Local Note");
            v["tools"]["commands"] = json!([]);
            v["permissions"]["commit"] = json!("never");
            v["permissions"]["preview"] = json!(false);
            v["permissions"]["max_commands_per_run"] = json!(1);
            v["permissions"]["max_script_ops"] = json!(1);
            v
        },
    );
    let out = run_cli(&ws.ws, &["list"]);
    assert_ok(&out, "list");
    assert!(out.stdout.starts_with("ID\tNAME\tVERSION\tPROVIDER\tCOMMIT\tCODE\tSOURCE\n"));
    for id in ["checker", "drafter", "paper-reader", "local-note"] {
        assert!(out.stdout.contains(&format!("\n{id}\t")), "list missing {id}:\n{}", out.stdout);
    }
    let out = run_cli(&ws.ws, &["list", "--json"]);
    assert_ok(&out, "list --json");
    let list: Value = serde_json::from_str(&out.stdout).unwrap();
    let ids: Vec<&str> = list.as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
    assert_eq!(ids, vec!["checker", "drafter", "paper-reader", "local-note"]);

    let out = run_cli(&ws.ws, &["show", "drafter"]);
    assert_ok(&out, "show drafter");
    assert!(out.stdout.starts_with("agent drafter — Drafter (v1)\n"));
    assert!(out.stdout.contains("commit: confirm  allow: []"));
    assert!(out.stdout.contains("\"schema\": \"scarpa.agent/1\""));
    let out = run_cli(&ws.ws, &["show", "local-note", "--json"]);
    assert_ok(&out, "show --json");
    let shown: Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(shown["id"], "local-note");
    assert_eq!(shown["tools"]["commands"], json!([]));

    // --agents-dir with a custom spec and its validation.
    let extra = ws.ws.join("extra-agents");
    let mut custom = base_spec("extra");
    custom["tools"]["commands"] = json!([]);
    custom["permissions"]["commit"] = json!("never");
    custom["permissions"]["preview"] = json!(false);
    custom["permissions"]["max_commands_per_run"] = json!(1);
    custom["permissions"]["max_script_ops"] = json!(1);
    write_json(&extra.join("extra.json"), &custom);
    let extra_s = extra.display().to_string();
    let out = run_cli(&ws.ws, &["list", "--agents-dir", &extra_s, "--json"]);
    assert_ok(&out, "list --agents-dir");
    assert!(out.stdout.contains("\"extra\""));
    // A duplicate id in --agents-dir is refused (no silent override).
    let dup_dir = ws.ws.join("dup-agents");
    write_json(&dup_dir.join("drafter.json"), &custom_file_with_id("drafter"));
    let dup_s = dup_dir.display().to_string();
    let out = run_cli(&ws.ws, &["list", "--agents-dir", &dup_s]);
    typed_err(&out, "dup-agents", "DuplicateAgent");
    // Missing explicit --agents-dir is a typed failure; unknown agent names the id.
    let out = run_cli(&ws.ws, &["list", "--agents-dir", "no-such-dir"]);
    typed_err(&out, "no-such-dir", "Io");
    let out = run_cli(&ws.ws, &["show", "nope"]);
    typed_err(&out, "nope", "UnknownAgent");

    // Version / help / usage.
    let out = run_cli(&ws.ws, &["version"]);
    assert_ok(&out, "version");
    assert!(out.stdout.starts_with("scarpa-agent "));
    let out = run_cli(&ws.ws, &["help"]);
    assert_ok(&out, "help");
    assert!(out.stdout.contains("USAGE:"));
    assert!(out.stdout.contains("proposals list | accept ID | reject ID"));
    usage_err(&run_cli(&ws.ws, &[]), "no args");
    usage_err(&run_cli(&ws.ws, &["frobnicate"]), "unknown command");
    usage_err(&run_cli(&ws.ws, &["list", "--bogus"]), "list bad flag");
    usage_err(&run_cli(&ws.ws, &["show"]), "show without id");
    usage_err(&run_cli(&ws.ws, &["show", "a", "b"]), "show two ids");
}

fn custom_file_with_id(id: &str) -> Value {
    let mut v = base_spec(id);
    v["tools"]["commands"] = json!([]);
    v["permissions"]["commit"] = json!("never");
    v["permissions"]["preview"] = json!(false);
    v["permissions"]["max_commands_per_run"] = json!(1);
    v["permissions"]["max_script_ops"] = json!(1);
    v
}

#[test]
fn cli_run_mock_proposals_accept_reject_and_audit_lifecycle() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let scen = ws.ws.join("scenario-drafter.json");
    fs::copy(
        repo_root().join("loop").join("agent").join("examples").join("scenario-drafter.json"),
        &scen,
    )
    .unwrap();
    let scen_s = scen.display().to_string();
    let loop_arg = loop_s();
    let out = run_cli(
        &ws.ws,
        &[
            "run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "Draw two 60 mm guide lines on layer curves",
            "--scenario", &scen_s, "--loop-exe", &loop_arg, "--session", "s-cli",
        ],
    );
    assert_ok(&out, "run drafter");
    assert!(out.stdout.contains("session s-cli — agent drafter on plan.scarpa (provider mock)"), "{}", out.stdout);
    assert!(out.stdout.contains("[proposal] p-s-cli-1 pending — 1 command(s): drawing.line.create"), "{}", out.stdout);
    assert!(out.stdout.contains("[proposal] p-s-cli-2 pending — 1 command(s): drawing.line.create"), "{}", out.stdout);
    assert!(out.stdout.contains("plan_changed=no"), "{}", out.stdout);
    assert_eq!(before, plan_sha(&ws.plan), "confirm run must not write the plan");
    assert!(proposals_path(&ws.ws).is_file());
    assert!(audit_path(&ws.ws).is_file());

    // proposals list (human + json)
    let out = run_cli(&ws.ws, &["proposals", "list"]);
    assert_ok(&out, "proposals list");
    assert!(out.stdout.contains("ID\tSTATE\tAGENT\tCOMMANDS\tAFFECTED\tCREATED\n"));
    assert!(out.stdout.contains("p-s-cli-1\tpending\tagent:drafter\tdrawing.line.create\te13\t"), "{}", out.stdout);
    assert!(out.stdout.contains("p-s-cli-2\tpending\tagent:drafter\tdrawing.line.create\te13\t"), "{}", out.stdout);
    let out = run_cli(&ws.ws, &["proposals", "list", "--json"]);
    assert_ok(&out, "proposals list --json");
    let listed: Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(listed["proposals"].as_array().unwrap().len(), 2);

    // Both the run and the accept use the default audit file, so the trail is continuous.
    let audit_before = fs::read_to_string(audit_path(&ws.ws)).unwrap();

    // Accept #1 with approver provenance.
    let out = run_cli(
        &ws.ws,
        &["proposals", "accept", "p-s-cli-1", "--loop-exe", &loop_arg, "--approver", "reviewer:api"],
    );
    assert_ok(&out, "accept 1");
    assert!(out.stdout.contains("accepted p-s-cli-1 by reviewer:api — actor agent:drafter, 1 command(s), affected=[e13]"), "{}", out.stdout);
    let after_first = plan_sha(&ws.plan);
    assert_ne!(before, after_first);
    assert!(after_first != before);
    let proj: Value = read_json(&proposals_path(&ws.ws));
    assert_eq!(proj["proposals"][0]["state"], "accepted");
    assert_eq!(proj["proposals"][0]["accepted"]["approver"], "reviewer:api");
    assert_eq!(proj["proposals"][0]["accepted"]["after_sha256"], after_first);
    assert_eq!(proj["next_seq"], 3);

    // Audit log is append-only: previous bytes are an exact prefix, new records follow.
    let audit_after = fs::read_to_string(audit_path(&ws.ws)).unwrap();
    assert!(audit_after.starts_with(&audit_before), "audit log must only be appended to");
    let records = audit_records(&audit_path(&ws.ws));
    let last = records.last().unwrap();
    assert_eq!(last["event"], "proposal_accepted");
    assert_eq!(last["proposal_id"], "p-s-cli-1");
    assert_eq!(last["approver"], "reviewer:api");
    assert_eq!(last["actor"], "agent:drafter");
    assert_eq!(last["session"], "s-cli");
    let seqs: Vec<u64> = records.iter().filter(|r| r["session"] == "s-cli").map(|r| r["seq"].as_u64().unwrap()).collect();
    assert_eq!(seqs, (1..=seqs.len() as u64).collect::<Vec<_>>(), "session seq must continue without gaps");

    // Accepting the stale second proposal is refused typed; the plan and proposal are untouched.
    let out = run_cli(&ws.ws, &["proposals", "accept", "p-s-cli-2", "--loop-exe", &loop_arg]);
    let err = typed_err(&out, "plan.scarpa", "StaleBase");
    assert!(err.contains("stale base"), "{err}");
    assert_eq!(after_first, plan_sha(&ws.plan));
    let proj: Value = read_json(&proposals_path(&ws.ws));
    assert_eq!(proj["proposals"][1]["state"], "pending");

    // Rejecting discards it without touching the plan.
    let out = run_cli(&ws.ws, &["proposals", "reject", "p-s-cli-2", "--reason", "superseded by p-s-cli-1"]);
    assert_ok(&out, "reject 2");
    assert!(out.stdout.contains("rejected p-s-cli-2 by human:cli"), "{}", out.stdout);
    assert_eq!(after_first, plan_sha(&ws.plan));
    let proj: Value = read_json(&proposals_path(&ws.ws));
    assert_eq!(proj["proposals"][1]["state"], "rejected");
    assert_eq!(proj["proposals"][1]["rejected"]["reason"], "superseded by p-s-cli-1");
    assert_eq!(proj["proposals"][1]["rejected"]["approver"], "human:cli");

    // Terminal states refuse further decisions typed (accept needs the plan path, so the
    // diagnostic names the plan; reject names the proposal store).
    let out = run_cli(&ws.ws, &["proposals", "accept", "p-s-cli-2", "--loop-exe", &loop_arg]);
    typed_err(&out, "plan.scarpa", "ProposalState");
    let out = run_cli(&ws.ws, &["proposals", "reject", "p-s-cli-2"]);
    typed_err(&out, "proposals.json", "ProposalState");
    let out = run_cli(&ws.ws, &["proposals", "accept", "p-missing-9", "--loop-exe", &loop_arg]);
    typed_err(&out, "proposals.json", "ProposalNotFound");
    assert_eq!(after_first, plan_sha(&ws.plan));

    // The plan really contains the accepted line.
    let report = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), std::time::Duration::from_secs(10), None)
        .report(&ws.plan)
        .unwrap();
    assert!(report.contains("entities total=13 confirmed=13 proposed=0"), "{report}");
    assert!(report.contains("lines=1"), "{report}");
}

#[test]
fn cli_run_jsonl_allow_commit_and_provider_refusals() {
    let loop_arg = loop_s();

    // JSONL event stream: every line is JSON with a monotonic seq; last is done.
    let ws = temp_ws();
    let scen = single_scenario(&ws, "single.json", "curves", 0);
    let scen_s = scen.display().to_string();
    let out = run_cli(
        &ws.ws,
        &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "One line", "--scenario", &scen_s, "--loop-exe", &loop_arg, "--session", "s-jsonl", "--jsonl"],
    );
    assert_ok(&out, "run --jsonl");
    let events: Vec<Value> = out.stdout.lines().map(|l| serde_json::from_str::<Value>(l).expect("jsonl line")).collect();
    let seqs: Vec<u64> = events.iter().map(|e| e["seq"].as_u64().unwrap()).collect();
    assert_eq!(seqs, (1..=seqs.len() as u64).collect::<Vec<_>>());
    let types: Vec<&str> = events.iter().map(|e| e["type"].as_str().unwrap()).collect();
    for expected in ["session", "context", "text", "tool_call", "preview", "proposal", "tool_result", "done"] {
        assert!(types.contains(&expected), "JSONL missing `{expected}` in {types:?}");
    }
    let done = events.last().unwrap();
    assert_eq!(done["type"], "done");
    assert_eq!(done["ok"], true);
    assert_eq!(done["summary"]["proposal_ids"], json!(["p-s-jsonl-1"]));
    assert_eq!(done["summary"]["plan_changed"], false);
    assert_eq!(plan_sha(&ws.plan), done["summary"]["plan_before_sha256"].as_str().map(|s| s.to_string()).unwrap());

    // --allow-commit: the human approves the run's proposals (single proposal, policy confirm).
    let ws2 = temp_ws();
    let before = plan_sha(&ws2.plan);
    let scen2 = single_scenario(&ws2, "single.json", "curves", 0);
    let scen2_s = scen2.display().to_string();
    let out = run_cli(
        &ws2.ws,
        &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "One line", "--scenario", &scen2_s, "--loop-exe", &loop_arg, "--session", "s-allow", "--allow-commit", "--approver", "architect:alice"],
    );
    assert_ok(&out, "--allow-commit");
    assert!(out.stdout.contains("[accepted] p-s-allow-1 by architect:alice"), "{}", out.stdout);
    let after = plan_sha(&ws2.plan);
    assert_ne!(before, after);
    let proj: Value = read_json(&proposals_path(&ws2.ws));
    assert_eq!(proj["proposals"][0]["state"], "accepted");
    assert_eq!(proj["proposals"][0]["accepted"]["approver"], "architect:alice");

    // --allow-commit never widens a commit=never agent.
    let ws3 = temp_ws();
    let before3 = plan_sha(&ws3.plan);
    let checker_scen = ws3.ws.join("checker.json");
    fs::copy(repo_root().join("loop").join("agent").join("examples").join("scenario-checker.json"), &checker_scen).unwrap();
    let checker_s = checker_scen.display().to_string();
    let out = run_cli(
        &ws3.ws,
        &["run", "--agent", "checker", "--plan", "plan.scarpa", "--prompt", "Critique", "--scenario", &checker_s, "--loop-exe", &loop_arg, "--session", "s-check", "--allow-commit"],
    );
    assert_ok(&out, "checker --allow-commit");
    assert!(out.stdout.contains("--allow-commit has no effect: commit policy is 'never'"), "{}", out.stdout);
    assert_eq!(before3, plan_sha(&ws3.plan));
    assert!(out.stdout.contains("[error] non-fatal CommandNotAllowed"), "{}", out.stdout);

    // Provider refusals and usage errors.
    let out = run_cli(&ws.ws, &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "x", "--loop-exe", &loop_arg]);
    let err = typed_err(&out, "plan.scarpa", "ProviderConfig");
    assert!(err.contains("scenario"), "{err}");
    let out = run_cli(&ws.ws, &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "x", "--provider", "openai", "--loop-exe", &loop_arg]);
    let err = typed_err(&out, "plan.scarpa", "ProviderConfig");
    assert!(err.contains("SCARPA_LLM_API_KEY"), "{err}");
    // Explicitly unset the key env var so the test holds even if the host has one set.
    let out = Command::new(env!("CARGO_BIN_EXE_scarpa-agent"))
        .args(["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "x", "--provider", "openai", "--loop-exe", &loop_arg])
        .current_dir(&ws.ws)
        .env_remove("SCARPA_LLM_API_KEY")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("ProviderConfig") && stderr.contains("SCARPA_LLM_API_KEY"), "{stderr}");
    let out = run_cli(&ws.ws, &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "x", "--scenario", "nope.json", "--loop-exe", &loop_arg]);
    typed_err(&out, "nope.json", "Io");
    let out = run_cli(&ws.ws, &["run", "--agent", "ghost", "--plan", "plan.scarpa", "--prompt", "x", "--loop-exe", &loop_arg]);
    typed_err(&out, "ghost", "UnknownAgent");
    let out = run_cli(&ws.ws, &["run", "--agent", "drafter", "--plan", "nope.scarpa", "--prompt", "x", "--loop-exe", &loop_arg]);
    typed_err(&out, "nope.scarpa", "Io");
    usage_err(&run_cli(&ws.ws, &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--loop-exe", &loop_arg]), "run without prompt");
    usage_err(&run_cli(&ws.ws, &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "x", "--provider", "weird", "--loop-exe", &loop_arg]), "bad provider");
    usage_err(&run_cli(&ws.ws, &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "x", "--selection", "bad id", "--loop-exe", &loop_arg]), "bad selection");
    usage_err(&run_cli(&ws.ws, &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "x", "--active-space", "bad space", "--loop-exe", &loop_arg]), "bad active space");
    usage_err(&run_cli(&ws.ws, &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "x", "--session", "bad session id", "--loop-exe", &loop_arg]), "bad session id");
}

#[test]
fn cli_run_context_flags_and_custom_state_paths() {
    let ws = temp_ws();
    write_file(&ws.ws.join("conv.md"), "Conventions: use layer curves for guides.\n");
    write_file(&ws.ws.join("agent-memory.md"), "Memory: sheet layout1 is the only layout.\n");
    let scen = single_scenario(&ws, "single.json", "curves", 0);
    let scen_s = scen.display().to_string();
    let audit_custom = ws.ws.join("state").join("audit.jsonl");
    let proposals_custom = ws.ws.join("state").join("props.json");
    let loop_arg = loop_s();
    let out = run_cli(
        &ws.ws,
        &[
            "run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "Guides please",
            "--scenario", &scen_s, "--loop-exe", &loop_arg, "--session", "s-ctx",
            "--selection", "e1,e2,e999", "--active-space", "layout1", "--conventions-file", "conv.md",
            "--audit", &audit_custom.display().to_string(), "--proposals", &proposals_custom.display().to_string(),
            "--jsonl",
        ],
    );
    assert_ok(&out, "run with context flags");
    let events: Vec<Value> = out.stdout.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()).collect();
    let ctx_event = events.iter().find(|e| e["type"] == "context").expect("context event");
    let bytes = ctx_event["bytes"].as_u64().unwrap() as usize;
    assert!(bytes > 500 && bytes <= scarpa_agent::context::MAX_CONTEXT_BYTES, "context bytes {bytes}");
    assert_eq!(ctx_event["truncated"], false);
    // Custom state paths were used; the default ones were not created.
    assert!(audit_custom.is_file());
    assert!(proposals_custom.is_file());
    assert!(!proposals_path(&ws.ws).exists());
    assert!(!audit_path(&ws.ws).exists());
    let proj: Value = read_json(&proposals_custom);
    assert_eq!(proj["proposals"][0]["id"], "p-s-ctx-1");
    assert!(audit_records(&audit_custom).iter().any(|r| r["event"] == "proposal"));
    // With custom proposals path, the default `proposals list` shows none; --proposals selects it.
    let out = run_cli(&ws.ws, &["proposals", "list"]);
    assert_ok(&out, "default proposals list");
    assert_eq!(out.stdout.trim(), "no proposals");
    let out = run_cli(&ws.ws, &["proposals", "list", "--proposals", &proposals_custom.display().to_string()]);
    assert_ok(&out, "custom proposals list");
    assert!(out.stdout.contains("p-s-ctx-1\tpending\tagent:drafter"));
}

#[test]
fn cli_script_preview_propose_accept_auto_and_agent_policy() {
    let ws = temp_ws();
    let loop_arg = loop_s();
    let script = ws.ws.join("three.rhai");
    write_file(
        &script,
        r#"
let n = 0;
for i in 0..3 {
    let r = commit("drawing.line.create", #{ layer: "curves", a_um: [0, i * 1000], b_um: [10000, i * 1000] });
    if r.ok { n += 1; }
}
print("committed " + n);
n
"#,
    );
    let script_s = script.display().to_string();
    let base_args = |extra: &[&str]| -> Vec<String> {
        let mut v: Vec<String> = vec![
            "script".into(), "--file".into(), script_s.clone(), "--plan".into(), "plan.scarpa".into(), "--loop-exe".into(), loop_arg.clone(),
        ];
        v.extend(extra.iter().map(|s| s.to_string()));
        v
    };
    let run = |extra: &[&str]| -> CliOut {
        let argv = base_args(extra);
        let refs: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
        run_cli(&ws.ws, &refs)
    };

    // 1. Default policy confirm: one proposal for the loop, plan unchanged.
    let before = plan_sha(&ws.plan);
    let out = run(&["--name", "three", "--session", "s-script"]);
    assert_ok(&out, "script propose");
    assert!(out.stdout.starts_with("committed 3\n"), "{}", out.stdout);
    assert!(out.stdout.contains("[proposal] p-s-script-1 pending — 3 command(s): drawing.line.create × 3"), "{}", out.stdout);
    assert!(out.stdout.contains("plan file was NOT changed"), "{}", out.stdout);
    assert_eq!(before, plan_sha(&ws.plan));
    let proj: Value = read_json(&proposals_path(&ws.ws));
    assert_eq!(proj["proposals"].as_array().unwrap().len(), 1);
    assert_eq!(proj["proposals"][0]["commands"].as_array().unwrap().len(), 3);
    assert_eq!(proj["proposals"][0]["actor"], "script:three");
    assert_eq!(proj["proposals"][0]["actor_kind"], "script");
    assert_eq!(proj["proposals"][0]["base_sha256"], before);

    // 2. Accept through the CLI: executes with script actor provenance.
    let out = run_cli(&ws.ws, &["proposals", "accept", "p-s-script-1", "--loop-exe", &loop_arg]);
    assert_ok(&out, "accept script proposal");
    assert!(out.stdout.contains("accepted p-s-script-1 by human:cli — actor script:three, 3 command(s)"), "{}", out.stdout);
    let after_accept = plan_sha(&ws.plan);
    assert_ne!(before, after_accept);
    let proj: Value = read_json(&proposals_path(&ws.ws));
    let acc = &proj["proposals"][0]["accepted"];
    assert_eq!(acc["result"]["results"][0]["actor"], json!({"kind": "script", "id": "three"}));
    let report = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), std::time::Duration::from_secs(10), None)
        .report(&ws.plan)
        .unwrap();
    assert!(report.contains("entities total=15 confirmed=15 proposed=0"), "{report}");
    assert!(report.contains("lines=3"), "{report}");

    // 3. --preview: commits refused typed inside the script, no proposal, exit 0.
    let out = run(&["--name", "three", "--session", "s-preview", "--preview"]);
    assert_ok(&out, "script preview");
    assert!(out.stdout.starts_with("committed 0\n"), "{}", out.stdout);
    assert!(out.stdout.contains("[done] ok —"), "{}", out.stdout);
    assert!(out.stdout.contains("no commits"), "{}", out.stdout);
    assert_eq!(after_accept, plan_sha(&ws.plan));
    assert_eq!(read_json(&proposals_path(&ws.ws))["proposals"].as_array().unwrap().len(), 1);

    // 4. --permissions auto with an explicit allowlist executes directly.
    let out = run(&["--name", "three", "--session", "s-auto", "--permissions", "auto", "--allow-command", "drawing.line.create"]);
    assert_ok(&out, "script auto");
    assert!(out.stdout.starts_with("committed 3\n"), "{}", out.stdout);
    assert!(out.stdout.contains("[commit] auto 3 batch(es) committed"), "{}", out.stdout);
    let after_auto = plan_sha(&ws.plan);
    assert_ne!(after_accept, after_auto);
    let report = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), std::time::Duration::from_secs(10), None)
        .report(&ws.plan)
        .unwrap();
    assert!(report.contains("entities total=18 confirmed=18 proposed=0"), "{report}");
    assert!(report.contains("lines=6"), "{report}");
    assert_eq!(read_json(&proposals_path(&ws.ws))["proposals"].as_array().unwrap().len(), 1, "auto creates no proposal");
    let records = audit_records(&audit_path(&ws.ws));
    assert_eq!(records.iter().filter(|r| r["event"] == "commit" && r["actor"] == "script:three").count(), 3);

    // 5. --agent drafter (code_mode true, confirm): policy comes from the spec; proposal is an agent proposal.
    let out = run(&["--name", "three", "--agent", "drafter", "--session", "s-agent-script"]);
    assert_ok(&out, "script with --agent drafter");
    assert!(out.stdout.contains("[proposal] p-s-agent-script-2 pending — 3 command(s)"), "{}", out.stdout);
    assert_eq!(after_auto, plan_sha(&ws.plan));
    let proj: Value = read_json(&proposals_path(&ws.ws));
    let p = proj["proposals"].as_array().unwrap().last().unwrap();
    assert_eq!(p["actor"], "agent:drafter");
    assert_eq!(p["actor_kind"], "agent");
    assert_eq!(p["source"], "script");

    // 6. --json output is one parseable object.
    let out = run(&["--name", "three", "--session", "s-json", "--preview", "--json"]);
    assert_ok(&out, "script --json");
    let content: Value = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(content["ok"], true);
    assert_eq!(content["output"], "committed 0\n");
    assert_eq!(content["value"], 0);
    assert!(content["proposals_path"].as_str().unwrap().ends_with("proposals.json"));
    assert!(content["audit_path"].as_str().unwrap().ends_with("audit.jsonl"));
    assert!(content["script_id"].as_str().unwrap().starts_with("three#"));

    // 7. CLI policy errors are usage (exit 2).
    usage_err(&run(&["--permissions", "auto"]), "auto without allowlist");
    usage_err(&run(&["--permissions", "auto", "--allow-command", "drawing.erase"]), "destructive allowlist");
    usage_err(&run(&["--permissions", "auto", "--allow-command", "sheet.viewport.delete"]), "destructive allowlist 2");
    usage_err(&run(&["--permissions", "auto", "--allow-command", "drawing.ghost"]), "unknown allowlist command");
    usage_err(&run(&["--allow-command", "drawing.line.create"]), "allow-command without auto");
    usage_err(&run(&["--preview", "--propose"]), "preview and propose");
    usage_err(&run(&["--agent", "drafter", "--preview"]), "agent with preview");
    usage_err(&run(&["--agent", "drafter", "--permissions", "never"]), "agent with permissions");
    usage_err(&run(&["--permissions", "sometimes"]), "bad permissions value");
    usage_err(&run(&["--name", "bad name"]), "bad name");

    // 8. --agent checker has code_mode false: refused typed.
    let out = run(&["--name", "three", "--agent", "checker", "--session", "s-nope"]);
    typed_err(&out, "checker", "PermissionDenied");
}

#[test]
fn cli_script_runtime_and_loop_failures_are_typed() {
    let ws = temp_ws();
    let loop_arg = loop_s();

    // Runtime error in the script: exit 1, typed stderr, no proposal.
    let bad = ws.ws.join("bad.rhai");
    write_file(&bad, "throw \"bad input 42\";\n");
    let out = run_cli(&ws.ws, &["script", "--file", &bad.display().to_string(), "--plan", "plan.scarpa", "--loop-exe", &loop_arg, "--name", "bad"]);
    let err = typed_err(&out, "bad.rhai", "ScriptError");
    assert!(err.contains("bad input 42"), "{err}");
    assert!(!proposals_path(&ws.ws).exists() || read_json(&proposals_path(&ws.ws))["proposals"].as_array().unwrap().is_empty());

    // Infinite loop stopped by --max-ops.
    let inf = ws.ws.join("inf.rhai");
    write_file(&inf, "let x = 0; loop { x += 1; }\n");
    let out = run_cli(&ws.ws, &["script", "--file", &inf.display().to_string(), "--plan", "plan.scarpa", "--loop-exe", &loop_arg, "--name", "inf", "--max-ops", "5000"]);
    let err = typed_err(&out, "plan.scarpa", "BudgetExceeded");
    assert!(err.contains("operation budget"), "{err}");
    assert!(out.stdout.trim().is_empty(), "no partial stdout: {}", out.stdout);

    // Timeout via --timeout-ms.
    let out = run_cli(&ws.ws, &["script", "--file", &inf.display().to_string(), "--plan", "plan.scarpa", "--loop-exe", &loop_arg, "--name", "inf", "--max-ops", "10000000", "--timeout-ms", "120"]);
    let err = typed_err(&out, "plan.scarpa", "Timeout");
    assert!(err.contains("time budget"), "{err}");

    // Missing script file and missing plan.
    let out = run_cli(&ws.ws, &["script", "--file", "missing.rhai", "--plan", "plan.scarpa", "--loop-exe", &loop_arg]);
    typed_err(&out, "missing.rhai", "Io");
    let ok = ws.ws.join("ok.rhai");
    write_file(&ok, "1 + 1");
    let out = run_cli(&ws.ws, &["script", "--file", &ok.display().to_string(), "--plan", "missing.scarpa", "--loop-exe", &loop_arg]);
    typed_err(&out, "missing.scarpa", "Io");

    // A script that queues a commit and then fails leaves no proposal behind and exits 1.
    let half = ws.ws.join("half.rhai");
    write_file(
        &half,
        "let r = commit(\"drawing.line.create\", #{ layer: \"curves\", a_um: [0,0], b_um: [1000,0] });\nif !r.ok { throw \"no\"; }\nthrow \"failed after queue\";\n",
    );
    let before = plan_sha(&ws.plan);
    let out = run_cli(&ws.ws, &["script", "--file", &half.display().to_string(), "--plan", "plan.scarpa", "--loop-exe", &loop_arg, "--name", "half", "--session", "s-half"]);
    let err = typed_err(&out, "half.rhai", "ScriptError");
    assert!(err.contains("failed after queue"), "{err}");
    assert_eq!(before, plan_sha(&ws.plan));
    // No proposal was recorded (the store file is only written when a proposal is added).
    if proposals_path(&ws.ws).exists() {
        let proj = read_json(&proposals_path(&ws.ws));
        assert!(proj["proposals"].as_array().unwrap().is_empty());
    }
    let records = audit_records(&audit_path(&ws.ws));
    assert!(records.iter().any(|r| r["event"] == "script_end" && r["ok"] == false));
    assert!(!records.iter().any(|r| r["event"] == "proposal"));
}

#[test]
fn cli_proposals_empty_list_and_usage_errors_and_auto_allowlist_batch_refusal() {
    let ws = temp_ws();
    let out = run_cli(&ws.ws, &["proposals", "list"]);
    assert_ok(&out, "empty proposals list");
    assert_eq!(out.stdout, "no proposals\n");
    let out = run_cli(&ws.ws, &["proposals", "list", "--json"]);
    assert_ok(&out, "empty proposals list --json");
    assert_eq!(serde_json::from_str::<Value>(&out.stdout).unwrap()["proposals"], json!([]));
    usage_err(&run_cli(&ws.ws, &["proposals"]), "proposals no subcommand");
    usage_err(&run_cli(&ws.ws, &["proposals", "frobnicate"]), "proposals unknown subcommand");
    usage_err(&run_cli(&ws.ws, &["proposals", "accept"]), "accept without id");
    usage_err(&run_cli(&ws.ws, &["proposals", "accept", "a", "b"]), "accept two ids");
    usage_err(&run_cli(&ws.ws, &["proposals", "list", "--bogus"]), "proposals list bad flag");
    let out = run_cli(&ws.ws, &["proposals", "accept", "p-nope-1", "--loop-exe", &loop_s()]);
    typed_err(&out, "proposals.json", "ProposalNotFound");

    // Auto policy: a script that also calls a non-allowlisted command refuses that call typed
    // inside the script; only allowlisted commands are written.
    let script = ws.ws.join("mixed.rhai");
    write_file(
        &script,
        r#"
let a = commit("drawing.line.create", #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] });
let b = commit("layer.create", #{ name: "not-allowed" });
print("a=" + a.ok + " b=" + b.ok + " bcode=" + b.error.code);
"#,
    );
    let out = run_cli(
        &ws.ws,
        &["script", "--file", &script.display().to_string(), "--plan", "plan.scarpa", "--loop-exe", &loop_s(), "--name", "mixed", "--permissions", "auto", "--allow-command", "drawing.line.create", "--session", "s-mixed"],
    );
    assert_ok(&out, "script auto mixed");
    assert!(out.stdout.contains("a=true b=false bcode=PermissionDenied"), "{}", out.stdout);
    assert!(out.stdout.contains("[commit] auto 1 batch(es) committed"), "{}", out.stdout);
    let report = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), std::time::Duration::from_secs(10), None)
        .report(&ws.plan)
        .unwrap();
    assert!(report.contains("entities total=13 confirmed=13 proposed=0"), "{report}");
    assert!(!report.contains("not-allowed"), "{report}");
}

#[test]
fn cli_allow_commit_never_accepts_proposals_from_a_failed_run() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    // A token-budget failure after turn 1 queued a proposal: the run ends BudgetExceeded
    // (exit 1) and --allow-commit must NOT accept the pending proposal.
    let agent_dir = ws.ws.join("allow-agents");
    let mut spec = base_spec("budget-cli");
    spec["permissions"]["max_tokens_per_run"] = json!(500);
    write_json(&agent_dir.join("budget-cli.json"), &spec);
    let scen = ws.ws.join("budget-scenario.json");
    write_json(
        &scen,
        &json!({
            "schema": "scarpa.agent.mock/1",
            "usage": { "prompt_tokens": 600, "completion_tokens": 400, "total_tokens": 1000 },
            "turns": [
                { "text": "Proposing a line.", "tool_calls": [
                    { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [50000, 0], "mode": "commit" } }
                ] },
                { "text": "never reached", "tool_calls": [] }
            ]
        }),
    );
    let loop_arg = loop_s();
    let out = run_cli(
        &ws.ws,
        &[
            "run", "--agent", "budget-cli", "--plan", "plan.scarpa", "--prompt", "Draw a line",
            "--scenario", &scen.display().to_string(), "--loop-exe", &loop_arg, "--session", "s-allow-fail",
            "--agents-dir", &agent_dir.display().to_string(), "--allow-commit",
        ],
    );
    assert_eq!(out.code, Some(1), "failed run must exit 1\nstdout:\n{}\nstderr:\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("[done] failed stop=BudgetExceeded"), "{}", out.stdout);
    assert!(
        out.stdout.contains("[allow-commit] skipped: run did not complete successfully (stop=BudgetExceeded)"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("p-s-allow-fail-1"), "{}", out.stdout);
    assert!(!out.stdout.contains("[accepted]"), "a failed run must not print an acceptance: {}", out.stdout);
    assert!(out.stderr.contains("BudgetExceeded"), "{}", out.stderr);
    assert_eq!(before, plan_sha(&ws.plan), "a failed run with --allow-commit must leave the plan untouched");
    let proj: Value = read_json(&proposals_path(&ws.ws));
    assert_eq!(proj["proposals"][0]["id"], "p-s-allow-fail-1");
    assert_eq!(proj["proposals"][0]["state"], "pending", "proposal stays pending for explicit decision");
    let records = audit_records(&audit_path(&ws.ws));
    assert!(
        !records.iter().any(|r| r["event"] == "proposal_accepted" || r["event"] == "proposal_accept_failed"),
        "no accept attempt may be made for an ineligible run"
    );

    // JSONL mode: the skip is a typed JSON line; exit still 1 and nothing accepted.
    let ws_jsonl = temp_ws();
    let before_j = plan_sha(&ws_jsonl.plan);
    let agent_dir_j = ws_jsonl.ws.join("allow-agents");
    write_json(&agent_dir_j.join("budget-cli.json"), &spec);
    let scen_j = ws_jsonl.ws.join("budget-scenario.json");
    std::fs::copy(&scen, &scen_j).unwrap();
    let out = run_cli(
        &ws_jsonl.ws,
        &[
            "run", "--agent", "budget-cli", "--plan", "plan.scarpa", "--prompt", "Draw a line",
            "--scenario", &scen_j.display().to_string(), "--loop-exe", &loop_arg, "--session", "s-allow-fail",
            "--agents-dir", &agent_dir_j.display().to_string(), "--allow-commit", "--jsonl",
        ],
    );
    assert_eq!(out.code, Some(1), "{}", out.stderr);
    let events: Vec<Value> = out.stdout.lines().map(|l| serde_json::from_str::<Value>(l).expect("jsonl")).collect();
    let skip = events
        .iter()
        .find(|e| e["type"] == "allow_commit_skipped")
        .expect("allow_commit_skipped event");
    assert_eq!(skip["stop_reason"], "BudgetExceeded");
    assert_eq!(skip["plan_changed"], false);
    assert_eq!(skip["pending_proposals"], json!(["p-s-allow-fail-1"]));
    assert!(!events.iter().any(|e| e["type"] == "accepted"));
    assert_eq!(before_j, plan_sha(&ws_jsonl.plan));

    // The same pending proposal can still be accepted explicitly (a human decision).
    let out = run_cli(&ws.ws, &["proposals", "accept", "p-s-allow-fail-1", "--loop-exe", &loop_arg, "--approver", "human:explicit"]);
    assert_ok(&out, "explicit accept");
    assert_ne!(before, plan_sha(&ws.plan));
    let proj: Value = read_json(&proposals_path(&ws.ws));
    assert_eq!(proj["proposals"][0]["state"], "accepted");
    assert_eq!(proj["proposals"][0]["accepted"]["approver"], "human:explicit");
}

#[test]
fn cli_mock_scenario_paths_from_model_config_are_confined_to_the_workspace() {
    let ws = temp_ws();
    let loop_arg = loop_s();
    let before = plan_sha(&ws.plan);
    // 1. model.model with `..` is refused at spec load (InvalidSpec), even before any file read.
    let trav_dir = ws.ws.join("trav-agents");
    let mut trav = base_spec("trav");
    trav["model"] = json!({ "provider": "mock", "model": "../outside-scenario.json" });
    write_json(&trav_dir.join("trav.json"), &trav);
    let trav_s = trav_dir.display().to_string();
    let out = run_cli(&ws.ws, &["list", "--agents-dir", &trav_s]);
    let err = typed_err(&out, "trav.json", "InvalidSpec");
    assert!(err.contains("model.model"), "{err}");
    let out = run_cli(
        &ws.ws,
        &["run", "--agent", "trav", "--plan", "plan.scarpa", "--prompt", "x", "--loop-exe", &loop_arg, "--agents-dir", &trav_s],
    );
    let err = typed_err(&out, "plan.scarpa", "InvalidSpec");
    assert!(err.contains("model.model"), "{err}");
    assert_eq!(before, plan_sha(&ws.plan));

    // 2. A plain workspace-relative scenario file named in model.model still works.
    let scen = scenario(
        json!([
            { "text": "Proposing.", "tool_calls": [
                { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [50000, 0], "mode": "commit" } }
            ] },
            { "text": "Done.", "tool_calls": [] }
        ]),
        "",
    );
    write_json(&ws.ws.join("scenarios").join("demo.json"), &scen);
    let mut local = base_spec("local-scen");
    local["model"] = json!({ "provider": "mock", "model": "scenarios/demo.json" });
    write_json(&ws.ws.join("agents").join("local-scen.json"), &local);
    let out = run_cli(
        &ws.ws,
        &["run", "--agent", "local-scen", "--plan", "plan.scarpa", "--prompt", "Draw", "--loop-exe", &loop_arg, "--session", "s-local-scen"],
    );
    assert_ok(&out, "workspace-relative scenario in model.model");
    assert!(out.stdout.contains("[proposal] p-s-local-scen-1 pending"), "{}", out.stdout);
    assert_eq!(before, plan_sha(&ws.plan));

    // 3. A symlinked scenario file inside the workspace that resolves outside is not read.
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("outside.json");
    write_json(&target, &scen);
    let link = ws.ws.join("link-scenario.json");
    let made = make_file_symlink(&link, &target);
    if made && std::fs::symlink_metadata(&link).map(|md| scarpa_agent::sensor::is_link_like(&md)).unwrap_or(false) {
        let mut linked = base_spec("link-scen");
        linked["model"] = json!({ "provider": "mock", "model": "link-scenario.json" });
        write_json(&ws.ws.join("agents").join("link-scen.json"), &linked);
        let out = run_cli(
            &ws.ws,
            &["run", "--agent", "link-scen", "--plan", "plan.scarpa", "--prompt", "Draw", "--loop-exe", &loop_arg, "--session", "s-link-scen"],
        );
        let err = typed_err(&out, "plan.scarpa", "ProviderConfig");
        assert!(err.contains("scenario"), "{err}");
        assert_eq!(before, plan_sha(&ws.plan));
    } else {
        eprintln!("file symlinks unavailable on this host; linked-scenario check skipped (documented)");
    }
}

#[test]
fn cli_read_false_run_jsonl_and_human_carry_no_plan_hash_or_summary() {
    let ws = temp_ws();
    // Garbage plan bytes: a read=false run must never read them (and still succeeds).
    write_file(&ws.plan, "this is not a plan file at all");
    let hash = plan_sha(&ws.plan);
    let short = hash[..12].to_string();
    let agent_dir = ws.ws.join("blind-agents");
    write_json(&agent_dir.join("blind.json"), &{
        let mut v = base_spec("blind");
        v["permissions"] = json!({"read": false, "preview": false, "commit": "never", "max_commands_per_run": 1, "max_script_ops": 1, "timeout_ms": 10000});
        v["tools"] = json!({"commands": [], "queries": ["commands"], "sensors": [], "code_mode": false});
        v
    });
    let scen = ws.ws.join("blind-scen.json");
    write_json(
        &scen,
        &scenario(json!([{ "text": "Blind done.", "tool_calls": [ { "name": "commands", "args": {} } ] }]), ""),
    );
    let loop_arg = loop_s();
    let agents = agent_dir.display().to_string();
    let scen_s = scen.display().to_string();
    let forbidden_common = [hash.as_str(), short.as_str(), "plan_before_sha256", "plan_after_sha256", "ui0-curves-demo", "DERIVED", "this is not a plan"];

    // JSONL: the Done summary has no plan hash fields at all; nothing in stdout/stderr leaks.
    let out = run_cli(
        &ws.ws,
        &["run", "--agent", "blind", "--plan", "plan.scarpa", "--prompt", "Look blindly", "--scenario", &scen_s, "--loop-exe", &loop_arg, "--agents-dir", &agents, "--session", "s-blind-cli", "--jsonl"],
    );
    assert_ok(&out, "blind JSONL run");
    let events: Vec<Value> = out.stdout.lines().map(|l| serde_json::from_str::<Value>(l).expect("jsonl")).collect();
    let done = events.iter().find(|e| e["type"] == "done").expect("done event");
    assert_eq!(done["ok"], true, "{done}");
    let summary = done["summary"].as_object().unwrap();
    assert!(!summary.contains_key("plan_before_sha256"), "Done JSONL carries plan_before_sha256: {done}");
    assert!(!summary.contains_key("plan_after_sha256"), "Done JSONL carries plan_after_sha256: {done}");
    assert_eq!(summary["plan_changed"], false);
    for hay in [&out.stdout, &out.stderr] {
        for forbidden in forbidden_common {
            assert!(!hay.contains(forbidden), "JSONL CLI output leaked `{forbidden}`");
        }
    }

    // Human summary: plan_changed=no, no hash line, no plan/report content.
    let out = run_cli(
        &ws.ws,
        &["run", "--agent", "blind", "--plan", "plan.scarpa", "--prompt", "Look blindly", "--scenario", &scen_s, "--loop-exe", &loop_arg, "--agents-dir", &agents, "--session", "s-blind-human"],
    );
    assert_ok(&out, "blind human run");
    assert!(out.stdout.contains("[done] ok stop=completed"), "{}", out.stdout);
    assert!(out.stdout.contains("plan_changed=no"), "{}", out.stdout);
    for hay in [&out.stdout, &out.stderr] {
        for forbidden in forbidden_common {
            assert!(!hay.contains(forbidden), "human CLI output leaked `{forbidden}`: {hay}");
        }
    }

    // Add an explicit CLI accept-plan confinement check: a stored proposal.plan that is
    // tampered outside the store workspace is refused without --plan, then accepted with --plan.
    let ws2 = temp_ws();
    let before2 = plan_sha(&ws2.plan);
    let scen2 = single_scenario(&ws2, "single.json", "curves", 0);
    let out = run_cli(
        &ws2.ws,
        &["run", "--agent", "drafter", "--plan", "plan.scarpa", "--prompt", "One line", "--scenario", &scen2.display().to_string(), "--loop-exe", &loop_arg, "--session", "s-cli-planpath"],
    );
    assert_ok(&out, "drafter run for plan-path test");
    let outside = tempfile::tempdir().unwrap();
    let outside_plan = outside.path().join("other.scarpa");
    std::fs::copy(&ws2.plan, &outside_plan).unwrap();
    let outside_before = plan_sha(&outside_plan);
    let mut store_json: Value = read_json(&proposals_path(&ws2.ws));
    store_json["proposals"][0]["plan"] = json!(outside_plan.display().to_string());
    write_json(&proposals_path(&ws2.ws), &store_json);
    let out = run_cli(&ws2.ws, &["proposals", "accept", "p-s-cli-planpath-1", "--loop-exe", &loop_arg]);
    let err = typed_err(&out, "other.scarpa", "ProposalInvalid");
    assert!(err.contains("proposal.plan"), "{err}");
    assert_eq!(before2, plan_sha(&ws2.plan), "workspace plan untouched");
    assert_eq!(outside_before, plan_sha(&outside_plan), "outside plan untouched");
    // Explicit --plan override (workspace plan) is accepted as the human's choice.
    let out = run_cli(&ws2.ws, &["proposals", "accept", "p-s-cli-planpath-1", "--plan", "plan.scarpa", "--loop-exe", &loop_arg]);
    assert_ok(&out, "explicit --plan override accept");
    assert_ne!(before2, plan_sha(&ws2.plan));
    assert_eq!(outside_before, plan_sha(&outside_plan), "override never writes the tampered stored path");
}

/// Create a file symlink where the host allows it: `cmd /C mklink` first on Windows (plus the
/// std fallback), plain `symlink` on Unix. Returns true only when the link exists and is
/// recognised as link-like.
fn make_file_symlink(link: &std::path::Path, target: &std::path::Path) -> bool {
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
                return std::fs::symlink_metadata(link)
                    .map(|md| scarpa_agent::sensor::is_link_like(&md))
                    .unwrap_or(false);
            }
        }
        std::os::windows::fs::symlink_file(target, link).is_ok()
            && std::fs::symlink_metadata(link)
                .map(|md| scarpa_agent::sensor::is_link_like(&md))
                .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
            && std::fs::symlink_metadata(link)
                .map(|md| scarpa_agent::sensor::is_link_like(&md))
                .unwrap_or(false)
    }
}
