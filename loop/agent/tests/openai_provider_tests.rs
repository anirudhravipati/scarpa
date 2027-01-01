//! OpenAiCompatibleProvider: a real HTTP round trip against a local fake chat-completions
//! server, including a full two-request tool-call loop, auth header from an env var, typed
//! config/HTTP/parse/timeout errors, and no secret in Debug output.

mod common;

use common::*;
use scarpa_agent::provider::{
    ChatMessage, CompletionRequest, ModelProvider, OpenAiCompatibleProvider,
};
use scarpa_agent::session::SessionConfig;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: Value,
}

struct FakeServer {
    base_url: String,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[derive(Clone)]
struct FakeReply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

/// Start a tiny HTTP/1.1 server on 127.0.0.1 that answers `responses` in order (one connection
/// each), records each request and closes the connection. The thread is detached.
fn spawn_fake_server(responses: Vec<(u16, String)>, delay: Option<Duration>) -> FakeServer {
    let replies = responses
        .into_iter()
        .map(|(status, body)| FakeReply {
            status,
            headers: Vec::new(),
            body,
        })
        .collect();
    spawn_fake_server_full(replies, delay)
}

fn spawn_fake_server_full(responses: Vec<FakeReply>, delay: Option<Duration>) -> FakeServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().unwrap();
    let requests: Arc<Mutex<Vec<RecordedRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let record = requests.clone();
    std::thread::spawn(move || {
        for FakeReply { status, headers: extra_headers, body } in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
            if let Some(d) = delay {
                std::thread::sleep(d);
            }
            let mut buf: Vec<u8> = Vec::new();
            let mut tmp = [0u8; 8192];
            let header_end = loop {
                match stream.read(&mut tmp) {
                    Ok(0) | Err(_) => break None,
                    Ok(n) => buf.extend_from_slice(&tmp[..n]),
                }
                if let Some(pos) = find_bytes(&buf, b"\r\n\r\n") {
                    break Some(pos);
                }
                if buf.len() > 2_000_000 {
                    break None;
                }
            };
            if let Some(header_end) = header_end {
                let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
                let mut lines = head.split("\r\n");
                let request_line = lines.next().unwrap_or("");
                let mut parts = request_line.split(' ');
                let method = parts.next().unwrap_or("").to_string();
                let path = parts.next().unwrap_or("").to_string();
                let mut headers = BTreeMap::new();
                for line in lines {
                    if let Some((k, v)) = line.split_once(':') {
                        headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                    }
                }
                let content_length: usize = headers
                    .get("content-length")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let body_start = header_end + 4;
                while buf.len() < body_start + content_length {
                    match stream.read(&mut tmp) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => buf.extend_from_slice(&tmp[..n]),
                    }
                }
                let body_bytes = &buf[body_start..buf.len().min(body_start + content_length)];
                let body: Value = serde_json::from_slice(body_bytes).unwrap_or(Value::Null);
                record.lock().unwrap().push(RecordedRequest {
                    method,
                    path,
                    headers,
                    body,
                });
            }
            let reason = match status {
                200 => "OK",
                302 => "Found",
                401 => "Unauthorized",
                _ => "Error",
            };
            let mut extra = String::new();
            for (k, v) in &extra_headers {
                extra.push_str(&format!("{k}: {v}\r\n"));
            }
            let response = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
        }
    });
    FakeServer {
        base_url: format!("http://{addr}/v1"),
        requests,
    }
}

fn simple_request() -> CompletionRequest {
    CompletionRequest {
        model: "ignored-by-provider".into(),
        messages: vec![ChatMessage::system("sys"), ChatMessage::user("hello")],
        tools: vec![],
        temperature: Some(0.0),
        max_output_tokens: 64,
    }
}

