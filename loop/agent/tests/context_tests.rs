//! Context builder integration: plan summary, selection, active space, report/register,
//! conventions/notes, recent proposals, tool list and the hard context bound.

mod common;

use common::*;
use scarpa_agent::context::{load_context_texts, SessionContext, MAX_CONTEXT_BYTES};
use scarpa_agent::provider::{
    CompletionRequest, CompletionResponse, ModelProvider,
};
use scarpa_agent::session::{AgentEvent, AgentSession, SessionConfig};
use scarpa_agent::spec::AgentSpec;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

struct CapturingProvider {
    requests: Arc<Mutex<Vec<CompletionRequest>>>,
}

impl ModelProvider for CapturingProvider {
    fn name(&self) -> &str {
        "capturing-test"
    }
    fn complete(&mut self, request: &CompletionRequest) -> scarpa_agent::AgentResult<CompletionResponse> {
        self.requests.lock().unwrap().push(request.clone());
        Ok(CompletionResponse {
            text: "Noted.".to_string(),
            tool_calls: vec![],
            usage: None,
            finish_reason: Some("stop".to_string()),
        })
    }
}

fn capturing() -> (Arc<Mutex<Vec<CompletionRequest>>>, Box<dyn ModelProvider>) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let provider = Box::new(CapturingProvider {
        requests: requests.clone(),
    });
    (requests, provider)
}

/// Extract the context JSON between the first `{` after the marker and the `\n\nArchitect request:`.
fn extract_context(user_message: &str) -> (String, Value) {
    let start_marker = "bounded read-only JSON; coordinates come from the plan and deterministic sensors, never from pixels):\n";
    let start = user_message.find(start_marker).expect("context marker") + start_marker.len();
    let end = user_message.find("\n\nArchitect request:\n").expect("request marker");
    let text = user_message[start..end].to_string();
    let value: Value = serde_json::from_str(&text).expect("context is JSON");
    (text, value)
}

fn rich_spec() -> AgentSpec {
    let mut v = base_spec("context-tester");
    v["memory"] = json!({ "project_notes": "agent-memory.md" });
    v["tools"]["sensors"] = json!(["dxf"]);
    v["tools"]["code_mode"] = json!(true);
    spec_from_value(&v)
}

