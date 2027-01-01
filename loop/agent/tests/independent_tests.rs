//! Independent contract-derived tests for the agent SDK (test/property pod; written without
//! reference to the implementation's own test assertions, from `docs/paper-loop/agent-sdk.md`
//! and the review findings). Fixtures: real `build/scarpa-loop.exe`, real plan fixture copies.

mod common;

use common::*;
use scarpa_agent::audit::{AuditDraft, AuditLog, AUDIT_SCHEMA};
use scarpa_agent::catalog::CommandCatalog;
use scarpa_agent::codemode::{run_script, MAX_SCRIPT_OUTPUT_BYTES, MAX_SCRIPT_SOURCE_BYTES};
use scarpa_agent::context::{build_context, render_context_bounded, SessionContext, MAX_CONTEXT_BYTES};
use scarpa_agent::error::codes;
use scarpa_agent::glob::{pattern_matches, validate_pattern};
use scarpa_agent::proposals::{
    agent_state_dir, default_audit_path, default_proposals_path, Proposal, ProposalState,
    ProposalStore, ProposedCommand,
};
use scarpa_agent::provider::{
    CompletionRequest, CompletionResponse, ModelProvider, ToolCall,
};
use scarpa_agent::spec::{
    is_destructive_name, is_env_var_name, is_relative_confined_path, is_token, AgentSpec,
    CommitMode, Permissions, AGENT_SCHEMA,
};
use scarpa_agent::tools::{build_tool_surface, ToolKind, ToolSpec};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

fn shared_catalog() -> Arc<CommandCatalog> {
    static CATALOG: OnceLock<Arc<CommandCatalog>> = OnceLock::new();
    CATALOG
        .get_or_init(|| Arc::new(CommandCatalog::load_from_exe(&loop_exe()).expect("catalog")))
        .clone()
}

/// Parse + validate against the shared live catalog (one subprocess for the whole test binary).
fn checked_spec(v: &Value) -> AgentSpec {
    let spec = AgentSpec::from_value(v).expect("spec syntax");
    spec.validate_against(&shared_catalog()).expect("spec against catalog");
    spec
}

fn invalid(v: &Value) -> scarpa_agent::AgentError {
    let err = AgentSpec::from_value(v).expect_err("spec should be refused");
    assert_eq!(err.code, codes::INVALID_SPEC, "expected InvalidSpec, got {err}");
    err
}

fn make_spec(id: &str, mutate: impl FnOnce(&mut Value)) -> AgentSpec {
    let mut v = base_spec(id);
    mutate(&mut v);
    checked_spec(&v)
}

fn tool_for(spec: &AgentSpec, name: &str) -> ToolSpec {
    build_tool_surface(spec, &shared_catalog())
        .expect("tool surface")
        .into_iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("tool {name} not in surface"))
}

fn json_lines(path: &Path) -> Vec<Value> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).expect("valid JSONL line"))
        .collect()
}

// ============================================================================
// Spec validation — adversarial inputs
// ============================================================================

#[test]
fn spec_refuses_non_objects_missing_fields_and_wrong_types_typed() {
    for root in [json!(null), json!([]), json!("spec"), json!(1), json!(true)] {
        invalid(&root);
    }
    let base = base_spec("types");
    for required in [
        "schema",
        "id",
        "name",
        "version",
        "model",
        "instructions",
        "tools",
        "permissions",
    ] {
        let mut v = base.clone();
        v.as_object_mut().unwrap().remove(required);
        let err = invalid(&v);
        assert!(
            err.message.contains(required) || required == "version",
            "error should name missing {required}: {}",
            err.message
        );
    }
    // description and context are optional with documented defaults.
    let mut v = base.clone();
    v.as_object_mut().unwrap().remove("description");
    v.as_object_mut().unwrap().remove("context");
    let spec = AgentSpec::from_value(&v).expect("description/context optional");
    assert_eq!(spec.description, "");
    assert_eq!(spec.context.report, true);
    assert_eq!(spec.context.selection, false);

    let bad_mutations: Vec<(&str, Box<dyn Fn(&mut Value)>)> = vec![
        ("schema wrong", Box::new(|v| v["schema"] = json!("scarpa.agent/2"))),
        ("schema number", Box::new(|v| v["schema"] = json!(1))),
        ("id number", Box::new(|v| v["id"] = json!(7))),
        ("name number", Box::new(|v| v["name"] = json!([]))),
        ("version float", Box::new(|v| v["version"] = json!(1.5))),
        ("version negative", Box::new(|v| v["version"] = json!(-1))),
        ("version zero", Box::new(|v| v["version"] = json!(0))),
        ("version string", Box::new(|v| v["version"] = json!("1"))),
        ("version over u32", Box::new(|v| v["version"] = json!(4_294_967_296u64))),
        ("instructions number", Box::new(|v| v["instructions"] = json!(3))),
        ("model null", Box::new(|v| v["model"] = json!(null))),
        ("tools array", Box::new(|v| v["tools"] = json!([]))),
        ("permissions string", Box::new(|v| v["permissions"] = json!("open"))),
        ("context array", Box::new(|v| v["context"] = json!([]))),
        ("memory array", Box::new(|v| v["memory"] = json!([]))),
        ("read string", Box::new(|v| v["permissions"]["read"] = json!("true"))),
        ("preview string", Box::new(|v| v["permissions"]["preview"] = json!("yes"))),
        ("commit uppercase", Box::new(|v| v["permissions"]["commit"] = json!("CONFIRM"))),
        ("commit unknown", Box::new(|v| v["permissions"]["commit"] = json!("sometimes"))),
        ("commit number", Box::new(|v| v["permissions"]["commit"] = json!(1))),
        ("tools.commands string", Box::new(|v| v["tools"]["commands"] = json!("drawing.*"))),
        ("tools.commands null", Box::new(|v| v["tools"]["commands"] = json!(null))),
        ("tools.commands non-string item", Box::new(|v| v["tools"]["commands"] = json!(["drawing.*", 2]))),
        ("tools.queries null item", Box::new(|v| v["tools"]["queries"] = json!([null]))),
        ("tools.code_mode string", Box::new(|v| v["tools"]["code_mode"] = json!("true"))),
        ("model provider unknown", Box::new(|v| v["model"]["provider"] = json!("anthropic"))),
        ("model model number", Box::new(|v| v["model"]["model"] = json!(4))),
        ("model temperature string", Box::new(|v| v["model"]["temperature"] = json!("0.1"))),
        ("model max_output_tokens negative", Box::new(|v| v["model"]["max_output_tokens"] = json!(-1))),
        ("allowlist string", Box::new(|v| v["permissions"]["commit_command_allow"] = json!("drawing.line.create"))),
    ];
    for (label, mutate) in bad_mutations {
        let mut v = base.clone();
        mutate(&mut v);
        let err = AgentSpec::from_value(&v)
            .err()
            .unwrap_or_else(|| panic!("case `{label}` must be refused"));
        assert_eq!(err.code, codes::INVALID_SPEC, "case `{label}`: {err}");
    }

    // Version u32::MAX is a valid positive integer.
    let mut v = base.clone();
    v["version"] = json!(u32::MAX);
    assert!(AgentSpec::from_value(&v).is_ok());
}

#[test]
fn spec_unicode_tokens_env_names_and_huge_fields_are_bounded() {
    // Token rule: 1..=64 ASCII [A-Za-z0-9_.#-] starting alphanumeric.
    assert!(is_token("a"));
    assert!(is_token("0"));
    assert!(is_token("1abc"));
    assert!(is_token("paper-reader.v2#x_y"));
    assert!(is_token(&"a".repeat(64)));
    assert!(!is_token(&"a".repeat(65)));
    for bad in [
        "",
        " ",
        "-leading",
        "_leading",
        ".leading",
        "#leading",
        "has space",
        "slash/id",
        "colon:id",
        "agénte",
        "代理",
        "a\u{200b}b",
        "a\u{212a}b",
        "agent\u{1f600}",
        "line\nbreak",
        "tab\tid",
    ] {
        assert!(!is_token(bad), "token {bad:?} must be refused");
    }
    assert!(is_env_var_name("SCARPA_LLM_API_KEY"));
    assert!(is_env_var_name("_K1"));
    assert!(is_env_var_name("lower_Case2"));
    for bad in [
        "",
        "1KEY",
        "KEY-NAME",
        "sk-abc123",
        "KEY=VALUE",
        "KEY NAME",
        "CLÉ",
        "变量",
        &"K".repeat(65),
    ] {
        assert!(!is_env_var_name(bad), "env name {bad:?} must be refused");
    }

    let base = base_spec("unicode");
    // Unicode id/token refused.
    for id in ["agénte", "代理", "a\u{200b}b", "a\u{212a}b", "😀", "a\nb"] {
        let mut v = base.clone();
        v["id"] = json!(id);
        invalid(&v);
    }
    let mut v = base.clone();
    v["id"] = json!("a".repeat(64));
    assert!(AgentSpec::from_value(&v).is_ok());
    let mut v = base.clone();
    v["id"] = json!("a".repeat(65));
    invalid(&v);

    // Name: unicode allowed, long/control/blank refused.
    let mut v = base.clone();
    v["name"] = json!("绘图代理");
    assert!(AgentSpec::from_value(&v).is_ok());
    for name in ["", "   ", "a\u{0007}b", "a\nb", &"n".repeat(129)] {
        let mut v = base.clone();
        v["name"] = json!(name);
        invalid(&v);
    }
    // Description: control chars except \n \t refused; >2048 refused.
    let mut v = base.clone();
    v["description"] = json!("line1\nline2\tok");
    assert!(AgentSpec::from_value(&v).is_ok());
    let mut v = base.clone();
    v["description"] = json!("bad\u{0001}");
    invalid(&v);
    let mut v = base.clone();
    v["description"] = json!("d".repeat(2049));
    invalid(&v);

    // Instructions: non-empty, no NUL, <= 65536 bytes.
    for ins in [json!(""), json!("   "), json!("a\0b"), json!("x".repeat(65_537))] {
        let mut v = base.clone();
        v["instructions"] = ins;
        invalid(&v);
    }
    let mut v = base.clone();
    v["instructions"] = json!("x".repeat(65_536));
    assert!(AgentSpec::from_value(&v).is_ok(), "65536-byte instructions are within contract");
    let mut v = base.clone();
    v["instructions"] = json!("\u{feff}");
    // Zero-width no-break space is not trimmed by trim(); non-empty and no NUL -> accepted.
    let _ = AgentSpec::from_value(&v);

    // Literal secrets in api_key_env refused; valid env names accepted.
    for bad in ["sk-live-SECRET", "KEY-VALUE", "Bearer xyz", "1KEY", ""] {
        let mut v = base.clone();
        v["model"]["api_key_env"] = json!(bad);
        invalid(&v);
    }
    let mut v = base.clone();
    v["model"]["api_key_env"] = json!("SCARPA_LLM_API_KEY");
    assert!(AgentSpec::from_value(&v).is_ok());

    // Model name bounds.
    for bad in ["", "   ", "has space", "two\nlines", &"m".repeat(129)] {
        let mut v = base.clone();
        v["model"]["model"] = json!(bad);
        invalid(&v);
    }

    // List-size bounds.
    let mut v = base.clone();
    v["tools"]["commands"] = json!((0..129).map(|i| format!("p{i}")).collect::<Vec<_>>());
    invalid(&v);
    let mut v = base.clone();
    v["tools"]["queries"] = json!(["report", "commands"]);
    let mut v2 = v.clone();
    v2["tools"]["queries"] = json!(["report", "report"]);
    invalid(&v2);
    v2 = v.clone();
    v2["tools"]["queries"] = json!(["export-json", "export-json"]);
    invalid(&v2);
    v2 = v.clone();
    v2["tools"]["queries"] = json!(["shell"]);
    invalid(&v2);
    v2 = v.clone();
    v2["tools"]["sensors"] = json!(["dxf", "dxf"]);
    invalid(&v2);
    v2 = v.clone();
    v2["tools"]["sensors"] = json!(["camera"]);
    invalid(&v2);
    v2 = v.clone();
    v2["tools"]["commands"] = json!(["drawing.*", "drawing.*"]);
    invalid(&v2);
    // 128 tool patterns are within the contract.
    let mut v = base.clone();
    v["tools"]["commands"] = json!((0..128).map(|i| format!("p{i}")).collect::<Vec<_>>());
    assert!(AgentSpec::from_value(&v).is_ok());

    // 129 allowlist entries refused.
    let mut v = base.clone();
    v["tools"]["commands"] = json!(["*"]);
    v["permissions"]["commit"] = json!("auto");
    v["permissions"]["commit_command_allow"] =
        json!((0..129).map(|i| format!("cmd{i}")).collect::<Vec<_>>());
    let err = invalid(&v);
    assert!(err.message.contains("128"), "{}", err.message);
}

