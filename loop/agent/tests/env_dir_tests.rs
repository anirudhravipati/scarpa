//! Environment-directory discovery: `SCARPA_AGENTS_DIR` and `SCARPA_BUILTIN_AGENTS_DIR`.
//! Kept in its own test binary because it mutates process environment variables.

mod common;

use common::*;
use scarpa_agent::registry::{workspace_registry_options, AgentRegistry, RegistryOptions};
use serde_json::json;
use std::env;

#[test]
fn scarpa_agents_dir_and_builtin_override_are_honoured() {
    let ws = temp_ws();
    let env_dir = ws.ws.join("env-agents");
    let mut custom = base_spec("env-agent");
    custom["name"] = json!("Env Agent");
    custom["tools"]["commands"] = json!([]);
    custom["permissions"]["commit"] = json!("never");
    custom["permissions"]["preview"] = json!(false);
    custom["permissions"]["max_commands_per_run"] = json!(1);
    custom["permissions"]["max_script_ops"] = json!(1);
    write_json(&env_dir.join("env-agent.json"), &custom);

    let cat = catalog();

    // Without the env var, a workspace with no agents dir has only built-ins.
    env::remove_var("SCARPA_AGENTS_DIR");
    env::remove_var("SCARPA_BUILTIN_AGENTS_DIR");
    let opts = workspace_registry_options(&ws.ws, &[]);
    let reg = AgentRegistry::load(&opts, &cat).unwrap();
    assert_eq!(reg.list().len(), 3);
    assert!(reg.get("env-agent").is_none());

    // SCARPA_AGENTS_DIR contributes its specs; the env dir is required to exist.
    env::set_var("SCARPA_AGENTS_DIR", &env_dir);
    let opts = workspace_registry_options(&ws.ws, &[]);
    let reg = AgentRegistry::load(&opts, &cat).unwrap();
    assert_eq!(reg.list().len(), 4);
    assert_eq!(reg.get("env-agent").unwrap().name, "Env Agent");
    env::set_var("SCARPA_AGENTS_DIR", ws.ws.join("missing-env-dir"));
    let err = AgentRegistry::load(&workspace_registry_options(&ws.ws, &[]), &cat).unwrap_err();
    assert_eq!(err.code, "Io");
    assert!(err.message.contains("missing-env-dir"));
    env::remove_var("SCARPA_AGENTS_DIR");

    // SCARPA_BUILTIN_AGENTS_DIR replaces the built-in directory; an empty one is refused.
    let fake_builtin = ws.ws.join("fake-builtin");
    write_json(&fake_builtin.join("only.json"), &{
        let mut v = custom.clone();
        v["id"] = json!("only-builtin");
        v
    });
    env::set_var("SCARPA_BUILTIN_AGENTS_DIR", &fake_builtin);
    let reg = AgentRegistry::load(
        &RegistryOptions {
            builtin_dir: None,
            include_builtin: true,
            user_dirs: vec![],
        },
        &cat,
    )
    .unwrap();
    assert_eq!(reg.list().len(), 1);
    assert_eq!(reg.list()[0].id, "only-builtin");
    let empty = ws.ws.join("empty-builtin");
    std::fs::create_dir_all(&empty).unwrap();
    env::set_var("SCARPA_BUILTIN_AGENTS_DIR", &empty);
    let err = AgentRegistry::load(
        &RegistryOptions {
            builtin_dir: None,
            include_builtin: true,
            user_dirs: vec![],
        },
        &cat,
    )
    .unwrap_err();
    assert!(err.message.contains("contains no *.json"));
    env::remove_var("SCARPA_BUILTIN_AGENTS_DIR");
}