#[test]
fn context_carries_bounded_plan_summary_selection_report_conventions_and_notes() {
    let ws = temp_ws();
    write_file(
        &ws.ws.join("conventions.md"),
        "All new walls go on layer walls. Dimensions are integer micrometres.\n",
    );
    write_file(&ws.ws.join("agent-memory.md"), "Project note: north is up on sheet layout1.\n");
    let spec = rich_spec();
    let (conventions, notes) = load_context_texts(&ws.ws, &ws.plan, &spec, Some(&ws.ws.join("conventions.md"))).unwrap();
    assert!(conventions.as_deref().unwrap().contains("All new walls"));
    assert!(notes.as_deref().unwrap().contains("north is up"));

    let context = SessionContext {
        selection: vec!["e1".into(), "e999".into()],
        active_space: Some("layout1".into()),
        conventions,
        notes,
    };
    let (requests, provider) = capturing();
    let mut config = SessionConfig::new(&ws.ws, &ws.plan, "s-context");
    config.loop_exe = Some(loop_exe());
    config.context = context.clone();
    let mut session = AgentSession::spawn_with(spec, config, provider, catalog()).unwrap();
    let report = session.run("What is on the plan?", &context);
    assert!(report.ok);
    assert_eq!(report.summary.tool_calls, 0);

    let captured = requests.lock().unwrap();
    assert_eq!(captured.len(), 1);
    let req = &captured[0];
    assert_eq!(req.model, "scripted");
    assert_eq!(req.messages.len(), 2);
    // System prompt is the spec's instructions verbatim.
    let system = match &req.messages[0] {
        scarpa_agent::provider::ChatMessage::System { content } => content.clone(),
        other => panic!("expected system message, got {other:?}"),
    };
    assert!(system.contains("You are a test agent"));
    let user = match &req.messages[1] {
        scarpa_agent::provider::ChatMessage::User { content } => content.clone(),
        other => panic!("expected user message, got {other:?}"),
    };
    assert!(user.ends_with("Architect request:\nWhat is on the plan?"), "{user}");
    let (text, ctx) = extract_context(&user);
    assert!(text.len() <= MAX_CONTEXT_BYTES, "context {} bytes", text.len());

    // Plan summary from export-json: layers, sheets/viewports, entity counts.
    assert_eq!(ctx["plan"]["name"], "ui0-curves-demo");
    assert_eq!(ctx["plan"]["layers"].as_array().unwrap().len(), 3);
    assert_eq!(ctx["plan"]["layers"][0]["name"], "0");
    assert_eq!(ctx["plan"]["layers"][1]["name"], "curves");
    assert_eq!(ctx["plan"]["layers"][1]["entities"], 10);
    assert_eq!(ctx["plan"]["entity_counts"]["total"], 12);
    assert_eq!(ctx["plan"]["entity_counts"]["confirmed"], 12);
    assert_eq!(ctx["plan"]["entity_counts"]["proposed"], 0);
    assert_eq!(ctx["plan"]["entity_counts"]["by_kind"]["polyline"], 2);
    assert_eq!(ctx["plan"]["entity_counts"]["by_kind"]["spline"], 2);
    assert_eq!(ctx["plan"]["sheets_total"], 1);
    assert_eq!(ctx["plan"]["sheets"][0]["id"], "layout1");
    assert_eq!(ctx["plan"]["sheets"][0]["viewports"][0]["scale_denominator"], 1);
    assert_eq!(ctx["plan"]["sheets"][0]["viewports"][0]["id"], "vp1");

    // Selection and active space.
    assert_eq!(ctx["active_space"], json!({"id":"layout1","kind":"sheet","exists":true}));
    assert_eq!(ctx["selection"]["ids"], json!(["e1", "e999"]));
    assert_eq!(ctx["selection"]["entities"][0]["exists"], true);
    assert_eq!(ctx["selection"]["entities"][0]["kind"], "polyline");
    assert_eq!(ctx["selection"]["entities"][0]["layer"], "curves");
    assert_eq!(ctx["selection"]["entities"][0]["space"], "model");
    assert_eq!(ctx["selection"]["entities"][1], json!({"id":"e999","exists":false}));

    // Nearby = selected entities' geometry briefs from export-json (no pixels, no cursor).
    assert_eq!(ctx["nearby"]["entities"].as_array().unwrap().len(), 1);
    assert_eq!(ctx["nearby"]["entities"][0]["id"], "e1");
    assert!(ctx["nearby"]["note"].as_str().unwrap().contains("no cursor"));

    // Report and register line.
    assert!(ctx["report"]["register"].as_str().unwrap().starts_with("register FACTS 0 / DERIVED "));
    assert!(ctx["report"]["text"].as_str().unwrap().contains("entities total=12"));
    assert_eq!(ctx["report"]["text_truncated"], false);

    // Conventions + project notes.
    assert_eq!(ctx["conventions"]["provided"], true);
    assert!(ctx["conventions"]["text"].as_str().unwrap().contains("All new walls"));
    assert_eq!(ctx["project_notes"]["provided"], true);
    assert!(ctx["project_notes"]["text"].as_str().unwrap().contains("north is up"));
    assert!(ctx.get("recent_proposals").is_none(), "no proposals yet");

    // Tool list generated from the catalog and spec.
    let names: Vec<&str> = req.tools.iter().map(|t| t.name.as_str()).collect();
    for expected in ["drawing_line_create", "drawing_erase", "layer_create", "layer_set", "report", "commands", "sensor_dxf", "run_script"] {
        assert!(names.contains(&expected), "missing tool {expected} in {names:?}");
    }
    assert!(names.contains(&"drawing_accept"), "drawing.* exposes accept as a proposal-only tool");
    assert!(!names.contains(&"sensor_trace"));
    assert!(!names.contains(&"export-json"));
    assert!(req.tools.iter().any(|t| t.name == "sensor_dxf" && t.description.contains("DXF")));

    // Context event reports the same bounded size.
    let context_event = report
        .events
        .iter()
        .find_map(|e| match e {
            AgentEvent::Context { bytes, truncated } => Some((bytes, truncated)),
            _ => None,
        })
        .unwrap();
    assert_eq!(context_event.0, &text.len());
    assert_eq!(context_event.1, &false);
}