#[test]
fn spec_bad_globs_and_budget_boundaries_are_strict() {
    let base = base_spec("globs");
    for bad in [
        "",
        "drawing.*.create",
        "**",
        "*drawing",
        "drawing*create",
        "drawing..create",
        ".drawing",
        "drawing.",
        "drawing;erase",
        "drawing line",
        "drawing.*\n",
        "drawing.*\t",
        "drawing?",
        "drawing/line",
        "drawing:line",
        "drawing\\line",
        "drawing.*.create",
        &format!("{}*", "a".repeat(128)),
    ] {
        let mut v = base.clone();
        v["tools"]["commands"] = json!([bad]);
        let err = invalid(&v);
        assert!(
            err.message.contains("tools.commands") || err.message.contains("pattern"),
            "bad glob {bad:?}: {}",
            err.message
        );
    }
    for ok in [
        "*",
        "drawing.*",
        "drawing*",
        "drawing.line.create",
        "a_b-c.1",
        "x-y_z*",
    ] {
        assert!(validate_pattern(ok).is_ok(), "{ok:?} should validate");
    }
    assert!(pattern_matches("drawing.*", "drawing.line.create"));
    assert!(!pattern_matches("drawing.*", "drawing"));
    assert!(pattern_matches("drawing*", "drawing.line.create"));
    assert!(!pattern_matches("draw*", "dra"));
    assert!(pattern_matches("*", "drawing"));

    // Budget bounds: min/max accepted, just outside refused.
    let checks: Vec<(&str, u64, u64, &str)> = vec![
        ("max_commands_per_run", 1, 10_000, "permissions"),
        ("max_script_ops", 1, 10_000_000, "permissions"),
        ("timeout_ms", 100, 3_600_000, "permissions"),
        ("max_tool_calls", 1, 10_000, "permissions"),
        ("max_tokens_per_run", 1, 100_000_000, "permissions"),
    ];
    for (key, min, max, _) in checks {
        for (val, should_ok) in [
            (min, true),
            (max, true),
            (min - 1, false),
            (max + 1, false),
            (0, false),
        ] {
            let mut v = base.clone();
            v["permissions"][key] = json!(val);
            let res = AgentSpec::from_value(&v);
            assert_eq!(res.is_ok(), should_ok, "{key}={val} should_ok={should_ok}: {res:?}");
            if let Err(e) = res {
                assert_eq!(e.code, codes::INVALID_SPEC);
            }
        }
        // Wrong JSON types refused.
        for bad in [json!("10"), json!(true), json!(-1), json!(1.5)] {
            let mut v = base.clone();
            v["permissions"][key] = bad.clone();
            invalid(&v);
        }
    }
    // model.max_output_tokens boundaries.
    for (val, ok) in [(1u64, true), (131_072, true), (0, false), (131_073, false)] {
        let mut v = base.clone();
        v["model"]["max_output_tokens"] = json!(val);
        assert_eq!(AgentSpec::from_value(&v).is_ok(), ok, "max_output_tokens={val}");
    }
    // temperature boundaries.
    for (val, ok) in [(0.0, true), (2.0, true), (-0.01, false), (2.01, false)] {
        let mut v = base.clone();
        v["model"]["temperature"] = json!(val);
        assert_eq!(AgentSpec::from_value(&v).is_ok(), ok, "temperature={val}");
    }
    // is_destructive_name catches all listed families, case-sensitively documented.
    for d in [
        "drawing.erase",
        "drawing.accept",
        "sheet.viewport.delete",
        "drawing.clear",
        "drawing.remove",
        "drawing.purge",
        "app.quit",
        "drawing.reset",
        "drawing.undo",
        "drawing.redo",
        "x.deleted_erase",
    ] {
        assert!(is_destructive_name(d), "{d} must be destructive");
    }
    for safe in ["drawing.line.create", "layer.create", "layer.set", "sheet.viewport.create"] {
        assert!(!is_destructive_name(safe), "{safe} must not be destructive");
    }
}

#[test]
fn spec_self_escalation_variants_are_refused_at_parse_or_catalog_layer() {
    let cat = shared_catalog();
    let base = base_spec("escalate");

    // Parse-layer refusals.
    let parse_bad: Vec<(&str, Box<dyn Fn(&mut Value)>)> = vec![
        ("auto empty allowlist", Box::new(|v| v["permissions"]["commit"] = json!("auto"))),
        ("auto wildcard ns", Box::new(|v| {
            v["permissions"]["commit"] = json!("auto");
            v["tools"]["commands"] = json!(["*"]);
            v["permissions"]["commit_command_allow"] = json!(["drawing.*"]);
        })),
        ("auto wildcard prefix", Box::new(|v| {
            v["permissions"]["commit"] = json!("auto");
            v["tools"]["commands"] = json!(["*"]);
            v["permissions"]["commit_command_allow"] = json!(["draw*"]);
        })),
        ("auto wildcard star", Box::new(|v| {
            v["permissions"]["commit"] = json!("auto");
            v["tools"]["commands"] = json!(["*"]);
            v["permissions"]["commit_command_allow"] = json!(["*"]);
        })),
        ("confirm with allowlist", Box::new(|v| {
            v["permissions"]["commit_command_allow"] = json!(["drawing.line.create"]);
        })),
        ("never with allowlist", Box::new(|v| {
            v["permissions"]["commit"] = json!("never");
            v["permissions"]["commit_command_allow"] = json!(["drawing.line.create"]);
        })),
        ("commit without preview", Box::new(|v| {
            v["permissions"]["preview"] = json!(false);
        })),
        ("preview without read", Box::new(|v| {
            v["permissions"]["read"] = json!(false);
        })),
        ("allowlist outside tools.commands", Box::new(|v| {
            v["permissions"]["commit"] = json!("auto");
            v["tools"]["commands"] = json!(["drawing.*"]);
            v["permissions"]["commit_command_allow"] = json!(["layer.create"]);
        })),
        ("allowlist duplicate", Box::new(|v| {
            v["permissions"]["commit"] = json!("auto");
            v["permissions"]["commit_command_allow"] =
                json!(["drawing.line.create", "drawing.line.create"]);
        })),
        ("allowlist unknown command shape", Box::new(|v| {
            v["permissions"]["commit"] = json!("auto");
            v["tools"]["commands"] = json!(["*"]);
            v["permissions"]["commit_command_allow"] = json!(["drawing..create"]);
        })),
    ];
    for (label, mutate) in parse_bad {
        let mut v = base.clone();
        mutate(&mut v);
        let err = AgentSpec::from_value(&v)
            .err()
            .unwrap_or_else(|| panic!("case `{label}` must be refused at parse"));
        assert_eq!(err.code, codes::INVALID_SPEC, "case `{label}`: {err}");
    }
    // Destructive exact entries are refused at parse for every destructive family.
    for bad in [
        "drawing.erase",
        "drawing.accept",
        "sheet.viewport.delete",
        "drawing.clear",
        "drawing.remove",
        "drawing.purge",
        "app.quit",
        "drawing.reset",
        "drawing.undo",
        "drawing.redo",
        "x.erase",
        "x.accept",
    ] {
        let mut v = base.clone();
        v["tools"]["commands"] = json!(["*"]);
        v["permissions"]["commit"] = json!("auto");
        v["permissions"]["commit_command_allow"] = json!([bad]);
        let err = invalid(&v);
        assert!(
            err.message.contains("destructive"),
            "destructive allowlist {bad}: {}",
            err.message
        );
    }

    // Catalog-layer refusals (parse accepts, validate_against refuses).
    let catalog_bad: Vec<(&str, Box<dyn Fn(&mut Value)>)> = vec![
        ("catalog destructive drawing.trim", Box::new(|v| {
            v["tools"]["commands"] = json!(["*"]);
            v["permissions"]["commit"] = json!("auto");
            v["permissions"]["commit_command_allow"] = json!(["drawing.trim"]);
        })),
        ("CLI-only report", Box::new(|v| {
            v["tools"]["commands"] = json!(["*"]);
            v["permissions"]["commit"] = json!("auto");
            v["permissions"]["commit_command_allow"] = json!(["report"]);
        })),
        ("CLI-only exec-batch", Box::new(|v| {
            v["tools"]["commands"] = json!(["*"]);
            v["permissions"]["commit"] = json!("auto");
            v["permissions"]["commit_command_allow"] = json!(["exec-batch"]);
        })),
        ("unknown command", Box::new(|v| {
            v["tools"]["commands"] = json!(["*"]);
            v["permissions"]["commit"] = json!("auto");
            v["permissions"]["commit_command_allow"] = json!(["drawing.nope"]);
        })),
        ("pattern matches nothing", Box::new(|v| {
            v["tools"]["commands"] = json!(["bogus.*"]);
        })),
        ("bare CLI pattern", Box::new(|v| {
            v["tools"]["commands"] = json!(["report"]);
        })),
    ];
    for (label, mutate) in catalog_bad {
        let mut v = base.clone();
        mutate(&mut v);
        let spec = match AgentSpec::from_value(&v) {
            Ok(s) => s,
            Err(e) => panic!("case `{label}` should reach catalog validation, got parse error {e}"),
        };
        let err = spec
            .validate_against(&cat)
            .err()
            .unwrap_or_else(|| panic!("case `{label}` must be refused against catalog"));
        assert_eq!(err.code, codes::INVALID_SPEC, "case `{label}`: {err}");
    }

    // read:false forbids plan-reading tools.
    let blind_base = {
        let mut v = base.clone();
        v["permissions"] = json!({"read": false, "preview": false, "commit": "never"});
        v["tools"]["queries"] = json!(["commands"]);
        v["tools"]["sensors"] = json!([]);
        v["tools"]["code_mode"] = json!(false);
        v["tools"]["commands"] = json!([]);
        v
    };
    assert!(AgentSpec::from_value(&blind_base).is_ok());
    for (label, mutate) in [
        ("report", Box::new(|v: &mut Value| v["tools"]["queries"] = json!(["report"])) as Box<dyn Fn(&mut Value)>),
        ("export-json", Box::new(|v: &mut Value| v["tools"]["queries"] = json!(["export-json"]))),
        ("sensors", Box::new(|v: &mut Value| v["tools"]["queries"] = json!(["sensors"]))),
        ("sensor dxf", Box::new(|v: &mut Value| v["tools"]["sensors"] = json!(["dxf"]))),
        ("code_mode", Box::new(|v: &mut Value| v["tools"]["code_mode"] = json!(true))),
        ("preview true", Box::new(|v: &mut Value| v["permissions"]["preview"] = json!(true))),
    ] {
        let mut v = blind_base.clone();
        mutate(&mut v);
        let err = invalid(&v);
        assert!(err.message.contains("read"), "blind {label}: {}", err.message);
    }

    // A sound auto spec: exact allowlist covered by tools.commands accepts and auto_allows is exact.
    let mut v = base.clone();
    v["permissions"]["commit"] = json!("auto");
    v["permissions"]["commit_command_allow"] =
        json!(["drawing.line.create", "drawing.polyline.create"]);
    let spec = checked_spec(&v);
    assert!(spec.permissions.auto_allows("drawing.line.create"));
    assert!(spec.permissions.auto_allows("drawing.polyline.create"));
    assert!(!spec.permissions.auto_allows("drawing.erase"));
    assert!(!spec.permissions.auto_allows("layer.create"));
    assert!(!spec.permissions.auto_allows("drawing.line"));
    // A wildcard-like allowlist in standalone permissions is still exact-match only: it does
    // not cover real command names (and the CLI/gate refuse such entries).
    let standalone = Permissions::for_standalone_script(CommitMode::Auto, vec!["drawing.*".into()]);
    assert!(!standalone.auto_allows("drawing.line.create"));
    assert!(!standalone.auto_allows("layer.create"));
}

