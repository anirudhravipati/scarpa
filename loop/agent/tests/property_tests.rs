//! Property tests (review 008a P2-F baseline; the independent test/property pod may extend):
//! glob semantics, spec parsing/round-trip and permission invariants, auto-commit allowlist
//! against the live catalog, permission-gate pure predicates, and the context bound / read:false
//! guarantee.

mod common;

use common::*;
use proptest::prelude::*;
use scarpa_agent::catalog::CommandCatalog;
use scarpa_agent::context::{build_context, render_context_bounded, SessionContext, MAX_CONTEXT_BYTES};
use scarpa_agent::glob::{any_pattern_matches, pattern_matches, validate_pattern};
use scarpa_agent::proposals::{ProposalState, ProposalSummary};
use scarpa_agent::spec::{is_destructive_name, AgentSpec, CommitMode, Permissions};
use scarpa_agent::tools::AgentPolicy;
use serde_json::{json, Value};
use std::sync::OnceLock;

fn live_catalog() -> &'static CommandCatalog {
    static CATALOG: OnceLock<CommandCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        CommandCatalog::load_from_exe(&loop_exe())
            .unwrap_or_else(|e| panic!("{} catalog: {e}", exe_name("scarpa-loop")))
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    #[test]
    fn glob_patterns_follow_their_definition(
        a in "[a-z][a-z0-9_]{0,6}",
        b in "[a-z][a-z0-9_]{0,6}",
        c in "[a-z][a-z0-9_]{0,6}",
    ) {
        let name = format!("{a}.{b}.{c}");
        prop_assert!(validate_pattern(&name).is_ok());
        prop_assert!(validate_pattern("*").is_ok());
        let longer = format!("{name}.x");
        prop_assert!(pattern_matches("*", &name));
        prop_assert!(pattern_matches(&name, &name));
        prop_assert!(!pattern_matches(&name, &longer));
        prop_assert!(!pattern_matches(&longer, &name));

        let ns = format!("{a}.*");
        let ns_prefix = format!("{a}.");
        prop_assert!(validate_pattern(&ns).is_ok());
        prop_assert_eq!(pattern_matches(&ns, &name), name.starts_with(&ns_prefix));
        prop_assert!(pattern_matches(&ns, &name));

        let prefix = format!("{a}*");
        prop_assert!(validate_pattern(&prefix).is_ok());
        prop_assert_eq!(pattern_matches(&prefix, &name), name.starts_with(&a));
        prop_assert!(pattern_matches(&prefix, &name));

        // Wildcards are only allowed as a single trailing star.
        let mid = format!("{a}*{b}");
        let lead = format!("*{a}");
        let inner = format!("{a}.*.{b}");
        let doubled = format!("{a}..{b}");
        prop_assert!(validate_pattern(&mid).is_err());
        prop_assert!(validate_pattern(&lead).is_err());
        prop_assert!(validate_pattern(&inner).is_err());
        prop_assert!(validate_pattern(&doubled).is_err());
        prop_assert!(validate_pattern("").is_err());

        let pats = vec![ns.clone(), name.clone(), "zzz.*".to_string(), format!("{b}*")];
        prop_assert_eq!(
            any_pattern_matches(&pats, &name),
            pats.iter().any(|p| pattern_matches(p, &name))
        );
        prop_assert!(any_pattern_matches(&pats, &name));
    }
}