#[test]
fn context_respects_spec_flags_omits_disabled_sections_and_includes_recent_proposals() {
    let ws = temp_ws();
    // First run creates one pending proposal.
    let spec = spec_from_value(&base_spec("quiet"));
    let scen = scenario(
        json!([
            { "tool_calls": [ { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0, 0], "b_um": [1000, 0], "mode": "commit" } } ] },
            { "text": "Proposed.", "tool_calls": [] }
        ]),
        "",
    );
    let mut s1 = spawn_session(spec.clone(), &ws.ws, &ws.plan, "s-quiet-1", mock(&scen));
    assert!(s1.run("propose", &Default::default()).ok);

    // Spec with default context (report only); caller still passes selection/conventions.
    let mut specv = base_spec("quiet");
    specv.as_object_mut().unwrap().remove("context");
    let quiet = spec_from_value(&specv);
    assert!(!quiet.context.selection && !quiet.context.conventions && quiet.context.report);

    let (requests, provider) = capturing();
    let mut config = SessionConfig::new(&ws.ws, &ws.plan, "s-quiet-2");
    config.loop_exe = Some(loop_exe());
    let mut session = AgentSession::spawn_with(quiet, config, provider, catalog()).unwrap();
    let context = SessionContext {
        selection: vec!["e1".into()],
        active_space: Some("layout1".into()),
        conventions: Some("should not appear".into()),
        notes: Some("should not appear either".into()),
    };
    let report = session.run("Second look", &context);
    assert!(report.ok);
    let captured = requests.lock().unwrap();
    let user = match &captured[0].messages[1] {
        scarpa_agent::provider::ChatMessage::User { content } => content.clone(),
        _ => panic!("user message"),
    };
    let (_text, ctx) = extract_context(&user);
    assert!(ctx["plan"].is_object());
    assert!(ctx["report"].is_object());
    assert!(ctx.get("selection").is_none(), "disabled context section leaked");
    assert!(ctx.get("active_space").is_none());
    assert!(ctx.get("nearby").is_none());
    assert!(ctx.get("conventions").is_none());
    assert!(ctx.get("project_notes").is_none());
    // Recent proposals are included (with the pending one from the first run).
    let recent = ctx["recent_proposals"].as_array().unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0]["id"], "p-s-quiet-1-1");
    assert_eq!(recent[0]["state"], "pending");
    assert_eq!(recent[0]["command_count"], 1);
    assert_eq!(recent[0]["commands"], json!(["drawing.line.create"]));
    assert_eq!(recent[0]["affected_ids"], json!(["e13"]));
}

#[test]
fn conventions_come_from_plan_adjacent_file_or_explicit_file_and_context_is_bounded() {
    let ws = temp_ws();
    // Plan-adjacent memory file: `<plan stem>.conventions.md` beside plan.scarpa.
    write_file(&ws.ws.join("plan.conventions.md"), "Plan-adjacent convention: label every sheet.\n");
    let spec = rich_spec();
    let (conv, notes) = load_context_texts(&ws.ws, &ws.plan, &spec, None).unwrap();
    assert!(conv.unwrap().contains("label every sheet"));
    assert!(notes.is_none(), "no agent-memory.md exists yet");
    // Explicit file overrides the plan-adjacent one.
    write_file(&ws.ws.join("explicit.md"), "Explicit convention wins.\n");
    let (conv, _) = load_context_texts(&ws.ws, &ws.plan, &spec, Some(&ws.ws.join("explicit.md"))).unwrap();
    assert!(conv.unwrap().contains("Explicit"));
    // Missing explicit file is a typed IO error naming the file.
    let err = load_context_texts(&ws.ws, &ws.plan, &spec, Some(&ws.ws.join("missing.md"))).unwrap_err();
    assert_eq!(err.code, "Io");
    assert!(err.message.contains("missing.md"));

    // Huge conventions + notes + selection do not push the context past the hard bound.
    let huge = "convention line that keeps going and going\n".repeat(4000);
    let (requests, provider) = capturing();
    let mut config = SessionConfig::new(&ws.ws, &ws.plan, "s-big");
    config.loop_exe = Some(loop_exe());
    let mut session = AgentSession::spawn_with(spec, config, provider, catalog()).unwrap();
    let selection: Vec<String> = (0..200).map(|i| format!("e{}", i % 14)).collect();
    let context = SessionContext {
        selection,
        active_space: Some("not-a-sheet".into()),
        conventions: Some(huge.clone()),
        notes: Some(huge.clone()),
    };
    let report = session.run("Big context", &context);
    assert!(report.ok);
    let user = match &requests.lock().unwrap()[0].messages[1] {
        scarpa_agent::provider::ChatMessage::User { content } => content.clone(),
        _ => panic!("user message"),
    };
    let (text, ctx) = extract_context(&user);
    assert!(text.len() <= MAX_CONTEXT_BYTES, "context {} bytes > bound", text.len());
    assert_eq!(ctx["context_truncated"], true);
    assert_eq!(ctx["active_space"]["exists"], false);
    assert!(ctx["plan"].is_object() || ctx["excerpt"].is_string());
}