#[test]
fn spec_model_urls_mock_paths_and_memory_paths_are_confined() {
    let base = base_spec("model-paths");
    let openai_ok = json!({
        "provider": "openai-compatible", "model": "gpt-x",
        "base_url": "https://api.example.com/v1", "api_key_env": "SCARPA_LLM_API_KEY"
    });
    let mut v = base.clone();
    v["model"] = openai_ok.clone();
    assert!(AgentSpec::from_value(&v).is_ok());

    for bad in [
        json!({"provider": "openai-compatible", "model": "gpt-x", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://api.example.com/v1"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "ftp://example.com", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "file:///etc/passwd", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https:///path", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://user@example.com/v1", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://user:pass@example.com/v1", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://example.com/v1?x=1", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://example.com/v1#frag", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://example.com/v 1", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://example.com/\u{0000}", "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": format!("https://{}", "a".repeat(600)), "api_key_env": "KEY"}),
        json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://api.example.com/v1", "api_key_env": "sk-literal-secret"}),
    ] {
        let mut v = base.clone();
        v["model"] = bad;
        invalid(&v);
    }

    // Mock scenario model paths must be relative and confined.
    for bad in [
        "../x.json",
        "a/../x.json",
        "a/../../x.json",
        "..\\x.json",
        "C:x.json",
        "C:\\x.json",
        "/abs.json",
        "\\\\server\\share\\x.json",
        "a\\b.json",
        "a/\0.json",
        &format!("{}.json", "a".repeat(250)),
    ] {
        let mut v = base.clone();
        v["model"] = json!({"provider": "mock", "model": bad});
        let err = invalid(&v);
        assert!(err.message.contains("model.model"), "mock path {bad:?}: {}", err.message);
    }
    for ok in [
        "scenario.json",
        "scenarios/demo.json",
        "./demo.json",
        "my-scenario.v2.json",
        "a/./b.json",
    ] {
        let mut v = base.clone();
        v["model"] = json!({"provider": "mock", "model": ok});
        assert!(
            AgentSpec::from_value(&v).is_ok(),
            "confined mock path {ok:?} should be accepted: {:?}",
            AgentSpec::from_value(&v).err()
        );
    }
    // Non-mock providers treat model as an identifier, never a workspace file path.
    let mut v = base.clone();
    v["model"] = json!({
        "provider": "openai-compatible", "model": "vendor/model.json",
        "base_url": "https://api.example.com/v1", "api_key_env": "KEY"
    });
    assert!(AgentSpec::from_value(&v).is_ok());

    // memory.project_notes relative confined path.
    for bad in [
        "",
        "../escape.md",
        "/abs.md",
        "C:\\x.md",
        "C:x.md",
        "a:b.md",
        "a\\b.md",
        "a/../../b.md",
        "..",
        "a\0b.md",
        &"a".repeat(257),
        "a//../../b.md",
    ] {
        let mut v = base.clone();
        v["memory"] = json!({"project_notes": bad});
        invalid(&v);
    }
    for ok in ["agent-memory.md", "notes/a.md", "./notes.md"] {
        let mut v = base.clone();
        v["memory"] = json!({"project_notes": ok});
        assert!(AgentSpec::from_value(&v).is_ok(), "memory path {ok:?} should be accepted");
        assert!(is_relative_confined_path(ok));
    }
    assert!(!is_relative_confined_path(""));
    assert!(!is_relative_confined_path("../x"));
    assert!(!is_relative_confined_path("C:/x"));
    assert!(!is_relative_confined_path("a\x00b"));
}

#[test]
fn builtin_agent_specs_are_data_and_obey_permission_invariants() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("agents");
    let mut found = 0usize;
    for entry in fs::read_dir(&dir).expect("builtin agents dir") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        found += 1;
        let text = fs::read_to_string(&path).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["schema"], AGENT_SCHEMA);
        let spec = AgentSpec::parse_with_catalog(&text, Some(&path.display().to_string()), &shared_catalog())
            .unwrap_or_else(|e| panic!("builtin spec {} failed validation: {e}", path.display()));
        assert_eq!(spec.schema, AGENT_SCHEMA);
        assert_eq!(spec.id, path.file_stem().unwrap().to_string_lossy());
        assert!(is_token(&spec.id));
        // No built-in grants itself auto commit.
        assert_ne!(spec.permissions.commit, CommitMode::Auto, "{}", spec.id);
        assert!(spec.permissions.commit_command_allow.is_empty(), "{}", spec.id);
        if spec.permissions.commit == CommitMode::Confirm {
            assert!(spec.permissions.read && spec.permissions.preview);
        }
        // Every command pattern matches at least one envelope command (validated above).
        for p in &spec.tools.commands {
            assert!(validate_pattern(p).is_ok());
        }
        // JSON round-trip consistency (source is origin metadata, not part of the JSON).
        let mut spec_no_source = spec.clone();
        spec_no_source.source = None;
        let round = AgentSpec::parse(&spec.to_pretty_json(), None).unwrap();
        assert_eq!(round, spec_no_source);
    }
    assert!(found >= 3, "expected drafter/checker/paper-reader, found {found}");
    // Explicitly document the built-in intents as data.
    let checker = AgentSpec::parse(
        &fs::read_to_string(dir.join("checker.json")).unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(checker.permissions.commit, CommitMode::Never);
    assert!(!checker.permissions.preview);
    assert!(checker.tools.commands.is_empty());
    let drafter = AgentSpec::parse(&fs::read_to_string(dir.join("drafter.json")).unwrap(), None).unwrap();
    assert_eq!(drafter.permissions.commit, CommitMode::Confirm);
    assert!(drafter.tools.code_mode);
    let reader = AgentSpec::parse(&fs::read_to_string(dir.join("paper-reader.json")).unwrap(), None).unwrap();
    assert_eq!(reader.permissions.commit, CommitMode::Confirm);
    assert!(reader.tools.sensors.contains(&"trace".to_string()));
}

// ============================================================================
// Permission gate matrix
// ============================================================================

#[test]
fn gate_never_allows_preview_only_and_refuses_commits_typed() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let spec = make_spec("gate-never", |v| {
        v["permissions"]["commit"] = json!("never");
    });
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-never");
    let line = tool_for(&spec, "drawing_line_create");
    let args = json!({"layer": "curves", "a_um": [0, 0], "b_um": [1000, 0]});

    let mut preview_args = args.clone();
    preview_args["mode"] = json!("preview");
    let out = ctx.execute_tool(&line, &preview_args);
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(out.content["mode"], "preview");
    assert_eq!(out.content["side_effects"], "none");
    assert_eq!(out.preview.as_ref().unwrap()["ok"], true);
    assert_eq!(before, plan_sha(&ws.plan));
    assert!(ProposalStore::open(&proposals_path(&ws.ws)).unwrap().list().unwrap().is_empty());

    let mut commit_args = args.clone();
    commit_args["mode"] = json!("commit");
    let out = ctx.execute_tool(&line, &commit_args);
    assert!(!out.ok);
    let err = out.error.as_ref().expect("typed error");
    assert_eq!(err.code, codes::PERMISSION_DENIED, "{err}");
    assert!(err.message.contains("never"), "{}", err.message);
    assert!(out.proposal.is_none());
    assert_eq!(out.content["committed"], false);
    assert_eq!(before, plan_sha(&ws.plan));
    assert!(ProposalStore::open(&proposals_path(&ws.ws)).unwrap().list().unwrap().is_empty());

    // Destructive tool under never: preview works, commit refused.
    let erase = tool_for(&spec, "drawing_erase");
    let erase_preview = ctx.execute_tool(&erase, &json!({"id": "e1"}));
    assert!(erase_preview.ok, "erase preview should succeed: {:?}", erase_preview.error);
    let erase_commit = ctx.execute_tool(&erase, &json!({"id": "e1", "mode": "commit"}));
    assert!(!erase_commit.ok);
    assert_eq!(erase_commit.error.unwrap().code, codes::PERMISSION_DENIED);
    assert_eq!(before, plan_sha(&ws.plan));

    let records = json_lines(&audit_path(&ws.ws));
    assert!(!records.is_empty());
    assert!(records.iter().all(|r| r["event"] != "proposal" && r["event"] != "commit"));
    assert!(records.iter().any(|r| r["event"] == "preview"));
    assert_eq!(ctx.counters_snapshot().commands, 0);
    assert_eq!(ctx.counters_snapshot().auto_committed, 0);
}

#[test]
fn gate_confirm_queues_pending_proposals_validation_and_budget() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let spec = make_spec("gate-confirm", |v| {
        v["tools"]["commands"] = json!(["drawing.*", "layer.*", "sheet.*"]);
        v["permissions"]["max_commands_per_run"] = json!(2);
    });
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-confirm");
    let line = tool_for(&spec, "drawing_line_create");

    let out1 = ctx.execute_tool(
        &line,
        &json!({"layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": "commit"}),
    );
    assert!(out1.ok, "{:?}", out1.error);
    let p1 = out1.proposal.clone().expect("proposal 1");
    assert_eq!(p1.state, ProposalState::Pending);
    assert_eq!(p1.source, "command");
    assert_eq!(p1.actor, "agent:gate-confirm");
    assert_eq!(p1.agent_id, "gate-confirm");
    assert_eq!(p1.actor_kind, "agent");
    assert_eq!(p1.session, "s-confirm");
    assert_eq!(p1.seq, 1);
    assert_eq!(p1.id, ProposalStore::proposal_id("s-confirm", 1));
    assert_eq!(p1.base_sha256, before);
    assert_eq!(p1.commands.len(), 1);
    assert_eq!(p1.preview["ok"], true);
    assert_eq!(out1.content["committed"], false);
    assert_eq!(out1.content["state"], "pending");
    assert_eq!(plan_sha(&ws.plan), before);
    let store_count = || ProposalStore::open(&proposals_path(&ws.ws)).unwrap().list().unwrap().len();
    assert_eq!(store_count(), 1);

    // Failed preview does not create a proposal and does not consume command budget.
    let bad = ctx.execute_tool(
        &line,
        &json!({"layer": "no-such-layer", "a_um": [0, 0], "b_um": [1000, 0], "mode": "commit"}),
    );
    assert!(!bad.ok);
    assert!(bad.error.is_some());
    assert!(bad.proposal.is_none());
    assert_eq!(store_count(), 1);
    assert_eq!(ctx.counters_snapshot().commands, 1);

    // Second valid commit fills the budget with a second pending proposal.
    let out2 = ctx.execute_tool(
        &line,
        &json!({"layer": "curves", "a_um": [0, 5000], "b_um": [1000, 5000], "mode": "commit"}),
    );
    assert!(out2.ok, "{:?}", out2.error);
    let p2 = out2.proposal.clone().expect("proposal 2");
    assert_eq!(p2.seq, 2);
    assert_eq!(p2.base_sha256, before);
    assert_eq!(ctx.counters_snapshot().commands, 2);
    assert_eq!(ctx.counters_snapshot().proposals.len(), 2);

    // Third commit exceeds max_commands_per_run: refused typed, no proposal, plan untouched.
    let out3 = ctx.execute_tool(
        &line,
        &json!({"layer": "curves", "a_um": [0, 9000], "b_um": [1000, 9000], "mode": "commit"}),
    );
    assert!(!out3.ok);
    assert_eq!(out3.error.as_ref().unwrap().code, codes::BUDGET_EXCEEDED);
    assert!(out3.proposal.is_none());
    assert_eq!(store_count(), 2);
    assert_eq!(plan_sha(&ws.plan), before);

    // Destructive command under confirm is still a proposal only (human decides); but budget is
    // exhausted now, so use a fresh workspace ctx with a larger budget.
    let ws2 = temp_ws();
    let before2 = plan_sha(&ws2.plan);
    let spec2 = make_spec("gate-confirm-2", |v| {
        v["tools"]["commands"] = json!(["drawing.*", "layer.*"]);
    });
    let ctx2 = agent_ctx(&spec2, &ws2.ws, &ws2.plan, "s-confirm-2");
    let erase = tool_for(&spec2, "drawing_erase");
    let out = ctx2.execute_tool(&erase, &json!({"id": "e1", "mode": "commit"}));
    assert!(out.ok, "destructive confirm should queue a proposal: {:?}", out.error);
    let p = out.proposal.expect("proposal");
    assert_eq!(p.commands[0].name, "drawing.erase");
    assert_eq!(p.preview["ok"], true);
    assert_eq!(before2, plan_sha(&ws2.plan));

    // Multi-command batch via gate_commit produces ONE proposal.
    let outcome = ctx2
        .gate_commit(
            vec![
                proposed_line("curves", 0),
                proposed_line("curves", 1500),
            ],
            "tool",
            None,
            None,
        )
        .expect("batch proposal");
    match outcome {
        scarpa_agent::tools::CommitOutcome::Proposed(p) => {
            assert_eq!(p.commands.len(), 2);
            assert_eq!(p.source, "tool");
            assert_eq!(p.seq, 2);
            assert_eq!(p.preview["affected_ids"].as_array().unwrap().len(), 2);
        }
        other => panic!("expected proposal, got {other:?}"),
    }
    assert_eq!(before2, plan_sha(&ws2.plan));

    let records = json_lines(&audit_path(&ws.ws));
    let events: Vec<&str> = records.iter().filter_map(|r| r["event"].as_str()).collect();
    assert!(events.iter().any(|e| *e == "proposal"));
    assert!(events.iter().any(|e| *e == "tool_call"));
    assert!(!events.iter().any(|e| *e == "commit"));
    let proposals_recs: Vec<&Value> = records.iter().filter(|r| r["event"] == "proposal").collect();
    assert_eq!(proposals_recs.len(), 2);
    assert_eq!(proposals_recs[0]["proposal_id"], p1.id.as_str());
    assert_eq!(proposals_recs[0]["detail"]["note"].as_str().unwrap().contains("not changed"), true);
}

