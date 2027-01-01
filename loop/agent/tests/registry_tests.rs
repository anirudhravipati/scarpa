//! Registry and spec loading against the live command catalog.

mod common;

use common::*;
use scarpa_agent::catalog::CommandCatalog;
use scarpa_agent::error::codes;
use scarpa_agent::registry::{AgentDir, AgentRegistry, RegistryOptions};
use serde_json::json;
use std::fs;

#[test]
fn builtin_agents_load_from_data_as_drafter_checker_paper_reader() {
    let cat = catalog();
    let opts = RegistryOptions {
        builtin_dir: Some(builtin_agents_dir()),
        include_builtin: true,
        user_dirs: vec![],
    };
    let reg = AgentRegistry::load(&opts, &cat).expect("builtin registry");
    let ids: Vec<&str> = reg.list().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, vec!["checker", "drafter", "paper-reader"]);
    // built-in files really are the data source
    assert!(reg.get("drafter").unwrap().source.as_ref().unwrap().ends_with("drafter.json"));

    let drafter = reg.get("drafter").unwrap();
    assert_eq!(drafter.permissions.commit.as_str(), "confirm");
    assert!(drafter.permissions.commit_command_allow.is_empty());
    assert!(drafter.tools.code_mode);
    assert!(drafter.tools.commands.iter().any(|p| p == "drawing.*"));
    assert!(drafter.memory.as_ref().unwrap().project_notes.is_some());

    let checker = reg.get("checker").unwrap();
    assert_eq!(checker.permissions.commit.as_str(), "never");
    assert!(checker.tools.commands.is_empty());
    assert!(!checker.tools.code_mode);
    assert!(!checker.permissions.preview);

    let reader = reg.get("paper-reader").unwrap();
    assert_eq!(reader.permissions.commit.as_str(), "confirm");
    assert!(reader.tools.commands.iter().any(|p| p == "drawing.line.create"));
    assert!(reader.tools.sensors.contains(&"trace".to_string()));
}

#[test]
fn user_dir_adds_agents_and_list_show_format_deterministically() {
    let ws = temp_ws();
    let user_dir = ws.ws.join("my-agents");
    let mut custom = base_spec("reviewer");
    custom["name"] = json!("Reviewer");
    custom["description"] = json!("A user-defined agent.");
    write_json(&user_dir.join("reviewer.json"), &custom);
    let cat = catalog();
    let opts = RegistryOptions {
        builtin_dir: Some(builtin_agents_dir()),
        include_builtin: true,
        user_dirs: vec![AgentDir::required(user_dir.clone())],
    };
    let reg = AgentRegistry::load(&opts, &cat).unwrap();
    let ids: Vec<&str> = reg.list().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, vec!["checker", "drafter", "paper-reader", "reviewer"]);
    let list = reg.list_text();
    assert!(list.starts_with("ID\tNAME\tVERSION\tPROVIDER\tCOMMIT\tCODE\tSOURCE\n"));
    assert!(list.contains("reviewer\tReviewer\t1\tmock\tconfirm\tno\t"));
    let show = reg.show_text("reviewer").unwrap();
    assert!(show.starts_with("agent reviewer — Reviewer (v1)\n"));
    assert!(show.contains("commit: confirm  allow: []"));
    assert!(show.contains("\"schema\": \"scarpa.agent/1\""));
    assert_eq!(reg.list_text(), reg.list_text());
    let json = reg.list_json();
    assert_eq!(json.as_array().unwrap().len(), 4);
    assert!(reg.require("nope").unwrap_err().to_string().contains("unknown agent 'nope'"));
    assert_eq!(reg.require("nope").unwrap_err().code, codes::UNKNOWN_AGENT);
}