/// Raw (often inconsistent) spec values built from random pieces; accepted specs must satisfy
/// every permission invariant, and every accepted spec must round-trip through its own JSON.
fn raw_spec_value() -> impl Strategy<Value = Value> {
    (
        "[a-z][a-z0-9_.-]{0,10}",
        any::<bool>(),
        any::<bool>(),
        0usize..3,
        prop::collection::vec(
            prop_oneof![
                Just("drawing.line.create"),
                Just("drawing.erase"),
                Just("drawing.*"),
                Just("layer.set"),
                Just("drawing.accept"),
                Just("layer.create"),
                Just("drawing.polyline.create"),
                Just("bogus.command"),
            ],
            0..4,
        ),
        prop::collection::vec(
            prop_oneof![
                Just("drawing.line.create"),
                Just("drawing.erase"),
                Just("drawing.*"),
                Just("layer.set"),
                Just("drawing.accept"),
                Just("layer.create"),
                Just("sheet.viewport.delete"),
                Just("not-a-command"),
            ],
            0..3,
        ),
        any::<bool>(),
        any::<u64>(),
        any::<u64>(),
    )
        .prop_map(|(id, read, preview, commit_idx, tool_cmds, allow, code_mode, budget, timeout)| {
            let commit = ["never", "confirm", "auto"][commit_idx % 3];
            let queries = if read {
                vec!["report", "commands"]
            } else {
                vec!["commands"]
            };
            let sensors: Vec<&str> = if read { vec!["dxf"] } else { vec![] };
            json!({
                "schema": "scarpa.agent/1",
                "id": id,
                "name": "Property Agent",
                "version": 1,
                "model": { "provider": "mock", "model": "scripted" },
                "instructions": "prop",
                "tools": { "commands": tool_cmds, "queries": queries, "sensors": sensors, "code_mode": code_mode },
                "permissions": {
                    "read": read,
                    "preview": preview,
                    "commit": commit,
                    "commit_command_allow": allow,
                    "max_commands_per_run": 1 + (budget % 2000) as usize,
                    "max_script_ops": 1 + (budget % 500_000),
                    "timeout_ms": 100 + (timeout % 300_000),
                }
            })
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn accepted_specs_obey_permission_invariants_and_roundtrip(v in raw_spec_value()) {
        if let Ok(spec) = AgentSpec::from_value(&v) {
            let p = &spec.permissions;
            if p.commit == CommitMode::Auto {
                prop_assert!(!p.commit_command_allow.is_empty());
                for name in &p.commit_command_allow {
                    prop_assert!(!name.contains('*'), "wildcard allowlist entry {name}");
                    prop_assert!(!is_destructive_name(name), "destructive allowlist entry {name}");
                    prop_assert!(any_pattern_matches(&spec.tools.commands, name), "allowlist entry {name} not covered by tools.commands");
                }
            } else {
                prop_assert!(p.commit_command_allow.is_empty(), "allowlist only valid with commit=auto");
            }
            if p.preview {
                prop_assert!(p.read, "preview requires read");
            }
            if p.commit != CommitMode::Never {
                prop_assert!(p.preview, "commit requires preview");
                prop_assert!(p.read, "commit requires read");
            }
            if spec.tools.code_mode {
                prop_assert!(p.read, "code mode requires read");
            }
            if !p.read {
                for q in &spec.tools.queries {
                    prop_assert_eq!(q.as_str(), "commands");
                }
                prop_assert!(spec.tools.sensors.is_empty());
                prop_assert!(!p.preview && p.commit == CommitMode::Never);
            }
            prop_assert!((1..=10_000).contains(&p.max_commands_per_run));
            prop_assert!((1..=10_000_000).contains(&p.max_script_ops));
            prop_assert!((100..=3_600_000).contains(&p.timeout_ms));

            // Serialize -> parse round-trip is loss-free for every accepted spec.
            let text = spec.to_pretty_json();
            let again = AgentSpec::parse(&text, None).expect("serialized spec reparses");
            prop_assert_eq!(&again, &spec);
            // And loading the reparsed value applies the same invariants.
            let third = AgentSpec::from_value(&serde_json::to_value(&again).unwrap()).unwrap();
            prop_assert_eq!(third, spec);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    #[test]
    fn wellformed_specs_always_parse_and_roundtrip(
        id in "[a-z][a-z0-9-]{0,10}",
        // First character is non-space so a whitespace-only name can never be generated (the
        // spec validator correctly refuses those; product strictness stays).
        name in "[A-Za-z0-9._-][A-Za-z0-9 ._-]{0,39}",
        tools in prop::collection::vec(
            prop_oneof![Just("drawing.*"), Just("layer.set"), Just("sheet.*"), Just("layer.create")],
            0..3,
        ),
        allow_pick in prop::collection::vec(0usize..3, 0..3),
        auto in any::<bool>(),
        read in any::<bool>(),
    ) {
        // Deduplicate tool patterns (duplicates are refused by validation).
        let mut unique_tools: Vec<String> = Vec::new();
        for t in &tools {
            if !unique_tools.iter().any(|u| u == t) {
                unique_tools.push((*t).to_string());
            }
        }
        let tools = unique_tools;
        // Make a coherent policy: any read=false spec has preview=false, commit=never; an auto
        // allowlist only picks safe commands covered by tools.commands.
        let safe_covered: Vec<&str> = ["drawing.line.create", "drawing.polyline.create", "layer.create"]
            .into_iter()
            .filter(|n| tools.iter().any(|p| pattern_matches(p, n)))
            .collect();
        let (commit, preview, allow) = if !read {
            ("never", false, Vec::new())
        } else if auto && !safe_covered.is_empty() {
            let mut picked: Vec<String> = Vec::new();
            for i in &allow_pick {
                let n = safe_covered[i % safe_covered.len()].to_string();
                if !picked.contains(&n) {
                    picked.push(n);
                }
            }
            if picked.is_empty() {
                picked.push(safe_covered[0].to_string());
            }
            ("auto", true, picked)
        } else {
            ("confirm", true, Vec::new())
        };
        let queries: Vec<&str> = if read { vec!["commands"] } else { vec!["commands"] };
        let v = json!({
            "schema": "scarpa.agent/1",
            "id": id,
            "name": name,
            "version": 1,
            "model": { "provider": "mock", "model": "scripted" },
            "instructions": "prop",
            "tools": { "commands": tools, "queries": queries, "sensors": [], "code_mode": false },
            "permissions": {
                "read": read,
                "preview": preview,
                "commit": commit,
                "commit_command_allow": allow,
                "max_commands_per_run": 50,
                "max_script_ops": 1000,
                "timeout_ms": 5000,
            }
        });
        let spec = AgentSpec::from_value(&v).expect("well-formed spec must parse");
        prop_assert_eq!(spec.permissions.read, read);
        prop_assert_eq!(spec.permissions.commit, match commit { "never" => CommitMode::Never, "confirm" => CommitMode::Confirm, _ => CommitMode::Auto });
        let again = AgentSpec::parse(&spec.to_pretty_json(), None).expect("roundtrip");
        prop_assert_eq!(again, spec);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn auto_allowlist_is_admitted_exactly_for_exact_non_destructive_envelope_commands(
        picks in prop::collection::vec(0usize..64, 1..5),
    ) {
        let cat = live_catalog();
        let envelope: Vec<&scarpa_agent::catalog::CommandInfo> = cat.envelope_commands().collect();
        prop_assert!(envelope.len() >= 21);
        let mut names: Vec<String> = Vec::new();
        for i in &picks {
            let n = envelope[i % envelope.len()].name.clone();
            if !names.contains(&n) {
                names.push(n);
            }
        }
        let v = json!({
            "schema": "scarpa.agent/1", "id": "prop-auto", "name": "Prop", "version": 1,
            "model": { "provider": "mock", "model": "scripted" }, "instructions": "x",
            "tools": { "commands": ["*"] },
            "permissions": {
                "read": true, "preview": true, "commit": "auto", "commit_command_allow": names,
                "max_commands_per_run": 10, "max_script_ops": 100, "timeout_ms": 1000
            }
        });
        let statically_destructive = names.iter().any(|n| is_destructive_name(n));
        let catalog_destructive = names
            .iter()
            .any(|n| cat.find(n).map(|c| c.is_destructive()).unwrap_or(true));
        let parsed = AgentSpec::from_value(&v);
        if statically_destructive {
            // Name-rule destructive entries are refused by spec parsing itself.
            let err = parsed.unwrap_err();
            prop_assert_eq!(err.code, "InvalidSpec");
        } else {
            let spec = parsed.expect("syntactically valid exact allowlist must parse");
            let validated = spec.validate_against(cat);
            if catalog_destructive {
                // Catalog requires_confirm commands (e.g. drawing.trim) are refused against the
                // live catalog even though the name rule alone cannot see them.
                prop_assert!(validated.is_err(), "catalog-destructive allowlist must be refused");
            } else {
                validated.expect("non-destructive exact allowlist must validate against the live catalog");
                for n in &names {
                    prop_assert!(spec.permissions.auto_allows(n));
                    prop_assert!(!cat.find(n).unwrap().is_destructive());
                }
                // Commands outside the allowlist are never auto-allowed.
                for c in cat.envelope_commands() {
                    prop_assert_eq!(spec.permissions.auto_allows(&c.name), names.contains(&c.name));
                }
            }
        }
        // Destructive catalog commands (name rule or catalog requires_confirm) are never
        // admitted into an auto allowlist; the pure name rule also never auto-allows them.
        for c in cat.envelope_commands().filter(|c| c.is_destructive()) {
            let single = json!({
                "schema": "scarpa.agent/1", "id": "prop-auto-one", "name": "Prop", "version": 1,
                "model": { "provider": "mock", "model": "scripted" }, "instructions": "x",
                "tools": { "commands": ["*"] },
                "permissions": {
                    "read": true, "preview": true, "commit": "auto", "commit_command_allow": [c.name],
                    "max_commands_per_run": 10, "max_script_ops": 100, "timeout_ms": 1000
                }
            });
            let admitted = AgentSpec::from_value(&single).and_then(|s| s.validate_against(cat));
            prop_assert!(admitted.is_err(), "destructive {} admitted into auto allowlist", c.name);
            let perms = Permissions::for_standalone_script(CommitMode::Auto, vec![c.name.clone()]);
            if is_destructive_name(&c.name) {
                prop_assert!(!perms.auto_allows(&c.name));
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn auto_allows_requires_auto_mode_membership_and_non_destructive(
        allowlist in prop::collection::vec("[a-z][a-z0-9_.-]{0,10}", 0..5),
        cmd in "[a-z][a-z0-9_.-]{0,10}",
        mode_idx in 0usize..3,
    ) {
        let mode = [CommitMode::Never, CommitMode::Confirm, CommitMode::Auto][mode_idx % 3];
        let perms = Permissions::for_standalone_script(mode, allowlist.clone());
        let allowed = perms.auto_allows(&cmd);
        let should = mode == CommitMode::Auto
            && allowlist.iter().any(|a| a == &cmd)
            && !scarpa_agent::spec::is_destructive_name(&cmd);
        prop_assert_eq!(allowed, should);
        if allowed {
            prop_assert_eq!(mode, CommitMode::Auto);
            prop_assert!(!scarpa_agent::spec::is_destructive_name(&cmd));
            prop_assert!(allowlist.iter().any(|a| a == &cmd));
        }
        // AgentPolicy command authorization is exactly the pattern disjunction.
        let patterns = vec!["drawing.*".to_string(), "layer.set".to_string(), "sheet.*".to_string()];
        let policy = AgentPolicy {
            actor_kind: "agent".into(),
            actor_id: "prop".into(),
            actor_label: "agent:prop".into(),
            command_patterns: patterns.clone(),
            code_mode: false,
            permissions: perms,
        };
        prop_assert_eq!(policy.command_allowed(&cmd), any_pattern_matches(&patterns, &cmd));
    }
}

fn prop_spec(read: bool) -> AgentSpec {
    let v = json!({
        "schema": "scarpa.agent/1", "id": "prop-ctx", "name": "Prop", "version": 1,
        "model": { "provider": "mock", "model": "scripted" }, "instructions": "x",
        "tools": { "commands": [], "queries": ["commands"], "sensors": [], "code_mode": false },
        "permissions": {
            "read": read, "preview": read,
            "commit": if read { "confirm" } else { "never" },
            "max_commands_per_run": 10, "max_script_ops": 100, "timeout_ms": 1000
        },
        "context": { "selection": true, "active_space": true, "report": true, "nearby": true, "conventions": true }
    });
    AgentSpec::from_value(&v).expect("prop context spec")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    #[test]
    fn context_is_always_bounded_valid_json_and_plan_free_when_read_false(
        sel_len in 0usize..80,
        conv_len in 0usize..12_000,
        prop_count in 0usize..10,
        layers_n in 0usize..48,
        next_id in 0i64..500,
        read in any::<bool>(),
    ) {
        let spec = prop_spec(read);
        let layers: Vec<Value> = (0..layers_n).map(|i| json!({"name": format!("layer-{i}"), "visible": true, "locked": false})).collect();
        let entities: Vec<Value> = (0..6).map(|i| json!({"id": format!("e{i}"), "kind": "line", "layer": "layer-0", "state": "confirmed", "a_um": [0, 0], "b_um": [next_id, i]})).collect();
        let plan = json!({
            "schema": "scarpa.plan/1", "name": "PROP-PLAN-NAME", "paper": {"width_um": 420000, "height_um": 297000},
            "next_id": next_id, "layers": layers, "entities": entities, "sheets": []
        });
        let selection: Vec<String> = (0..sel_len).map(|i| format!("e{}", i % 9)).collect();
        let ctx = SessionContext {
            selection,
            active_space: Some("layout1".into()),
            conventions: Some("c ".repeat(conv_len / 2)),
            notes: Some("n ".repeat((conv_len / 2).min(4000))),
        };
        let recent: Vec<ProposalSummary> = (0..prop_count)
            .map(|i| ProposalSummary {
                id: format!("p-s-{i}"), agent_id: "a".into(), session: "s".into(), seq: i as u64,
                state: ProposalState::Pending, actor: "agent:a".into(), created_at: "t".into(),
                command_count: 1, commands: vec!["drawing.line.create".into()],
                affected_ids: vec!["e0".into()], register: "r".into(), base_sha256: "x".into(), source: "tool".into(),
            })
            .collect();
        let report = format!("plan PROP-PLAN-NAME\n{}\nregister FACTS 0 / DERIVED 6\n", "length_um e0 1.0\n".repeat(40));

        let value = build_context(&spec, &plan, Some(&report), &ctx, &recent);
        let text = render_context_bounded(&value, MAX_CONTEXT_BYTES);
        prop_assert!(text.len() <= MAX_CONTEXT_BYTES, "context was {} bytes", text.len());
        let parsed: Value = serde_json::from_str(&text).expect("bounded context is valid JSON");
        if !read {
            for forbidden in ["plan", "report", "selection", "active_space", "nearby", "recent_proposals"] {
                prop_assert!(parsed.get(forbidden).is_none(), "read=false leaked `{forbidden}`");
            }
            prop_assert_eq!(parsed["read_permission"].clone(), json!(false));
            prop_assert!(!text.contains("PROP-PLAN-NAME"));
            prop_assert!(!text.contains("DERIVED 6"));
        } else {
            prop_assert!(parsed.get("plan").is_some() || parsed.get("context_truncated").is_some());
            prop_assert_eq!(parsed["plan"]["name"].as_str().unwrap_or("PROP-PLAN-NAME"), "PROP-PLAN-NAME");
        }
    }
}