#[test]
fn gate_auto_executes_exact_allowlist_and_refuses_other_calls_atomically() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let spec = make_spec("gate-auto", |v| {
        v["tools"]["commands"] = json!(["drawing.*", "layer.*", "sheet.*"]);
        v["permissions"]["commit"] = json!("auto");
        v["permissions"]["commit_command_allow"] = json!(["drawing.line.create"]);
    });
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-auto");
    let line = tool_for(&spec, "drawing_line_create");

    let out = ctx.execute_tool(
        &line,
        &json!({"layer": "curves", "a_um": [0, 0], "b_um": [50000, 0], "mode": "commit"}),
    );
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(out.content["mode"], "auto");
    assert_eq!(out.content["committed"], true);
    assert!(out.proposal.is_none());
    let after_first = plan_sha(&ws.plan);
    assert_ne!(before, after_first, "auto allowlist commit must write the plan");
    assert_eq!(ctx.counters_snapshot().commands, 1);
    assert_eq!(ctx.counters_snapshot().auto_committed, 1);
    let report = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), Duration::from_secs(10), None)
        .report(&ws.plan)
        .unwrap();
    assert!(report.contains("confirmed=13"), "{report}");

    // Non-allowlisted command refused typed; plan bytes unchanged after the allowed commit.
    let poly = tool_for(&spec, "drawing_polyline_create");
    let refused = ctx.execute_tool(
        &poly,
        &json!({"layer": "curves", "points_um": [[0, 0], [1000, 0], [1000, 1000]], "mode": "commit"}),
    );
    assert!(!refused.ok);
    assert_eq!(refused.error.as_ref().unwrap().code, codes::PERMISSION_DENIED);
    assert_eq!(after_first, plan_sha(&ws.plan));
    assert_eq!(ctx.counters_snapshot().auto_committed, 1);

    // Whole batch refused when any command is outside the allowlist (no partial write).
    let batch_refused = ctx.gate_commit(
        vec![
            proposed_line("curves", 1000),
            ProposedCommand {
                name: "layer.create".into(),
                version: 1,
                args: json!({"name": "auto-new"}),
            },
        ],
        "tool",
        None,
        None,
    );
    let err = batch_refused.expect_err("mixed batch must be refused");
    assert_eq!(err.code, codes::PERMISSION_DENIED);
    assert_eq!(after_first, plan_sha(&ws.plan));
    assert_eq!(ctx.counters_snapshot().commands, 1);

    // Direct gate validation errors: destructive/unknown/CLI-only/version mismatch.
    let bad_cases: Vec<(ProposedCommand, &str)> = vec![
        (
            ProposedCommand { name: "drawing.erase".into(), version: 1, args: json!({"id": "e1"}) },
            codes::PERMISSION_DENIED,
        ),
        (
            ProposedCommand { name: "drawing.trim".into(), version: 1, args: json!({"target_id": "e1", "cutter_id": "e2", "pick_um": [0, 0]}) },
            codes::PERMISSION_DENIED,
        ),
        (
            ProposedCommand { name: "drawing.ghost".into(), version: 1, args: json!({}) },
            codes::UNKNOWN_COMMAND,
        ),
        (
            ProposedCommand { name: "report".into(), version: 1, args: json!({}) },
            codes::COMMAND_NOT_ALLOWED, // CLI-only catalog entry, not envelope-executable
        ),
        (
            ProposedCommand { name: "drawing.line.create".into(), version: 99, args: json!({"layer": "curves", "a_um": [0, 0], "b_um": [1, 0]}) },
            codes::INVALID_ARGS,
        ),
        (
            ProposedCommand { name: "layer.create".into(), version: 1, args: json!({"name": "nope"}) },
            codes::PERMISSION_DENIED, // allowed by tools.commands but not auto-allowlisted
        ),
    ];
    for (i, (cmd, expected)) in bad_cases.into_iter().enumerate() {
        let outcome = ctx.gate_commit(vec![cmd], "tool", None, None).expect_err("refused");
        assert_eq!(outcome.code, expected, "case {i}: {outcome}");
        assert_eq!(after_first, plan_sha(&ws.plan));
    }

    // Standalone script permissions with wildcard/destructive allowlist entries still refuse at
    // the gate (exact non-destructive allowlist only).
    let ws2 = temp_ws();
    let before2 = plan_sha(&ws2.plan);
    for (label, allow) in [
        ("wildcard", vec!["drawing.*".to_string()]),
        ("destructive", vec!["drawing.erase".to_string()]),
        ("catalog-confirm", vec!["drawing.trim".to_string()]),
    ] {
        let perms = standalone_permissions(CommitMode::Auto, &[]);
        let mut perms = perms;
        perms.commit_command_allow = allow;
        let ctx2 = standalone_ctx(&ws2.ws, &ws2.plan, "probe", perms, "s-standalone");
        let cmd = if label == "destructive" {
            ProposedCommand { name: "drawing.erase".into(), version: 1, args: json!({"id": "e1"}) }
        } else if label == "catalog-confirm" {
            ProposedCommand { name: "drawing.trim".into(), version: 1, args: json!({"target_id": "e1", "cutter_id": "e2", "pick_um": [0, 0]}) }
        } else {
            proposed_line("curves", 0)
        };
        let err = ctx2.gate_commit(vec![cmd], "script", None, None).expect_err(label);
        assert_eq!(err.code, codes::PERMISSION_DENIED, "{label}: {err}");
        assert_eq!(before2, plan_sha(&ws2.plan), "{label}");
    }

    let records = json_lines(&audit_path(&ws.ws));
    let commits: Vec<&Value> = records.iter().filter(|r| r["event"] == "commit").collect();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0]["actor"], "agent:gate-auto");
    assert_eq!(commits[0]["detail"]["mode"], "auto");
    assert_eq!(commits[0]["detail"]["before_sha256"], before.as_str());
    assert_eq!(commits[0]["detail"]["after_sha256"], after_first.as_str());
}

#[test]
fn command_and_query_tool_errors_are_typed_and_bounded() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let spec = make_spec("tool-errors", |v| {
        v["tools"]["commands"] = json!(["drawing.*"]);
        v["tools"]["queries"] = json!(["report", "commands"]);
    });
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-tools");
    let line = tool_for(&spec, "drawing_line_create");

    // Non-object args, bad mode types/values, unknown extra args, huge/unicode args.
    for (label, args, expected_code) in [
        ("non-object args", json!([]), codes::INVALID_ARGS),
        ("bad mode string", json!({"layer": "curves", "a_um": [0, 0], "b_um": [1, 0], "mode": "later"}), codes::INVALID_ARGS),
        ("bad mode number", json!({"layer": "curves", "a_um": [0, 0], "b_um": [1, 0], "mode": 1}), codes::INVALID_ARGS),
    ] {
        let out = ctx.execute_tool(&line, &args);
        assert!(!out.ok, "{label}");
        assert_eq!(out.error.as_ref().unwrap().code, expected_code, "{label}");
        assert!(out.proposal.is_none(), "{label}");
    }
    // Unknown argument is rejected by the envelope preview; never queues a proposal.
    let unknown_arg = ctx.execute_tool(
        &line,
        &json!({"layer": "curves", "a_um": [0, 0], "b_um": [1, 0], "bogus": 1, "mode": "commit"}),
    );
    assert!(!unknown_arg.ok);
    assert!(unknown_arg.proposal.is_none());
    assert!(unknown_arg.error.is_some());
    assert_eq!(before, plan_sha(&ws.plan));

    // Huge / unicode layer names fail typed without panicking and without a proposal.
    let huge = ctx.execute_tool(
        &line,
        &json!({"layer": "x".repeat(20_000), "a_um": [0, 0], "b_um": [1, 0], "mode": "commit"}),
    );
    assert!(!huge.ok);
    assert!(huge.proposal.is_none());
    let unicode = ctx.execute_tool(
        &line,
        &json!({"layer": "墙体", "a_um": [0, 0], "b_um": [1, 0], "mode": "preview"}),
    );
    assert!(!unicode.ok);
    assert_eq!(before, plan_sha(&ws.plan));
    assert!(ProposalStore::open(&proposals_path(&ws.ws)).unwrap().list().unwrap().is_empty());

    // Query tools: args must be empty object; commands query returns catalog only.
    let report_tool = tool_for(&spec, "report");
    let with_args = ctx.execute_tool(&report_tool, &json!({"x": 1}));
    assert!(!with_args.ok);
    assert_eq!(with_args.error.unwrap().code, codes::INVALID_ARGS);
    let report_out = ctx.execute_tool(&report_tool, &json!({}));
    assert!(report_out.ok, "{:?}", report_out.error);
    assert_eq!(report_out.content["truncated"], false);
    assert!(report_out.content["report"].as_str().unwrap().contains("register "));

    let commands_tool = tool_for(&spec, "commands");
    let cat_out = ctx.execute_tool(&commands_tool, &json!({}));
    assert!(cat_out.ok);
    assert!(cat_out.content["commands"].is_array());

    // Unknown command through a fabricated tool spec is typed UnknownCommand.
    let fake = ToolSpec {
        name: "drawing_ghost".into(),
        description: String::new(),
        parameters: json!({}),
        kind: ToolKind::Command { command: "drawing.ghost".into(), version: 1 },
    };
    let out = ctx.execute_tool(&fake, &json!({"mode": "preview"}));
    assert!(!out.ok);
    assert_eq!(out.error.unwrap().code, codes::UNKNOWN_COMMAND);

    // Tool surface filters by tools.commands and includes only requested queries.
    let names: Vec<String> = build_tool_surface(&spec, &shared_catalog())
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert!(names.iter().any(|n| n == "drawing_line_create"));
    assert!(names.iter().any(|n| n == "drawing_erase"));
    assert!(!names.iter().any(|n| n == "layer_create"));
    assert!(!names.iter().any(|n| n == "run_script"));
    assert_eq!(names.iter().filter(|n| *n == "report" || *n == "commands").count(), 2);

    // Read=false query tool: report refused typed even if invoked directly.
    let blind = make_spec("blind-query", |v| {
        v["permissions"] = json!({"read": false, "preview": false, "commit": "never"});
        v["tools"]["commands"] = json!([]);
        v["tools"]["queries"] = json!(["commands"]);
        v["tools"]["sensors"] = json!([]);
        v["tools"]["code_mode"] = json!(false);
    });
    let ctx_blind = agent_ctx(&blind, &ws.ws, &ws.plan, "s-blind-q");
    let fake_report = ToolSpec {
        name: "report".into(),
        description: String::new(),
        parameters: json!({}),
        kind: ToolKind::Query { query: "report".into() },
    };
    let out = ctx_blind.execute_tool(&fake_report, &json!({}));
    assert!(!out.ok);
    assert_eq!(out.error.unwrap().code, codes::PERMISSION_DENIED);
}

#[test]
fn read_false_spec_never_leaks_plan_data_through_context_or_command_previews() {
    let ws = temp_ws();
    let plan_bytes = fs::read(&ws.plan).unwrap();
    let secret_report = "plan SECRET-READ-FALSE-PLAN\nregister FACTS 0 / DERIVED 12\n";
    let blind_spec_value = {
        let mut v = base_spec("blind-visible-commands");
        v["permissions"] = json!({"read": false, "preview": false, "commit": "never"});
        // A spec that still lists command patterns (commands are the only tool class allowed
        // when read=false by the spec validator).
        v["tools"]["commands"] = json!(["drawing.*", "layer.create"]);
        v["tools"]["queries"] = json!(["commands"]);
        v["tools"]["sensors"] = json!([]);
        v["tools"]["code_mode"] = json!(false);
        v["context"] = json!({"selection": true, "active_space": true, "report": true, "nearby": true, "conventions": true});
        v
    };
    let spec = checked_spec(&blind_spec_value);
    assert!(!spec.permissions.read && !spec.permissions.preview);

    // Context builder: no plan-derived keys, no plan values, honest note only.
    let plan = json!({
        "schema": "scarpa.plan/1", "name": "SECRET-READ-FALSE-PLAN",
        "layers": [{"name": "SECRET-LAYER"}],
        "entities": [{"id": "e1", "kind": "line", "layer": "SECRET-LAYER", "state": "confirmed"}],
        "sheets": []
    });
    let ctx = SessionContext {
        selection: vec!["e1".into()],
        active_space: Some("layout1".into()),
        conventions: Some("label sheets".into()),
        notes: Some("SECRET-NOTES".into()),
    };
    let value = build_context(&spec, &plan, Some(secret_report), &ctx, &[]);
    let text = value.to_string();
    for forbidden in ["SECRET-READ-FALSE-PLAN", "SECRET-LAYER", "SECRET-NOTES", "DERIVED 12", "e1", "layout1"] {
        assert!(!text.contains(forbidden), "read=false context leaked `{forbidden}`: {text}");
    }
    let obj = value.as_object().unwrap();
    for key in ["plan", "report", "selection", "active_space", "nearby", "recent_proposals"] {
        assert!(!obj.contains_key(key), "read=false context has forbidden key `{key}`");
    }
    assert_eq!(value["read_permission"], false);
    let bounded = render_context_bounded(&value, MAX_CONTEXT_BYTES);
    assert!(bounded.len() <= MAX_CONTEXT_BYTES);
    let _: Value = serde_json::from_str(&bounded).unwrap();

    // Command tools listed on a read=false/blind spec must not reveal plan-derived preview data.
    let surface = build_tool_surface(&spec, &shared_catalog()).unwrap();
    let line_tool = surface
        .iter()
        .find(|t| matches!(&t.kind, ToolKind::Command { command, .. } if command == "drawing.line.create"))
        .expect("drawing.line.create tool");
    let ctx_tools = agent_ctx(&spec, &ws.ws, &ws.plan, "s-blind-cmd");
    let out = ctx_tools.execute_tool(
        line_tool,
        &json!({"layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": "preview"}),
    );
    assert!(
        !out.ok,
        "read=false spec with permissions.preview=false leaked plan-derived preview data via tool {}: {}",
        line_tool.name,
        out.content
    );
    let err = out.error.expect("typed refusal");
    assert!(
        err.code == codes::PERMISSION_DENIED || err.code == codes::COMMAND_NOT_ALLOWED,
        "expected typed permission refusal, got {err}"
    );
    assert_eq!(fs::read(&ws.plan).unwrap(), plan_bytes, "plan must never be modified by a blind spec");
}