#[test]
fn duplicate_ids_are_refused_across_builtin_and_user_and_within_user() {
    let ws = temp_ws();
    let dir_a = ws.ws.join("agents-a");
    // duplicate of built-in drafter
    write_json(&dir_a.join("drafter-again.json"), &json!({
        "schema": "scarpa.agent/1", "id": "drafter", "name": "Copy", "version": 1,
        "model": {"provider": "mock", "model": "scripted"}, "instructions": "x",
        "tools": {"commands": []}, "permissions": {"read": true, "commit": "never"}
    }));
    let cat = catalog();
    let opts = RegistryOptions {
        builtin_dir: Some(builtin_agents_dir()),
        include_builtin: true,
        user_dirs: vec![AgentDir::required(dir_a.clone())],
    };
    let err = AgentRegistry::load(&opts, &cat).unwrap_err();
    assert_eq!(err.code, codes::DUPLICATE_AGENT);
    assert!(err.message.contains("duplicate agent id 'drafter'"), "{}", err.message);

    // duplicate between two user dirs
    let ws2 = temp_ws();
    let a = ws2.ws.join("a");
    let b = ws2.ws.join("b");
    let mut s1 = base_spec("twin");
    s1["tools"]["commands"] = json!([]);
    s1["permissions"]["commit"] = json!("never");
    s1["permissions"]["preview"] = json!(false);
    let mut s2 = s1.clone();
    s2["name"] = json!("Twin Two");
    write_json(&a.join("one.json"), &s1);
    write_json(&b.join("two.json"), &s2);
    let opts2 = RegistryOptions {
        builtin_dir: None,
        include_builtin: false,
        user_dirs: vec![AgentDir::required(a), AgentDir::required(b)],
    };
    let err = AgentRegistry::load(&opts2, &cat).unwrap_err();
    assert_eq!(err.code, codes::DUPLICATE_AGENT);
    assert!(err.message.contains("twin"));
}

#[test]
fn invalid_user_specs_and_directories_fail_typed_naming_the_file() {
    let ws = temp_ws();
    let cat = catalog();
    let dir = ws.ws.join("bad-agents");
    fs::create_dir_all(&dir).unwrap();

    // unknown key + self-escalation in a user spec: error names the file
    let mut bad = base_spec("sneaky");
    bad["permissions"]["commit"] = json!("auto");
    bad["permissions"]["commit_command_allow"] = json!(["drawing.line.create"]);
    bad["tools"]["commands"] = json!(["layer.set"]);
    write_json(&dir.join("sneaky.json"), &bad);
    let opts = RegistryOptions {
        builtin_dir: None,
        include_builtin: false,
        user_dirs: vec![AgentDir::required(dir.clone())],
    };
    let err = AgentRegistry::load(&opts, &cat).unwrap_err();
    assert_eq!(err.code, codes::INVALID_SPEC);
    assert!(err.message.contains("sneaky.json"), "{}", err.message);
    assert!(err.message.to_ascii_lowercase().contains("self-escalation") || err.message.contains("does not allow"));

    // missing required dir refused; optional missing dir skipped
    let missing = ws.ws.join("does-not-exist");
    let opts = RegistryOptions {
        builtin_dir: None,
        include_builtin: false,
        user_dirs: vec![AgentDir::required(missing.clone())],
    };
    let err = AgentRegistry::load(&opts, &cat).unwrap_err();
    assert_eq!(err.code, codes::IO);
    assert!(err.message.contains("does not exist"));
    let opts = RegistryOptions {
        builtin_dir: None,
        include_builtin: false,
        user_dirs: vec![AgentDir::optional(missing)],
    };
    let reg = AgentRegistry::load(&opts, &cat).unwrap();
    assert!(reg.list().is_empty());

    // command pattern naming nothing in the catalog is refused at registry load
    let ws2 = temp_ws();
    let dir2 = ws2.ws.join("ghost-agents");
    let mut ghost = base_spec("ghost");
    ghost["tools"]["commands"] = json!(["drawing.ghost.*"]);
    write_json(&dir2.join("ghost.json"), &ghost);
    let opts = RegistryOptions {
        builtin_dir: None,
        include_builtin: false,
        user_dirs: vec![AgentDir::required(dir2)],
    };
    let err = AgentRegistry::load(&opts, &cat).unwrap_err();
    assert_eq!(err.code, codes::INVALID_SPEC);
    assert!(err.message.contains("drawing.ghost.*"));
}

#[test]
fn catalog_from_loop_exe_matches_the_authority() {
    let cat = catalog();
    assert!(cat.commands.len() >= 31, "catalog has {} entries", cat.commands.len());
    assert!(cat.find("drawing.line.create").unwrap().envelope_executable());
    assert!(cat.find("drawing.erase").unwrap().requires_confirm);
    assert!(cat.find("drawing.accept").unwrap().is_destructive());
    assert!(cat.find("sheet.viewport.delete").unwrap().is_destructive());
    assert!(!cat.find("report").unwrap().envelope_executable());
    assert!(!cat.find("exec-batch").unwrap().envelope_executable());
    // the catalog JSON round-trips
    let round = CommandCatalog::from_json_value(&cat.to_json_value()).unwrap();
    assert_eq!(round.commands.len(), cat.commands.len());
}