#[test]
fn openai_provider_drives_a_real_tool_call_loop_over_http() {
    let env_name = "SCARPA_AGENT_TEST_KEY_A";
    std::env::set_var(env_name, "test-key-abc");
    let first = json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": "Checking the plan.",
                "tool_calls": [{
                    "id": "call_1", "type": "function",
                    "function": { "name": "report", "arguments": "{}" }
                }]
            },
            "finish_reason": "tool_calls"
        }],
        "usage": { "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15 }
    })
    .to_string();
    let second = json!({
        "choices": [{
            "message": { "role": "assistant", "content": "The plan report was read; no changes were proposed." },
            "finish_reason": "stop"
        }],
        "usage": { "prompt_tokens": 20, "completion_tokens": 8, "total_tokens": 28 }
    })
    .to_string();
    let server = spawn_fake_server(vec![(200, first), (200, second)], None);

    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let mut specv = base_spec("http-agent");
    specv["model"] = json!({
        "provider": "openai-compatible",
        "model": "test-model",
        "base_url": server.base_url,
        "api_key_env": env_name,
        "temperature": 0.2,
        "max_output_tokens": 512
    });
    let spec = spec_from_value(&specv);
    let provider = OpenAiCompatibleProvider::new(
        &server.base_url,
        "test-model",
        env_name,
        Duration::from_secs(5),
    )
    .expect("provider");
    assert!(!format!("{provider:?}").contains("test-key-abc"), "Debug must redact the key");
    let mut config = SessionConfig::new(&ws.ws, &ws.plan, "s-http");
    config.loop_exe = Some(loop_exe());
    let mut session =
        scarpa_agent::session::AgentSession::spawn_with(spec, config, Box::new(provider), catalog()).unwrap();
    let report = session.run("Check the plan", &Default::default());
    assert!(report.ok, "{:?}", report.errors());
    assert_eq!(report.summary.tool_calls, 1);
    assert_eq!(report.summary.steps, 2);
    assert_eq!(report.summary.tokens_used, 43, "usage sums across both completions");
    assert!(report.texts().iter().any(|t| t == "Checking the plan."));
    assert!(report.texts().iter().any(|t| t.contains("no changes were proposed")));
    assert!(report.summary.proposal_ids.is_empty());
    assert_eq!(before, plan_sha(&ws.plan));
    let session_event = report.events.first().unwrap();
    assert!(matches!(session_event, scarpa_agent::session::AgentEvent::Session { provider, .. } if provider == "openai-compatible"));
    assert!(report.events.iter().any(|e| matches!(e, scarpa_agent::session::AgentEvent::ToolCall { tool, .. } if tool == "report")));

    let requests = server.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 2, "one request per model turn");
    let req0 = &requests[0];
    assert_eq!(req0.method, "POST");
    assert_eq!(req0.path, "/v1/chat/completions");
    assert_eq!(req0.headers.get("authorization").map(String::as_str), Some("Bearer test-key-abc"));
    assert!(req0.headers.get("content-type").map(|v| v.starts_with("application/json")).unwrap_or(false));
    assert_eq!(req0.body["model"], "test-model");
    assert_eq!(req0.body["max_tokens"], 512);
    assert_eq!(req0.body["temperature"], 0.2);
    assert_eq!(req0.body["tool_choice"], "auto");
    let msgs = req0.body["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0]["role"], "system");
    assert!(msgs[0]["content"].as_str().unwrap().contains("You are a test agent"));
    assert_eq!(msgs[1]["role"], "user");
    assert!(msgs[1]["content"].as_str().unwrap().contains("Architect request:\nCheck the plan"));
    let tool_names: Vec<&str> = req0.body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    assert!(tool_names.contains(&"report"));
    assert!(tool_names.contains(&"drawing_line_create"));
    assert_eq!(req0.body["tools"][0]["type"], "function");
    assert!(req0.body["tools"][0]["function"]["parameters"].is_object());

    let req1 = &requests[1];
    let msgs = req1.body["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 4, "system, user, assistant tool_calls, tool result");
    assert_eq!(msgs[2]["role"], "assistant");
    assert_eq!(msgs[2]["content"], "Checking the plan.");
    assert_eq!(msgs[2]["tool_calls"][0]["id"], "call_1");
    assert_eq!(msgs[2]["tool_calls"][0]["type"], "function");
    assert_eq!(msgs[2]["tool_calls"][0]["function"]["name"], "report");
    assert_eq!(msgs[2]["tool_calls"][0]["function"]["arguments"], "{}");
    assert_eq!(msgs[3]["role"], "tool");
    assert_eq!(msgs[3]["tool_call_id"], "call_1");
    let tool_content: Value = serde_json::from_str(msgs[3]["content"].as_str().unwrap()).unwrap();
    assert_eq!(tool_content["ok"], true);
    assert!(tool_content["report"].as_str().unwrap().contains("entities total=12"));
    assert!(tool_content["register"].as_str().unwrap().starts_with("register FACTS 0"));
    std::env::remove_var(env_name);
}

#[test]
fn provider_config_http_and_parse_errors_are_typed() {
    let env_name = "SCARPA_AGENT_TEST_KEY_UNSET";
    std::env::remove_var(env_name);
    let err = OpenAiCompatibleProvider::new(
        "http://127.0.0.1:9/v1",
        "m",
        env_name,
        Duration::from_secs(1),
    )
    .unwrap_err();
    assert_eq!(err.code, "ProviderConfig");
    assert!(err.message.contains(env_name), "{}", err.message);
    assert!(!err.message.contains("sk-"), "must never mention a literal key");

    let env_ok = "SCARPA_AGENT_TEST_KEY_B";
    std::env::set_var(env_ok, "secret-value-xyz");
    let err_body = json!({"error": {"message": "invalid api key", "type": "invalid_request_error"}}).to_string();
    let bad_tool_args = json!({
        "choices": [{"message": {"tool_calls": [{"id": "c", "type": "function", "function": {"name": "report", "arguments": "{bad"}}]}, "finish_reason": "tool_calls"}]
    })
    .to_string();

    // HTTP 401 → typed ProviderError with the server's message, key sent from env.
    let server = spawn_fake_server(vec![(401, err_body.clone())], None);
    let mut provider =
        OpenAiCompatibleProvider::new(&server.base_url, "m", env_ok, Duration::from_secs(5)).unwrap();
    assert!(!format!("{provider:?}").contains("secret-value-xyz"));
    let err = provider.complete(&simple_request()).unwrap_err();
    assert_eq!(err.code, "ProviderError");
    assert!(err.message.contains("HTTP 401"), "{}", err.message);
    assert!(err.message.contains("invalid api key"), "{}", err.message);
    let reqs = server.requests.lock().unwrap().clone();
    assert_eq!(reqs[0].headers.get("authorization").map(String::as_str), Some("Bearer secret-value-xyz"));
    assert_eq!(reqs[0].body["model"], "m", "provider model config overrides the request model");

    // 200 with a non-JSON body.
    let server = spawn_fake_server(vec![(200, "<html>oops</html>".into())], None);
    let mut provider =
        OpenAiCompatibleProvider::new(&server.base_url, "m", env_ok, Duration::from_secs(5)).unwrap();
    let err = provider.complete(&simple_request()).unwrap_err();
    assert_eq!(err.code, "ProviderError");
    assert!(err.message.contains("not JSON"), "{}", err.message);

    // 200 with malformed tool-call arguments JSON.
    let server = spawn_fake_server(vec![(200, bad_tool_args)], None);
    let mut provider =
        OpenAiCompatibleProvider::new(&server.base_url, "m", env_ok, Duration::from_secs(5)).unwrap();
    let err = provider.complete(&simple_request()).unwrap_err();
    assert_eq!(err.code, "ProviderError");
    assert!(err.message.contains("not valid JSON"), "{}", err.message);

    // Nothing listening → typed transport error (not a panic).
    let mut provider = OpenAiCompatibleProvider::new(
        "http://127.0.0.1:9/v1",
        "m",
        env_ok,
        Duration::from_millis(400),
    )
    .unwrap();
    let err = provider.complete(&simple_request()).unwrap_err();
    assert!(matches!(err.code.as_str(), "ProviderError" | "Timeout"), "{err}");
    std::env::remove_var(env_ok);
}

#[test]
fn huge_response_bodies_are_capped_and_redirects_are_not_followed() {
    use scarpa_agent::provider::{MAX_PROVIDER_ERROR_BODY_BYTES, MAX_PROVIDER_RESPONSE_BYTES};
    let env_name = "SCARPA_AGENT_TEST_KEY_D";
    std::env::set_var(env_name, "huge-body-key");

    // 1. A 2 MiB+ response body stops at the cap with a typed ProviderError (never buffered whole).
    let huge = format!("{{\"pad\":\"{}\"}}", "x".repeat(MAX_PROVIDER_RESPONSE_BYTES));
    assert!(huge.len() > MAX_PROVIDER_RESPONSE_BYTES);
    let server = spawn_fake_server(vec![(200, huge)], None);
    let mut provider =
        OpenAiCompatibleProvider::new(&server.base_url, "m", env_name, Duration::from_secs(10)).unwrap();
    let start = Instant::now();
    let err = provider.complete(&simple_request()).unwrap_err();
    assert_eq!(err.code, "ProviderError", "{err}");
    assert!(err.message.contains("byte cap"), "{}", err.message);
    assert!(err.message.contains(&MAX_PROVIDER_RESPONSE_BYTES.to_string()), "{}", err.message);
    assert!(start.elapsed() < Duration::from_secs(10));

    // 2. A 3xx redirect is refused typed and never followed (the API key is not forwarded).
    let server = spawn_fake_server_full(
        vec![FakeReply {
            status: 302,
            headers: vec![("Location".into(), "http://127.0.0.1:9/steal-the-key".into())],
            body: String::new(),
        }],
        None,
    );
    let mut provider =
        OpenAiCompatibleProvider::new(&server.base_url, "m", env_name, Duration::from_secs(5)).unwrap();
    let err = provider.complete(&simple_request()).unwrap_err();
    assert_eq!(err.code, "ProviderError", "{err}");
    assert!(err.message.contains("302") && err.message.contains("redirect"), "{}", err.message);
    let reqs = server.requests.lock().unwrap().clone();
    assert_eq!(reqs.len(), 1, "the redirect target must never be contacted");
    assert_eq!(reqs[0].headers.get("authorization").map(String::as_str), Some("Bearer huge-body-key"));

    // 3. A huge error body is capped at the smaller error-body limit and refused typed.
    let huge_err = format!("{{\"error\":{{\"message\":\"{}\"}}}}", "y".repeat(MAX_PROVIDER_ERROR_BODY_BYTES + 100));
    let server = spawn_fake_server(vec![(401, huge_err)], None);
    let mut provider =
        OpenAiCompatibleProvider::new(&server.base_url, "m", env_name, Duration::from_secs(5)).unwrap();
    let err = provider.complete(&simple_request()).unwrap_err();
    assert_eq!(err.code, "ProviderError", "{err}");
    assert!(err.message.contains("byte cap"), "{}", err.message);
    assert!(err.message.contains(&MAX_PROVIDER_ERROR_BODY_BYTES.to_string()), "{}", err.message);
    std::env::remove_var(env_name);
}

#[test]
fn cli_run_provider_openai_against_fake_server() {
    let env_name = "SCARPA_AGENT_TEST_KEY_CLI";
    let first = json!({
        "choices": [{
            "message": { "role": "assistant", "content": "Calling report.", "tool_calls": [{
                "id": "call_cli_1", "type": "function", "function": { "name": "report", "arguments": "{}" }
            }] },
            "finish_reason": "tool_calls"
        }]
    })
    .to_string();
    let second = json!({
        "choices": [{
            "message": { "role": "assistant", "content": "CLI finished after reading the report; nothing was changed." },
            "finish_reason": "stop"
        }],
        "usage": { "prompt_tokens": 5, "completion_tokens": 7, "total_tokens": 12 }
    })
    .to_string();
    let server = spawn_fake_server(vec![(200, first), (200, second)], None);
    let ws = temp_ws();
    let before = plan_sha(&ws.plan);
    let mut spec = base_spec("http-cli");
    spec["model"] = json!({
        "provider": "openai-compatible",
        "model": "cli-model",
        "base_url": server.base_url,
        "api_key_env": env_name,
        "temperature": 0.0,
        "max_output_tokens": 256
    });
    spec["tools"] = json!({ "commands": [], "queries": ["report"], "sensors": [], "code_mode": false });
    spec["permissions"] = json!({ "read": true, "preview": false, "commit": "never", "max_commands_per_run": 1, "max_script_ops": 1, "timeout_ms": 5000, "max_tool_calls": 8 });
    write_json(&ws.ws.join("agents").join("http-cli.json"), &spec);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scarpa-agent"))
        .args([
            "run", "--agent", "http-cli", "--plan", "plan.scarpa", "--prompt", "Read the plan over HTTP",
            "--provider", "openai", "--loop-exe", &loop_exe().display().to_string(), "--session", "s-cli-openai",
        ])
        .current_dir(&ws.ws)
        .env(env_name, "cli-secret-key")
        .env_remove("SCARPA_AGENTS_DIR")
        .env_remove("SCARPA_MOCK_SCENARIO")
        .output()
        .expect("run cli");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stderr.trim().is_empty(), "{stderr}");
    assert!(stdout.contains("(provider openai-compatible)"), "{stdout}");
    assert!(stdout.contains("CLI finished after reading the report; nothing was changed."), "{stdout}");
    assert!(stdout.contains("[done] ok stop=completed steps=2 tool_calls=1"), "{stdout}");
    assert!(stdout.contains("tokens=12"), "{stdout}");
    assert_eq!(before, plan_sha(&ws.plan), "commit=never writes nothing");

    let requests = server.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].headers.get("authorization").map(String::as_str), Some("Bearer cli-secret-key"));
    assert_eq!(requests[0].body["model"], "cli-model");
    assert_eq!(requests[0].body["max_tokens"], 256);
    assert!(requests[1].body["messages"].as_array().unwrap().iter().any(|m| m["role"] == "tool" && m["tool_call_id"] == "call_cli_1"));
}

#[test]
fn provider_timeout_is_typed_and_bounded() {
    let env_name = "SCARPA_AGENT_TEST_KEY_C";
    std::env::set_var(env_name, "timeout-key");
    let server = spawn_fake_server(vec![(200, "{}".into())], Some(Duration::from_millis(700)));
    let mut provider =
        OpenAiCompatibleProvider::new(&server.base_url, "m", env_name, Duration::from_millis(120)).unwrap();
    let start = Instant::now();
    let err = provider.complete(&simple_request()).unwrap_err();
    let elapsed = start.elapsed();
    assert_eq!(err.code, "Timeout", "{err}");
    assert!(err.message.contains("time budget"), "{}", err.message);
    assert!(elapsed < Duration::from_secs(2), "timeout took {elapsed:?}");
    std::env::remove_var(env_name);
}