// ============================================================================
// Code mode sandbox / host API
// ============================================================================

#[test]
fn codemode_blocks_os_apis_import_net_sleep_and_eval_escapes() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "sandbox",
        standalone_permissions(CommitMode::Never, &[]),
        "s-sandbox",
    );

    let forbidden = [
        r#"import "std" as s; 1"#,
        r#"import "file" as f; 1"#,
        r#"import "net" as n; 1"#,
        r#"sleep(5)"#,
        r#"eval("sleep(5)")"#,
        r#"Fn("sleep").call(5)"#,
        r#"let f = Fn("exit"); f.call()"#,
        r#"timestamp()"#,
        r#"rand()"#,
        r#"system("whoami")"#,
        r#"read_file("C:/Windows/win.ini")"#,
        r#"write_file("pwned.txt", "x")"#,
        r#"run("whoami")"#,
        r#"eval("exit()")"#,
        r#"eval("system(\"whoami\")")"#,
    ];
    for src in forbidden {
        let t0 = Instant::now();
        let out = run_script(&ctx, src, "forbidden");
        let elapsed = t0.elapsed();
        assert!(!out.ok, "script must fail typed: {src}");
        let err = out.error.expect("typed error");
        assert_eq!(err.code, codes::SCRIPT_ERROR, "src={src}: {err}");
        assert!(elapsed < Duration::from_secs(3), "script {src} blocked for {elapsed:?}");
        assert!(out.proposal.is_none(), "src={src}");
        assert_eq!(before, plan_sha(&ws.plan), "src={src}");
        assert!(!ws.ws.join("pwned.txt").exists(), "src={src}");
    }

    // eval reaches host functions inside the same sandboxed engine: never refuses host commit.
    let out = run_script(
        &ctx,
        r#"let r = eval("commit(\"drawing.line.create\", #{ layer: \"curves\", a_um: [0,0], b_um: [1000,0] })"); #{ ok: r.ok, code: r.error.code }"#,
        "eval-never",
    );
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.clone().unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["code"], codes::PERMISSION_DENIED);
    assert!(out.proposal.is_none());
    assert_eq!(before, plan_sha(&ws.plan));

    // Under confirm, eval of a host commit queues one pending proposal and never writes.
    let ctx_confirm = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "eval-confirm",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-eval-confirm",
    );
    let out = run_script(
        &ctx_confirm,
        r#"let r = eval("commit(\"drawing.line.create\", #{ layer: \"curves\", a_um: [0,0], b_um: [1000,0] })"); #{ ok: r.ok, queued: r.batch_size }"#,
        "eval-confirm",
    );
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(out.value.clone().unwrap()["ok"], true);
    let p = out.proposal.expect("one proposal from eval commit");
    assert_eq!(p.commands.len(), 1);
    assert_eq!(p.commands[0].name, "drawing.line.create");
    assert_eq!(before, plan_sha(&ws.plan));
}

#[test]
fn codemode_budgets_recursion_containers_source_and_commit_batch_limits() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);

    // Budgets are verified through deterministic engine outcomes and operation counts, not
    // tight wall-clock assertions: under parallel `cargo test` load a bounded script can be
    // descheduled for seconds (review-009a saw 7.28 s for the bounded loop below while it
    // took <1 s alone). run_script is itself bounded by max_script_ops/timeout_ms and every
    // scenario must return a typed outcome without creating a proposal or touching the plan.
    let mut low_ops = standalone_permissions(CommitMode::Confirm, &[]);
    low_ops.max_script_ops = 2_000;
    low_ops.timeout_ms = 10_000;
    let ctx_low = standalone_ctx(&ws.ws, &ws.plan, "lowops", low_ops.clone(), "s-lowops");
    let out = run_script(&ctx_low, "let x = 0; loop { x += 1; }", "lowops-direct");
    assert!(!out.ok);
    assert_eq!(out.error.unwrap().code, codes::BUDGET_EXCEEDED);
    assert!(out.operations >= 1, "the loop must have executed operations before the budget stopped it");
    assert!(
        out.operations <= low_ops.max_script_ops,
        "operations {} exceeded max_script_ops {}",
        out.operations,
        low_ops.max_script_ops
    );
    assert!(out.proposal.is_none());
    // Inside eval the same budget still stops the loop with a typed error.
    let out = run_script(&ctx_low, r#"eval("let y = 0; loop { y += 1; }"); 1"#, "lowops-eval");
    assert!(!out.ok);
    let code = out.error.unwrap().code;
    assert!(code == codes::BUDGET_EXCEEDED || code == codes::SCRIPT_ERROR, "code={code}");
    assert!(out.operations >= 1, "the eval loop must have executed operations before stopping");
    assert!(
        out.operations <= low_ops.max_script_ops,
        "eval operations {} exceeded max_script_ops {}",
        out.operations,
        low_ops.max_script_ops
    );
    assert!(out.proposal.is_none());

    // Recursion, oversized string/array/map containers and nested eval are bounded typed.
    let mut generous = standalone_permissions(CommitMode::Confirm, &[]);
    generous.max_script_ops = 2_000_000;
    generous.timeout_ms = 10_000;
    let generous_max_ops = generous.max_script_ops;
    let ctx = standalone_ctx(&ws.ws, &ws.plan, "limits", generous, "s-limits");

    let bounded_typed = [
        r#"fn f(n) { f(n + 1) } f(0)"#,
        r#"let s = "x"; while s.len() < 2000000 { s += s; } s.len()"#,
        r#"let a = []; for i in 0..10005 { a.push(i); } a.len()"#,
        r#"let m = #{}; for i in 0..10005 { m["k" + i] = i; } m.len()"#,
    ];
    for src in bounded_typed {
        let out = run_script(&ctx, src, "bounded");
        assert!(!out.ok, "must be bounded typed: {src}");
        let err = out.error.unwrap();
        assert_eq!(err.code, codes::SCRIPT_ERROR, "src={src}: {err}");
        // Deterministic budget bound instead of a wall-clock deadline (parallel test load can
        // stretch wall time arbitrarily without the script being unbounded).
        assert!(
            out.operations <= generous_max_ops,
            "src={src}: operations {} exceeded configured max_script_ops {}",
            out.operations,
            generous_max_ops
        );
        assert!(out.proposal.is_none());
    }

    // Deeply nested expression inside eval is bounded and typed (no stack blow-up).
    let deep = format!("eval(\"{}{}{}\")", "(".repeat(200), "1", ")".repeat(200));
    let out = run_script(&ctx, &deep, "nested-eval");
    assert!(!out.ok, "deeply nested expression must be refused typed");
    assert_eq!(out.error.unwrap().code, codes::SCRIPT_ERROR);
    // A shallow eval still works.
    let out = run_script(&ctx, "eval(\"(1 + 2) * 3\")", "shallow-eval");
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(out.value.clone().unwrap(), json!(9));
    assert_eq!(before, plan_sha(&ws.plan));

    // Source larger than MAX_SCRIPT_SOURCE_BYTES refused before running, typed ScriptError.
    let huge_src = " ".repeat(MAX_SCRIPT_SOURCE_BYTES + 1);
    let out = run_script(&ctx, &huge_src, "huge-source");
    assert!(!out.ok);
    assert_eq!(out.error.unwrap().code, codes::SCRIPT_ERROR);
    assert_eq!(out.operations, 0);
    assert!(out.output.is_empty());
    assert!(out.proposal.is_none());

    // 10,000-command commit_batch (as JSON text, within the 10,000 cap): above
    // max_commands_per_run (500) -> BudgetExceeded typed inside the script, no proposal, and
    // no preview subprocess work. 10,001 entries are refused typed InvalidArgs.
    let mut batch_perms = standalone_permissions(CommitMode::Confirm, &[]);
    batch_perms.max_script_ops = 2_000_000;
    batch_perms.timeout_ms = 10_000;
    let batch_max_ops = batch_perms.max_script_ops;
    let budget_ctx = standalone_ctx(&ws.ws, &ws.plan, "batch10k", batch_perms, "s-batch10k");
    for (count, expected_code) in [(10_000usize, codes::BUDGET_EXCEEDED), (10_001, codes::INVALID_ARGS)] {
        let names_json = format!("[{}]", vec!["\"layer.set\""; count].join(","));
        let literal = serde_json::to_string(&names_json).unwrap();
        let src = format!(
            "let r = commit_batch({literal}); #{{ ok: r.ok, code: r.error.code }}"
        );
        assert!(src.len() <= MAX_SCRIPT_SOURCE_BYTES, "source {} bytes", src.len());
        let out = run_script(&budget_ctx, &src, &format!("batch{count}"));
        assert!(out.ok, "script itself should complete for {count}; commit_batch refusal is a value: {:?}", out.error);
        let v = out.value.clone().unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["code"], expected_code, "count={count}: {v}");
        assert!(out.proposal.is_none());
        assert_eq!(before, plan_sha(&ws.plan));
        assert!(
            out.operations <= batch_max_ops,
            "{count} batch operations {} exceeded configured max_script_ops {}",
            out.operations,
            batch_max_ops
        );
    }

    // Output cap: Unicode print output is truncated on a char boundary and capped.
    let out = run_script(
        &ctx,
        r#"for i in 0..2000 { print("墙体墙体墙体墙体墙体墙体墙体墙体"); } 1"#,
        "output-cap",
    );
    assert!(out.ok, "{:?}", out.error);
    assert!(out.output.len() <= MAX_SCRIPT_OUTPUT_BYTES);
    assert!(out.output_truncated);
    assert!(std::str::from_utf8(out.output.as_bytes()).is_ok());
}

#[test]
fn codemode_json_helpers_roundtrip_unicode_and_value_cap_is_bounded() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "json-helpers",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-json",
    );
    let out = run_script(
        &ctx,
        r#"
            let v = #{ a: #{ k: () }, b: [1, 2.5, "墙体", true, ()] };
            let s = json_stringify(v);
            let back = json_parse(s);
            #{ s: s, unicode: back.b[2], first: back.b[0], flag: back.b[3], null_is_unit: back.a.k == () }
        "#,
        "json-helpers",
    );
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.clone().unwrap();
    let parsed: Value = serde_json::from_str(v["s"].as_str().unwrap()).expect("json_stringify output is JSON");
    assert_eq!(parsed["a"]["k"], Value::Null);
    assert_eq!(parsed["b"], json!([1, 2.5, "墙体", true, null]));
    assert_eq!(v["unicode"], "墙体");
    assert_eq!(v["first"], 1);
    assert_eq!(v["flag"], true);
    assert_eq!(v["null_is_unit"], true);
    assert_eq!(before, plan_sha(&ws.plan));

    // Invalid JSON text is a typed ScriptError, not a panic.
    let bad = run_script(&ctx, r#"json_parse("{not valid json")"#, "bad-json");
    assert!(!bad.ok);
    let err = bad.error.unwrap();
    assert_eq!(err.code, codes::SCRIPT_ERROR);
    assert!(err.message.contains("json_parse"), "{}", err.message);
    assert_eq!(before, plan_sha(&ws.plan));

    // Return value larger than 8 KiB is replaced by a bounded honest marker.
    let big = run_script(
        &ctx,
        r#"let s = "x"; while s.len() < 20000 { s += "x"; } s"#,
        "big-value",
    );
    assert!(big.ok, "{:?}", big.error);
    let v = big.value.clone().unwrap();
    assert_eq!(v["truncated"], true);
    assert!(v["original_bytes"].as_u64().unwrap() > 8192);
    assert!(v["preview"].as_str().unwrap().len() <= 8192);
    assert!(v["note"].as_str().unwrap().contains("bound"));
    assert_eq!(before, plan_sha(&ws.plan));
}

#[test]
fn codemode_confirm_prefix_dependencies_audit_ids_and_queue_discard() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let ctx = standalone_ctx(
        &ws.ws,
        &ws.plan,
        "prefix",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-prefix",
    );
    let src = r#"
        let p = preview("layer.create", #{ name: "wip" });
        let c1 = commit("layer.create", #{ name: "wip" });
        let c2 = commit("drawing.line.create", #{ layer: "wip", a_um: [0, 0], b_um: [1000, 0] });
        let dup = commit("layer.create", #{ name: "wip" });
        let b = commit_batch([
            #{ name: "layer.create", args: #{ name: "wip" } },
            #{ name: "drawing.line.create", args: #{ layer: "wip", a_um: [0, 0], b_um: [2000, 0] } }
        ]);
        #{ p_ok: p.ok, c1_ok: c1.ok, c2_ok: c2.ok,
           dup_ok: dup.ok, dup_code: dup.error.code,
           b_ok: b.ok, b_code: b.error.code,
           queued: c2.batch_size }
    "#;
    let out = run_script(&ctx, src, "prefix");
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.clone().unwrap();
    assert_eq!(v["p_ok"], true);
    assert_eq!(v["c1_ok"], true);
    assert_eq!(v["c2_ok"], true, "sequential dependency must resolve against the queued prefix");
    assert_eq!(v["dup_ok"], false);
    assert_eq!(v["dup_code"], codes::LOOP_FAILED);
    assert_eq!(v["b_ok"], false, "a conflicting whole batch must be refused");
    assert_eq!(v["b_code"], codes::LOOP_FAILED);
    assert_eq!(v["queued"], 2);
    let p = out.proposal.clone().expect("one proposal");
    assert_eq!(p.commands.len(), 2, "refused calls must not change the queue");
    assert_eq!(p.commands[0].name, "layer.create");
    assert_eq!(p.commands[1].name, "drawing.line.create");
    assert_eq!(p.commands[1].args["layer"], "wip");
    assert_eq!(before, plan_sha(&ws.plan), "confirm script must never write the plan");

    let records = json_lines(&audit_path(&ws.ws));
    let script_id = records[0]["script"].as_str().unwrap().to_string();
    assert_eq!(records[0]["event"], "script_start");
    let commits: Vec<&Value> = records.iter().filter(|r| r["event"] == "script_commit").collect();
    let queued: Vec<&&Value> = commits.iter().filter(|r| r["detail"]["queued"] == true).collect();
    let refused: Vec<&&Value> = commits.iter().filter(|r| r["detail"]["queued"] == false).collect();
    assert_eq!(queued.len(), 2, "{commits:?}");
    assert_eq!(refused.len(), 2, "{commits:?}");
    for r in &queued {
        assert_eq!(r["proposal_id"], p.id.as_str());
        assert_eq!(r["ok"], true);
        assert_eq!(r["detail"]["discarded"], false);
        assert_eq!(r["script"], script_id.as_str());
    }
    for r in &refused {
        assert!(r.get("proposal_id").is_none() || r["proposal_id"].is_null());
        assert_eq!(r["ok"], false);
        assert_eq!(r["actor"], "script:prefix");
    }
    let prop_recs: Vec<&Value> = records.iter().filter(|r| r["event"] == "proposal").collect();
    assert_eq!(prop_recs.len(), 1);
    assert_eq!(prop_recs[0]["proposal_id"], p.id.as_str());
    let end = records.last().unwrap();
    assert_eq!(end["event"], "script_end");
    assert_eq!(end["proposal_id"], p.id.as_str());
    assert_eq!(end["detail"]["queued_commands"], 2);

    // Accepting the 2-command proposal applies both atomically (new layer + line on it).
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let loop_cli = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), Duration::from_secs(30), None);
    let accepted = store.accept(&p.id, None, "human:independent", &loop_cli, &audit).unwrap();
    assert_eq!(accepted.proposal.state, ProposalState::Accepted);
    assert_eq!(accepted.batch_result["results"].as_array().unwrap().len(), 2);
    let report = loop_cli.report(&ws.plan).unwrap();
    assert!(report.contains("confirmed=13"), "{report}");

    // Failing script after queueing: buffered audit records are discarded without proposal id.
    let ws2 = temp_ws();
    let before2 = plan_sha(&ws2.plan);
    let ctx2 = standalone_ctx(
        &ws2.ws,
        &ws2.plan,
        "discard",
        standalone_permissions(CommitMode::Confirm, &[]),
        "s-discard",
    );
    let out = run_script(
        &ctx2,
        r#"
            let ok = commit("drawing.line.create", #{ layer: "curves", a_um: [0, 0], b_um: [1000, 0] });
            if !ok.ok { throw "unexpected"; }
            throw "boom after queue";
        "#,
        "discard",
    );
    assert!(!out.ok);
    assert!(out.proposal.is_none());
    assert_eq!(before2, plan_sha(&ws2.plan));
    assert!(ProposalStore::open(&proposals_path(&ws2.ws)).unwrap().list().unwrap().is_empty());
    let recs = json_lines(&audit_path(&ws2.ws));
    let q: Vec<&Value> = recs.iter().filter(|r| r["event"] == "script_commit").collect();
    assert_eq!(q.len(), 1);
    assert!(q[0].get("proposal_id").is_none() || q[0]["proposal_id"].is_null());
    assert_eq!(q[0]["ok"], false);
    assert_eq!(q[0]["detail"]["discarded"], true);
    assert!(recs.iter().all(|r| r["event"] != "proposal"));
    let end = recs.last().unwrap();
    assert_eq!(end["event"], "script_end");
    assert_eq!(end["ok"], false);
    assert_eq!(end["detail"]["queued_commands_discarded"], 1);

    // Agent tools.commands is enforced in code mode even though catalog() lists everything.
    let ws3 = temp_ws();
    let before3 = plan_sha(&ws3.plan);
    let spec = make_spec("code-allow", |v| {
        v["tools"]["commands"] = json!(["drawing.line.create"]);
        v["tools"]["code_mode"] = json!(true);
    });
    let ctx3 = agent_ctx(&spec, &ws3.ws, &ws3.plan, "s-agent-code");
    let out = run_script(
        &ctx3,
        r#"
            let cat = catalog();
            let has_erase = false;
            for c in cat { if c.name == "drawing.erase" { has_erase = true; } }
            let p = preview("drawing.erase", #{ id: "e1" });
            let c = commit("drawing.erase", #{ id: "e1" });
            #{ has_erase: has_erase, p_ok: p.ok, p_code: p.error.code, c_ok: c.ok, c_code: c.error.code }
        "#,
        "agent-code",
    );
    assert!(out.ok, "{:?}", out.error);
    let v = out.value.clone().unwrap();
    assert_eq!(v["has_erase"], true, "catalog() is the full catalog, information only");
    assert_eq!(v["p_ok"], false);
    assert_eq!(v["p_code"], codes::COMMAND_NOT_ALLOWED);
    assert_eq!(v["c_ok"], false);
    assert_eq!(v["c_code"], codes::COMMAND_NOT_ALLOWED);
    assert!(out.proposal.is_none());
    assert_eq!(before3, plan_sha(&ws3.plan));
}

// ============================================================================
// Proposals state machine
// ============================================================================

fn propose_line(ws: &TestWs, session: &str, y: i64) -> (Proposal, scarpa_agent::tools::ToolContext) {
    let spec = make_spec(&format!("prop-{}", session.replace('_', "-")), |v| {
        v["tools"]["commands"] = json!(["drawing.*"]);
    });
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, session);
    let tool = tool_for(&spec, "drawing_line_create");
    let out = ctx.execute_tool(
        &tool,
        &json!({"layer": "curves", "a_um": [0, y], "b_um": [5000, y], "mode": "commit"}),
    );
    let p = out.proposal.unwrap_or_else(|| panic!("proposal failed: {:?}", out.error));
    (p, ctx)
}

#[test]
fn proposal_lifecycle_stale_base_reject_and_accept_idempotence() {
    let ws = temp_ws();
    let original = fs::read(&ws.plan).unwrap();
    let before = plan_sha(&ws.plan);
    let (p1, _ctx) = propose_line(&ws, "s-life", 0);
    let (p2, _ctx2) = propose_line(&ws, "s-life", 1000);
    assert_ne!(p1.id, p2.id);
    assert_eq!(p1.base_sha256, before);
    assert_eq!(p2.base_sha256, before);
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let loop_cli = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), Duration::from_secs(30), None);

    // Unknown ids typed.
    for (id, expected) in [("p-missing-1", codes::PROPOSAL_NOT_FOUND)] {
        let err = store.accept(id, None, "human:t", &loop_cli, &audit).unwrap_err();
        assert_eq!(err.code, expected);
        let err = store.reject(id, "human:t", Some("nope"), &audit).unwrap_err();
        assert_eq!(err.code, expected);
    }
    assert!(store.get(&p1.id).unwrap().is_some());
    assert_eq!(store.peek_next_seq().unwrap(), 3);

    // Reject p2: plan untouched, fields set, audit record; duplicate reject / accept refused.
    let rejected = store.reject(&p2.id, "human:rejecter", Some("not now"), &audit).unwrap();
    assert_eq!(rejected.state, ProposalState::Rejected);
    assert_eq!(rejected.rejected.as_ref().unwrap().approver, "human:rejecter");
    assert_eq!(rejected.rejected.as_ref().unwrap().reason.as_deref(), Some("not now"));
    assert!(rejected.accepted.is_none());
    assert_eq!(before, plan_sha(&ws.plan));
    assert_eq!(
        store.accept(&p2.id, None, "human:t", &loop_cli, &audit).unwrap_err().code,
        codes::PROPOSAL_STATE
    );
    assert_eq!(
        store.reject(&p2.id, "human:t", None, &audit).unwrap_err().code,
        codes::PROPOSAL_STATE
    );
    let recs = json_lines(&audit_path(&ws.ws));
    let rej: Vec<&Value> = recs.iter().filter(|r| r["event"] == "proposal_rejected").collect();
    assert_eq!(rej.len(), 1);
    assert_eq!(rej[0]["proposal_id"], p2.id.as_str());
    assert_eq!(rej[0]["approver"], "human:rejecter");

    // Stale base: external plan modification refuses accept, leaves plan bytes as externally
    // written, proposal pending, and audits proposal_accept_failed.
    fs::write(&ws.plan, b"externally changed plan bytes").unwrap();
    let stale = store.accept(&p1.id, None, "human:t", &loop_cli, &audit).unwrap_err();
    assert_eq!(stale.code, codes::STALE_BASE, "{stale}");
    assert_eq!(fs::read(&ws.plan).unwrap(), b"externally changed plan bytes");
    let still = store.get(&p1.id).unwrap().unwrap();
    assert_eq!(still.state, ProposalState::Pending);
    assert!(still.accepted.is_none());
    let recs = json_lines(&audit_path(&ws.ws));
    let failed: Vec<&Value> = recs.iter().filter(|r| r["event"] == "proposal_accept_failed").collect();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["error"]["code"], codes::STALE_BASE);

    // Restore the original plan bytes: pending proposal accepts cleanly.
    fs::write(&ws.plan, &original).unwrap();
    let accepted = store.accept(&p1.id, None, "human:approver", &loop_cli, &audit).unwrap();
    assert_eq!(accepted.proposal.state, ProposalState::Accepted);
    let acc = accepted.proposal.accepted.as_ref().expect("acceptance record");
    assert_eq!(acc.approver, "human:approver");
    assert_eq!(acc.before_sha256, before);
    assert_eq!(acc.after_sha256, accepted.after_sha256);
    assert_ne!(before, accepted.after_sha256);
    assert_eq!(accepted.after_sha256, plan_sha(&ws.plan));
    assert!(!acc.affected_ids.is_empty());
    assert!(acc.register.starts_with("FACTS "), "{}", acc.register);
    assert!(acc.accepted_at.ends_with('Z') && acc.accepted_at.contains('T'), "{}", acc.accepted_at);
    assert_eq!(accepted.proposal.agent_id, "prop-s-life");
    assert_eq!(accepted.proposal.actor, "agent:prop-s-life");
    let report = loop_cli.report(&ws.plan).unwrap();
    assert!(report.contains("confirmed=13"), "{report}");
    // Same proposal cannot be accepted or rejected again.
    assert_eq!(
        store.accept(&p1.id, None, "human:t", &loop_cli, &audit).unwrap_err().code,
        codes::PROPOSAL_STATE
    );
    assert_eq!(
        store.reject(&p1.id, "human:t", None, &audit).unwrap_err().code,
        codes::PROPOSAL_STATE
    );
    // Accepted/rejected are persisted in the store file.
    let reopened = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    assert_eq!(reopened.get(&p1.id).unwrap().unwrap().state, ProposalState::Accepted);
    assert_eq!(reopened.get(&p2.id).unwrap().unwrap().state, ProposalState::Rejected);

    // Audit log is append-only: every line valid JSON with schema, seq monotonic per session.
    let recs = json_lines(&audit_path(&ws.ws));
    assert!(recs.len() > 5);
    let mut last_seq = 0u64;
    for r in &recs {
        assert_eq!(r["schema"], AUDIT_SCHEMA);
        let seq = r["seq"].as_u64().expect("seq");
        assert!(seq > last_seq, "audit seq must be strictly increasing: {seq} <= {last_seq}");
        last_seq = seq;
        assert!(r["ts"].as_str().unwrap().ends_with('Z'));
        assert!(r["actor"].is_string());
        assert!(r["event"].is_string());
    }
    assert!(recs.iter().any(|r| r["event"] == "proposal_accepted"));
    let accepted_rec = recs.iter().find(|r| r["event"] == "proposal_accepted").unwrap();
    assert_eq!(accepted_rec["approver"], "human:approver");
    assert_eq!(accepted_rec["proposal_id"], p1.id.as_str());
    assert!(!proposals_path(&ws.ws).with_extension("lock").exists());
}

#[test]
fn tampered_proposals_are_refused_without_writes_and_pristine_store_still_accepts() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let (p, _ctx) = propose_line(&ws, "s-tamper", 0);
    let pp = proposals_path(&ws.ws);
    let pristine = fs::read_to_string(&pp).unwrap();
    let loop_cli = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), Duration::from_secs(30), None);

    // Each case tampers the on-disk store in one way; accept must refuse typed and write nothing.
    let cases: Vec<(&str, Box<dyn Fn(&mut Value)>)> = vec![
        ("substituted command args with stale preview", Box::new(|v| {
            v["proposals"][0]["commands"][0]["args"]["b_um"] = json!([999999, 4242]);
        })),
        ("forged actor_kind human", Box::new(|v| {
            v["proposals"][0]["actor_kind"] = json!("human");
        })),
        ("forged actor label", Box::new(|v| {
            v["proposals"][0]["actor"] = json!("human:root");
        })),
        ("invalid agent id token", Box::new(|v| {
            v["proposals"][0]["agent_id"] = json!("bad id!");
        })),
        ("unknown command", Box::new(|v| {
            v["proposals"][0]["commands"][0]["name"] = json!("drawing.ghost");
        })),
        ("catalog-confirm destructive command", Box::new(|v| {
            v["proposals"][0]["commands"][0]["name"] = json!("drawing.trim");
        })),
        ("wrong command version", Box::new(|v| {
            v["proposals"][0]["commands"][0]["version"] = json!(2);
        })),
        ("unknown arg", Box::new(|v| {
            v["proposals"][0]["commands"][0]["args"]["secret"] = json!(true);
        })),
        ("missing required arg", Box::new(|v| {
            v["proposals"][0]["commands"][0]["args"].as_object_mut().unwrap().remove("layer");
        })),
        ("non-object args", Box::new(|v| {
            v["proposals"][0]["commands"][0]["args"] = json!("not an object");
        })),
        ("bad base_sha256 hex", Box::new(|v| {
            v["proposals"][0]["base_sha256"] = json!("NOT-A-SHA");
        })),
        ("preview.ok false", Box::new(|v| {
            v["proposals"][0]["preview"]["ok"] = json!(false);
        })),
        ("preview after hash mismatch", Box::new(|v| {
            v["proposals"][0]["preview"]["change"]["after_sha256"] = json!("0".repeat(64));
            v["proposals"][0]["preview"]["after_sha256"] = json!("0".repeat(64));
        })),
        ("empty commands", Box::new(|v| {
            v["proposals"][0]["commands"] = json!([]);
        })),
    ];
    for (label, mutate) in &cases {
        let mut v: Value = serde_json::from_str(&pristine).unwrap();
        mutate(&mut v);
        fs::write(&pp, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        let store = ProposalStore::open(&pp).expect("open tampered store");
        let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
        let err = store
            .accept(&p.id, None, "human:t", &loop_cli, &audit)
            .expect_err(label);
        assert_eq!(err.code, codes::PROPOSAL_INVALID, "case `{label}`: {err}");
        assert_eq!(before, plan_sha(&ws.plan), "case `{label}` must not touch the plan");
        let reopened = ProposalStore::open(&pp).unwrap();
        assert_eq!(
            reopened.get(&p.id).unwrap().unwrap().state,
            ProposalState::Pending,
            "case `{label}` leaves proposal pending"
        );
        // No lock or accept temp files left behind.
        assert!(!pp.with_extension("lock").exists(), "case `{label}` left lock file");
    }
    // The failed accepts were audited with the typed error.
    let recs = json_lines(&audit_path(&ws.ws));
    let fails: Vec<&Value> = recs.iter().filter(|r| r["event"] == "proposal_accept_failed").collect();
    assert_eq!(fails.len(), cases.len());
    assert!(fails.iter().all(|r| r["error"]["code"] == codes::PROPOSAL_INVALID));

    // Restore pristine store: accepts normally.
    fs::write(&pp, &pristine).unwrap();
    let store = ProposalStore::open(&pp).unwrap();
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let accepted = store.accept(&p.id, None, "human:t", &loop_cli, &audit).unwrap();
    assert_eq!(accepted.proposal.state, ProposalState::Accepted);
    assert_ne!(before, plan_sha(&ws.plan));

    // Missing plan file on accept: typed Io, proposal stays pending, plan absent.
    let ws2 = temp_ws();
    let (p2, _ctx2) = propose_line(&ws2, "s-missing", 0);
    let pp2 = proposals_path(&ws2.ws);
    fs::remove_file(&ws2.plan).unwrap();
    let store2 = ProposalStore::open(&pp2).unwrap();
    let audit2 = AuditLog::open(&audit_path(&ws2.ws)).unwrap();
    let err = store2.accept(&p2.id, None, "human:t", &loop_cli, &audit2).unwrap_err();
    assert_eq!(err.code, codes::IO, "{err}");
    assert_eq!(store2.get(&p2.id).unwrap().unwrap().state, ProposalState::Pending);
    assert!(!ws2.plan.exists());
}

// ============================================================================
// Session safety — provider failure and multiple proposals
// ============================================================================

struct FailingSecondTurnProvider {
    turns: usize,
}

impl ModelProvider for FailingSecondTurnProvider {
    fn name(&self) -> &str {
        "fail-second"
    }
    fn complete(&mut self, _request: &CompletionRequest) -> scarpa_agent::AgentResult<CompletionResponse> {
        self.turns += 1;
        if self.turns == 1 {
            return Ok(CompletionResponse {
                text: "proposing".into(),
                tool_calls: vec![ToolCall::new(
                    "c1",
                    "drawing_line_create",
                    json!({"layer": "curves", "a_um": [0, 0], "b_um": [50000, 0], "mode": "commit"}),
                )],
                usage: None,
                finish_reason: Some("tool_calls".into()),
            });
        }
        Err(scarpa_agent::AgentError::new(codes::PROVIDER_ERROR, "simulated provider outage"))
    }
}

struct ScriptedTurnsProvider {
    turns: Vec<Vec<ToolCall>>,
    next: usize,
}

impl ModelProvider for ScriptedTurnsProvider {
    fn name(&self) -> &str {
        "scripted-turns"
    }
    fn complete(&mut self, _request: &CompletionRequest) -> scarpa_agent::AgentResult<CompletionResponse> {
        let calls = if self.next < self.turns.len() {
            self.turns[self.next].clone()
        } else {
            Vec::new()
        };
        self.next += 1;
        let empty = calls.is_empty();
        Ok(CompletionResponse {
            text: if empty { "done".into() } else { format!("turn {}", self.next) },
            tool_calls: calls,
            usage: None,
            finish_reason: Some(if empty { "stop".into() } else { "tool_calls".into() }),
        })
    }
}

#[test]
fn failed_provider_run_never_auto_accepts_but_explicit_accept_works() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let spec = checked_spec(&base_spec("provider-fail"));
    let mut session = spawn_session(
        spec,
        &ws.ws,
        &ws.plan,
        "s-pfail",
        Box::new(FailingSecondTurnProvider { turns: 0 }),
    );
    let report = session.run("Draw a line", &Default::default());
    assert!(!report.ok);
    assert_eq!(report.summary.stop_reason, codes::PROVIDER_ERROR);
    assert!(!report.accept_eligible());
    assert_eq!(report.summary.proposal_ids.len(), 1);
    assert_eq!(before, plan_sha(&ws.plan));
    let err = session
        .accept_run_proposals(&report, Some(&ws.plan), "human:cli")
        .unwrap_err();
    assert_eq!(err.code, codes::RUN_FAILED);
    assert_eq!(before, plan_sha(&ws.plan));
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    let id = &report.summary.proposal_ids[0];
    assert_eq!(store.get(id).unwrap().unwrap().state, ProposalState::Pending);
    // Explicit human acceptance still works.
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let loop_cli = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), Duration::from_secs(30), None);
    let out = store.accept(id, Some(&ws.plan), "human:explicit", &loop_cli, &audit).unwrap();
    assert_eq!(out.proposal.state, ProposalState::Accepted);
    assert_ne!(before, plan_sha(&ws.plan));
}

#[test]
fn completed_run_multiple_proposals_accepts_first_and_reports_stale_second() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let spec = checked_spec(&base_spec("multi-proposal"));
    let provider = Box::new(ScriptedTurnsProvider {
        turns: vec![
            vec![ToolCall::new(
                "c1",
                "drawing_line_create",
                json!({"layer": "curves", "a_um": [0, 0], "b_um": [50000, 0], "mode": "commit"}),
            )],
            vec![ToolCall::new(
                "c2",
                "drawing_line_create",
                json!({"layer": "curves", "a_um": [0, 10000], "b_um": [50000, 10000], "mode": "commit"}),
            )],
        ],
        next: 0,
    });
    let mut session = spawn_session(spec, &ws.ws, &ws.plan, "s-multi", provider);
    let report = session.run("Draw two lines", &Default::default());
    assert!(report.ok, "{:?}", report.errors());
    assert!(report.accept_eligible());
    assert_eq!(report.summary.proposal_ids.len(), 2);
    assert_eq!(before, plan_sha(&ws.plan));
    let acceptance = session
        .accept_run_proposals(&report, Some(&ws.plan), "human:approver")
        .expect("completed run eligible");
    assert_eq!(acceptance.accepted.len(), 1);
    assert_eq!(acceptance.failures.len(), 1);
    let (failed_id, failed_err) = &acceptance.failures[0];
    assert_eq!(failed_id, &report.summary.proposal_ids[1]);
    assert_eq!(failed_err.code, codes::STALE_BASE, "{failed_err}");
    let after = plan_sha(&ws.plan);
    assert_ne!(before, after);
    let store = ProposalStore::open(&proposals_path(&ws.ws)).unwrap();
    assert_eq!(
        store.get(&report.summary.proposal_ids[0]).unwrap().unwrap().state,
        ProposalState::Accepted
    );
    assert_eq!(
        store.get(&report.summary.proposal_ids[1]).unwrap().unwrap().state,
        ProposalState::Pending
    );
    let recs = json_lines(&audit_path(&ws.ws));
    assert_eq!(recs.iter().filter(|r| r["event"] == "proposal_accepted").count(), 1);
    let failed: Vec<&Value> = recs.iter().filter(|r| r["event"] == "proposal_accept_failed").collect();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["error"]["code"], codes::STALE_BASE);
    // The second proposal now has a stale base for explicit acceptance too.
    let audit = AuditLog::open(&audit_path(&ws.ws)).unwrap();
    let loop_cli = scarpa_agent::loop_cli::LoopCli::new(loop_exe(), Duration::from_secs(30), None);
    let err = store
        .accept(&report.summary.proposal_ids[1], None, "human:t", &loop_cli, &audit)
        .unwrap_err();
    assert_eq!(err.code, codes::STALE_BASE);
    assert_eq!(after, plan_sha(&ws.plan));
}

// ============================================================================
// Mock provider path confinement + CLI exit codes / typed errors
// ============================================================================

fn cli_in(ws: &Path, args: &[&str]) -> CliOut {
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

#[test]
fn cli_mock_scenario_paths_are_confined_and_exit_codes_are_typed() {
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    // Outside scenario file exists (a sibling in the parent temp directory) and must never be
    // read through model.model; "../x.json" is refused at spec validation.
    let outside_name = format!("scarpa-independent-outside-{}.json", std::process::id());
    let outside_scenario = ws.ws.join("..").join(&outside_name);
    write_json(&outside_scenario, &scenario(json!([]), "OUTSIDE-SECRET"));
    let bad_spec = {
        let mut v = base_spec("escape-agent");
        v["model"] = json!({"provider": "mock", "model": format!("../{outside_name}")});
        v
    };
    write_json(&ws.ws.join("bad-agents").join("escape.json"), &bad_spec);
    let bad_agents = ws.ws.join("bad-agents");
    for args in [
        vec!["list", "--agents-dir", bad_agents.to_str().unwrap()],
        vec!["run", "--agent", "escape-agent", "--plan", ws.plan.to_str().unwrap(), "--prompt", "hi", "--agents-dir", bad_agents.to_str().unwrap()],
    ] {
        let out = cli_in(&ws.ws, &args);
        assert_eq!(out.code, Some(1), "{args:?}: stderr={}", out.stderr);
        assert!(out.stderr.contains("InvalidSpec"), "{args:?}: {}", out.stderr);
        assert!(out.stderr.contains("scarpa-agent for "), "{args:?}: {}", out.stderr);
        assert!(!out.stdout.contains("OUTSIDE-SECRET"), "{args:?}: {}", out.stdout);
    }
    assert_eq!(before, plan_sha(&ws.plan));

    // A confined nested scenario works end to end.
    write_file(
        &ws.ws.join("scenarios").join("demo.json"),
        &serde_json::to_string(&scenario(json!([]), "Confined scenario reply.")).unwrap(),
    );
    let good_spec = {
        let mut v = base_spec("confined-agent");
        v["model"] = json!({"provider": "mock", "model": "scenarios/demo.json"});
        v
    };
    write_json(&ws.ws.join("agents-good").join("confined.json"), &good_spec);
    let agents_good = ws.ws.join("agents-good");
    let out = cli_in(
        &ws.ws,
        &[
            "run",
            "--agent",
            "confined-agent",
            "--plan",
            ws.plan.to_str().unwrap(),
            "--prompt",
            "hello",
            "--agents-dir",
            agents_good.to_str().unwrap(),
            "--workspace",
            ws.ws.to_str().unwrap(),
        ],
    );
    assert_eq!(out.code, Some(0), "stdout={} stderr={}", out.stdout, out.stderr);
    assert!(out.stdout.contains("Confined scenario reply."), "{}", out.stdout);
    assert_eq!(before, plan_sha(&ws.plan));

    // Exit code 2 for usage errors (no plan write, typed `for usage:` stderr).
    write_file(&ws.ws.join("probe.rhai"), "1");
    let script_file = ws.ws.join("probe.rhai");
    let script = script_file.to_str().unwrap();
    let plan_s = ws.plan.to_str().unwrap();
    let usage_cases: Vec<Vec<&str>> = vec![
        vec![],
        vec!["bogus"],
        vec!["run"],
        vec!["run", "--agent", "drafter"],
        vec!["run", "--agent", "drafter", "--plan", plan_s],
        vec!["script"],
        vec!["script", "--file", "x.rhai"],
        vec!["script", "--file", script, "--plan", plan_s, "--preview", "--propose"],
        vec!["script", "--file", script, "--plan", plan_s, "--permissions", "auto"],
        vec!["script", "--file", script, "--plan", plan_s, "--permissions", "confirm", "--allow-command", "drawing.line.create"],
        vec!["script", "--file", script, "--plan", plan_s, "--permissions", "auto", "--allow-command", "drawing.erase"],
        vec!["script", "--file", script, "--plan", plan_s, "--permissions", "auto", "--allow-command", "report"],
        vec!["script", "--file", script, "--plan", plan_s, "--timeout-ms", "10"],
        vec!["script", "--file", script, "--plan", plan_s, "--max-ops", "0"],
        vec!["script", "--file", script, "--plan", plan_s, "--name", "bad name"],
        vec!["proposals"],
        vec!["proposals", "accept"],
    ];
    for args in usage_cases {
        let out = cli_in(&ws.ws, &args);
        assert_eq!(out.code, Some(2), "usage case {args:?}: stdout={} stderr={}", out.stdout, out.stderr);
        assert!(out.stderr.contains("scarpa-agent for usage:"), "{args:?}: {}", out.stderr);
    }
    // Exit code 1 typed runtime errors: unknown agent/proposal, missing script file, invalid spec.
    write_file(&ws.ws.join("agents-bad").join("bad.json"), "{not json");
    let proposals_path_s = proposals_path(&ws.ws);
    let agents_bad_s = ws.ws.join("agents-bad");
    // Also keep the escape-agent run with an explicit --agents-dir outside `<workspace>/agents`.
    let runtime_cases: Vec<(Vec<&str>, &str)> = vec![
        (vec!["run", "--agent", "no-such", "--plan", ws.plan.to_str().unwrap(), "--prompt", "x"], "UnknownAgent"),
        (vec!["show", "no-such"], "UnknownAgent"),
        (vec!["proposals", "accept", "p-missing-9", "--proposals", proposals_path_s.to_str().unwrap()], "ProposalNotFound"),
        (vec!["script", "--file", "does-not-exist.rhai", "--plan", ws.plan.to_str().unwrap()], "Io"),
        (vec!["list", "--agents-dir", agents_bad_s.to_str().unwrap()], "InvalidSpec"),
    ];
    for (args, code) in runtime_cases {
        let out = cli_in(&ws.ws, &args);
        assert_eq!(out.code, Some(1), "runtime case {args:?}: stdout={} stderr={}", out.stdout, out.stderr);
        assert!(out.stderr.contains("scarpa-agent for "), "{args:?}: {}", out.stderr);
        assert!(out.stderr.contains(code), "runtime case {args:?}: {}", out.stderr);
    }
    assert_eq!(before, plan_sha(&ws.plan));
    let _ = fs::remove_file(&outside_scenario);
}

#[test]
fn mock_scenario_validation_is_strict_and_typed() {
    use scarpa_agent::provider::MockScenario;
    let b = MockScenario::parse(&format!("\u{feff}{}", json!({"schema":"scarpa.agent.mock/1","turns":[],"final_text":"ok"})))
        .expect("BOM tolerated");
    assert_eq!(b.turns.len(), 0);
    assert_eq!(b.final_text.as_deref(), Some("ok"));
    for (label, text) in [
        ("malformed", "{not json".to_string()),
        ("wrong schema", json!({"schema":"scarpa.agent.mock/2","turns":[]}).to_string()),
        ("unknown top-level field", json!({"turns":[],"shell":true}).to_string()),
        ("unknown turn field", json!({"turns":[{"text":"x","extra":1}]}).to_string()),
        ("unknown call field", json!({"turns":[{"tool_calls":[{"name":"report","extra":1}]}]}).to_string()),
        ("too many turns", json!({"turns": vec![json!({}); 1001]}).to_string()),
        ("too many calls in turn", json!({"turns":[{"tool_calls": vec![json!({"name":"report"}); 1001]}]}).to_string()),
        ("empty call name", json!({"turns":[{"tool_calls":[{"name":""}]}]}).to_string()),
        ("long call name", json!({"turns":[{"tool_calls":[{"name":"x".repeat(129)}]}]}).to_string()),
    ] {
        let err = MockScenario::parse(&text).err().unwrap_or_else(|| panic!("case `{label}` must fail"));
        assert_eq!(err.code, codes::PROVIDER_CONFIG, "case `{label}`: {err}");
    }
    // Bounds themselves are inclusive: 1000 turns / calls accepted.
    assert!(MockScenario::parse(&json!({"turns": vec![json!({}); 1000]}).to_string()).is_ok());
    assert!(MockScenario::parse(&json!({"turns":[{"tool_calls": vec![json!({"name":"report"}); 1000]}]}).to_string()).is_ok());
    // Missing optional fields default cleanly.
    let empty = MockScenario::parse("{}").expect("all fields optional except schema check");
    assert!(empty.turns.is_empty());
    assert!(empty.final_text.is_none());
}

#[test]
fn audit_log_is_append_only_typed_on_bad_paths_and_continues_sequences() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("custom").join("audit.jsonl");
    let log = AuditLog::open(&path).unwrap();
    let r1 = log
        .log(
            AuditDraft::new("session-a", "agent:drafter", "tool_call")
                .tool("report")
                .args(json!({"unicode": "墙体", "nested": [1, {"k": null}]}))
                .ok(true),
        )
        .unwrap();
    let r2 = log
        .log(
            AuditDraft::new("session-b", "script:x", "preview")
                .tool("drawing.line.create")
                .args(json!({"a": 1}))
                .ok(false)
                .error(&scarpa_agent::AgentError::new(codes::LOOP_FAILED, "bad args")),
        )
        .unwrap();
    let r3 = log
        .log(AuditDraft::new("session-a", "agent:drafter", "proposal"))
        .unwrap();
    assert_eq!((r1.seq, r2.seq, r3.seq), (1, 1, 2));
    let prefix = fs::read(&path).unwrap();

    // A fresh handle continues per-session sequences and appends without touching existing bytes.
    let log2 = AuditLog::open(&path).unwrap();
    let r4 = log2
        .log(AuditDraft::new("session-a", "agent:drafter", "script_end"))
        .unwrap();
    assert_eq!(r4.seq, 3);
    let after = fs::read(&path).unwrap();
    assert!(after.starts_with(&prefix), "audit log must be append-only (prefix preserved byte-for-byte)");
    assert!(after.len() > prefix.len());

    let lines = json_lines(&path);
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0]["schema"], AUDIT_SCHEMA);
    assert_eq!(lines[0]["seq"], 1);
    assert_eq!(lines[0]["args"]["unicode"], "墙体");
    assert_eq!(lines[0]["args"]["nested"][1]["k"], Value::Null);
    assert_eq!(lines[1]["error"]["code"], codes::LOOP_FAILED);
    let err = scarpa_agent::audit::read_audit_records(&path).unwrap();
    assert_eq!(err.len(), 4);

    // Audit path pointing at a directory is a typed Io error.
    let err = AuditLog::open(dir.path()).unwrap_err();
    assert_eq!(err.code, codes::IO);

    // Logging into a path whose parent is a file fails typed IO (not silent).
    let file_parent = dir.path().join("plain.txt");
    fs::write(&file_parent, b"x").unwrap();
    let bad = AuditLog::open(&file_parent.join("audit.jsonl"));
    match bad {
        Ok(log) => {
            let err = log
                .log(AuditDraft::new("s", "agent:s", "tool_call"))
                .unwrap_err();
            assert_eq!(err.code, codes::IO);
        }
        Err(e) => assert_eq!(e.code, codes::IO),
    }
}

#[test]
fn context_bounds_flags_and_defaults_match_the_contract() {
    let ws = temp_ws();
    let _ = ws;
    let mut v = base_spec("ctx");
    v["context"] = json!({"selection": true, "active_space": true, "report": true, "nearby": true, "conventions": true});
    let spec = checked_spec(&v);
    let layers: Vec<Value> = (0..200)
        .map(|i| json!({"name": format!("layer-{i}"), "visible": true}))
        .collect();
    let entities: Vec<Value> = (0..300)
        .map(|i| json!({"id": format!("e{i}"), "kind": "line", "layer": "layer-0", "state": if i % 2 == 0 { "confirmed" } else { "proposed" }, "a_um": [0, 0], "b_um": [i, i]}))
        .collect();
    let plan = json!({
        "schema": "scarpa.plan/1", "name": "CTX-PLAN",
        "paper": {"width_um": 420000, "height_um": 297000},
        "layers": layers, "entities": entities, "sheets": []
    });
    let selection: Vec<String> = (0..130).map(|i| format!("e{i}")).collect();
    let ctx = SessionContext {
        selection,
        active_space: Some("layout1".into()),
        conventions: Some("c ".repeat(5000)),
        notes: Some("n ".repeat(5000)),
    };
    let report = format!("plan CTX-PLAN\nregister FACTS 0 / DERIVED 0\n{}\n", "line ".repeat(4000));
    let value = build_context(&spec, &plan, Some(&report), &ctx, &[]);
    assert_eq!(value["active_space"]["exists"], false, "layout1 is not a sheet in this plan");
    assert_eq!(value["selection"]["omitted"], 130 - 64);
    assert_eq!(value["selection"]["entities"].as_array().unwrap().len(), 64);
    assert_eq!(value["selection"]["entities"][0]["exists"], true);
    assert_eq!(value["selection"]["entities"][0]["state"], "confirmed");
    assert_eq!(value["nearby"]["entities"].as_array().unwrap().len(), 16);
    assert!(value["report"]["register"].is_string());
    let bounded = render_context_bounded(&value, MAX_CONTEXT_BYTES);
    assert!(bounded.len() <= MAX_CONTEXT_BYTES, "context was {} bytes", bounded.len());
    let parsed: Value = serde_json::from_str(&bounded).expect("valid JSON");
    assert_eq!(parsed["context_truncated"], true);
    assert!(parsed["plan"]["name"].as_str().unwrap_or("CTX-PLAN").len() > 0);

    // Flags off omit sections; report off omits report even when provided.
    let mut v_off = base_spec("ctx-off");
    v_off["context"] = json!({"selection": false, "active_space": false, "report": false, "nearby": false, "conventions": false});
    let spec_off = checked_spec(&v_off);
    let value_off = build_context(&spec_off, &plan, Some(&report), &ctx, &[]);
    let obj = value_off.as_object().unwrap();
    for key in ["selection", "active_space", "report", "nearby", "conventions", "project_notes", "recent_proposals"] {
        assert!(!obj.contains_key(key), "flag off should omit `{key}`");
    }
    assert!(obj.contains_key("plan"), "plan summary is always present when read=true");

    // recent proposals capped to the last 5.
    let recent: Vec<scarpa_agent::proposals::ProposalSummary> = (0..8)
        .map(|i| scarpa_agent::proposals::ProposalSummary {
            id: format!("p-s-{i}"),
            agent_id: "a".into(),
            session: "s".into(),
            seq: i as u64 + 1,
            state: ProposalState::Pending,
            actor: "agent:a".into(),
            created_at: "2027-01-01T00:00:00Z".into(),
            command_count: 1,
            commands: vec!["drawing.line.create".into()],
            affected_ids: vec!["e0".into()],
            register: "r".into(),
            base_sha256: "x".into(),
            source: "tool".into(),
        })
        .collect();
    let value_recent = build_context(&spec_off, &plan, None, &SessionContext::empty(), &recent);
    let arr = value_recent["recent_proposals"].as_array().unwrap();
    assert_eq!(arr.len(), 5);
    assert_eq!(arr[0]["id"], "p-s-3");
    assert_eq!(arr[4]["id"], "p-s-7");

    // Path defaults live under the workspace `.scarpa-agent` directory.
    let ws_path = Path::new("some-workspace");
    assert_eq!(agent_state_dir(ws_path), ws_path.join(".scarpa-agent"));
    assert_eq!(default_audit_path(ws_path), ws_path.join(".scarpa-agent").join("audit.jsonl"));
    assert_eq!(default_proposals_path(ws_path), ws_path.join(".scarpa-agent").join("proposals.json"));
}
