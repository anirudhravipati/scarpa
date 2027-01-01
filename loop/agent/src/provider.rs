//! Model providers: the swappable `ModelProvider` trait, a deterministic scripted
//! `MockProvider` (tests, evals, demos offline) and `OpenAiCompatibleProvider`
//! (chat-completions tool calling over HTTP, no streaming in v0, timeout-bounded).
//!
//! No secret is ever stored in a spec: `api_key_env` names an environment variable and the key
//! is read from the process environment when the provider is constructed.

use crate::error::{codes, AgentError, AgentResult};
use crate::tools::ToolSpec;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt;
use std::path::Path;
use std::time::Duration;

/// Hard cap on a successful chat-completions response body (2 MiB). Reading stops at the cap with
/// a typed `ProviderError` (`BodyExceedsLimit`) instead of buffering an unbounded body.
pub const MAX_PROVIDER_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
/// Cap on an HTTP error body read for diagnostics (64 KiB).
pub const MAX_PROVIDER_ERROR_BODY_BYTES: usize = 64 * 1024;
/// Bounds on tool calls accepted from one response; names are echoed in unknown-tool errors, so
/// they are length- and charset-bounded too.
pub const MAX_TOOL_CALLS_PER_RESPONSE: usize = 64;
pub const MAX_TOOL_CALL_NAME_BYTES: usize = 128;
pub const MAX_TOOL_CALL_ARGUMENTS_BYTES: usize = 256 * 1024;
pub const MAX_TOOL_CALL_ID_BYTES: usize = 256;

/// One tool call requested by the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

impl ToolCall {
    pub fn new(id: impl Into<String>, name: impl Into<String>, arguments: Value) -> ToolCall {
        ToolCall {
            id: id.into(),
            name: name.into(),
            arguments,
        }
    }
}

/// A chat message in the provider-neutral transcript.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "lowercase")]
pub enum ChatMessage {
    System {
        content: String,
    },
    User {
        content: String,
    },
    Assistant {
        #[serde(default)]
        content: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tool_calls: Vec<ToolCall>,
    },
    Tool {
        tool_call_id: String,
        name: String,
        content: String,
    },
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> ChatMessage {
        ChatMessage::System {
            content: content.into(),
        }
    }
    pub fn user(content: impl Into<String>) -> ChatMessage {
        ChatMessage::User {
            content: content.into(),
        }
    }
    pub fn assistant(content: impl Into<String>, tool_calls: Vec<ToolCall>) -> ChatMessage {
        ChatMessage::Assistant {
            content: content.into(),
            tool_calls,
        }
    }
    pub fn tool(tool_call_id: impl Into<String>, name: impl Into<String>, content: impl Into<String>) -> ChatMessage {
        ChatMessage::Tool {
            tool_call_id: tool_call_id.into(),
            name: name.into(),
            content: content.into(),
        }
    }
}

/// Token usage reported by a provider (empty for mock unless the scenario supplies it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TokenUsage {
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
}

/// One provider call: model, transcript, tools, sampling limits.
#[derive(Debug, Clone)]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolSpec>,
    pub temperature: Option<f64>,
    pub max_output_tokens: u32,
}

/// One provider reply: optional text and zero or more tool calls.
#[derive(Debug, Clone, PartialEq)]
pub struct CompletionResponse {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Option<TokenUsage>,
    pub finish_reason: Option<String>,
}

/// The swappable model provider trait. `complete(messages, tools) -> events` in the design doc
/// is this request/response pair: the session executes tool calls and calls `complete` again.
pub trait ModelProvider {
    /// Short provider name for events/logs (`mock`, `openai-compatible`).
    fn name(&self) -> &str;
    fn complete(&mut self, request: &CompletionRequest) -> AgentResult<CompletionResponse>;
}

// ---------------------------------------------------------------------------------------------
// MockProvider
// ---------------------------------------------------------------------------------------------

pub const MOCK_SCHEMA: &str = "scarpa.agent.mock/1";

/// A deterministic scripted scenario: each `complete` call consumes the next turn; after the
/// turns are exhausted the provider answers with `final_text` and no tool calls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MockScenario {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub turns: Vec<MockTurn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MockTurn {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub tool_calls: Vec<MockToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MockToolCall {
    pub name: String,
    #[serde(default)]
    pub args: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl MockScenario {
    pub fn parse(text: &str) -> AgentResult<MockScenario> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let scenario: MockScenario = serde_json::from_str(text).map_err(|e| {
            AgentError::new(codes::PROVIDER_CONFIG, format!("invalid mock scenario: {e}"))
        })?;
        if let Some(schema) = &scenario.schema {
            if schema != MOCK_SCHEMA {
                return Err(AgentError::new(
                    codes::PROVIDER_CONFIG,
                    format!("mock scenario schema must be {MOCK_SCHEMA:?}, got {schema:?}"),
                ));
            }
        }
        if scenario.turns.len() > 1000 {
            return Err(AgentError::new(
                codes::PROVIDER_CONFIG,
                "mock scenario may have at most 1000 turns",
            ));
        }
        for (ti, turn) in scenario.turns.iter().enumerate() {
            if turn.tool_calls.len() > 1000 {
                return Err(AgentError::new(
                    codes::PROVIDER_CONFIG,
                    format!("mock scenario turn {} may have at most 1000 tool calls", ti + 1),
                ));
            }
            for (ci, call) in turn.tool_calls.iter().enumerate() {
                if call.name.is_empty() || call.name.len() > 128 {
                    return Err(AgentError::new(
                        codes::PROVIDER_CONFIG,
                        format!("mock scenario turn {} call {} needs a tool name", ti + 1, ci + 1),
                    ));
                }
            }
        }
        Ok(scenario)
    }

    pub fn from_file(path: &Path) -> AgentResult<MockScenario> {
        let text = std::fs::read_to_string(path).map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("cannot read mock scenario '{}': {e}", path.display()),
            )
        })?;
        Self::parse(&text)
    }
}

/// Deterministic scripted provider. It ignores the transcript (tool results never change the
/// script), which is what makes mock scenarios stable for tests and evals; use a later turn to
/// react to an earlier refusal or preview.
pub struct MockProvider {
    scenario: MockScenario,
    next_turn: usize,
}

impl MockProvider {
    pub fn new(scenario: MockScenario) -> MockProvider {
        MockProvider {
            scenario,
            next_turn: 0,
        }
    }

    pub fn from_scenario_json(text: &str) -> AgentResult<MockProvider> {
        Ok(MockProvider::new(MockScenario::parse(text)?))
    }

    pub fn from_file(path: &Path) -> AgentResult<MockProvider> {
        Ok(MockProvider::new(MockScenario::from_file(path)?))
    }

    pub fn scenario(&self) -> &MockScenario {
        &self.scenario
    }
}

impl ModelProvider for MockProvider {
    fn name(&self) -> &str {
        "mock"
    }

    fn complete(&mut self, _request: &CompletionRequest) -> AgentResult<CompletionResponse> {
        let index = self.next_turn;
        self.next_turn += 1;
        if let Some(turn) = self.scenario.turns.get(index) {
            let mut calls = Vec::with_capacity(turn.tool_calls.len());
            for (i, c) in turn.tool_calls.iter().enumerate() {
                let id = c
                    .id
                    .clone()
                    .unwrap_or_else(|| format!("call-{}-{}", index + 1, i + 1));
                let arguments = if c.args.is_null() {
                    json!({})
                } else {
                    c.args.clone()
                };
                calls.push(ToolCall {
                    id,
                    name: c.name.clone(),
                    arguments,
                });
            }
            let finish = if calls.is_empty() { "stop" } else { "tool_calls" };
            Ok(CompletionResponse {
                text: turn.text.clone(),
                tool_calls: calls,
                usage: turn.usage.clone().or_else(|| self.scenario.usage.clone()),
                finish_reason: Some(finish.to_string()),
            })
        } else {
            Ok(CompletionResponse {
                text: self.scenario.final_text.clone().unwrap_or_default(),
                tool_calls: Vec::new(),
                usage: self.scenario.usage.clone(),
                finish_reason: Some("stop".to_string()),
            })
        }
    }
}

// ---------------------------------------------------------------------------------------------
// OpenAiCompatibleProvider
// ---------------------------------------------------------------------------------------------

/// Chat-completions provider for any OpenAI-compatible `/chat/completions` endpoint.
/// No streaming; the whole request is bounded by `timeout` (ureq global timeout).
pub struct OpenAiCompatibleProvider {
    pub base_url: String,
    pub model: String,
    pub api_key_env: String,
    api_key: String,
    pub timeout: Duration,
    agent: ureq::Agent,
}

impl fmt::Debug for OpenAiCompatibleProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenAiCompatibleProvider")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key_env", &self.api_key_env)
            .field("api_key", &"<redacted>")
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl OpenAiCompatibleProvider {
    /// Construct from explicit configuration. The API key is read from the environment variable
    /// named by `api_key_env`; a missing/empty variable is a typed `ProviderConfig` error that
    /// names the variable, never a value.
    pub fn new(
        base_url: &str,
        model: &str,
        api_key_env: &str,
        timeout: Duration,
    ) -> AgentResult<OpenAiCompatibleProvider> {
        let api_key = std::env::var(api_key_env).ok().filter(|k| !k.trim().is_empty());
        let Some(api_key) = api_key else {
            return Err(AgentError::new(
                codes::PROVIDER_CONFIG,
                format!(
                    "environment variable {api_key_env} is not set; it must contain the API key for the openai-compatible provider (no key is ever stored in an agent spec)"
                ),
            ));
        };
        // rustls + ring provider + webpki roots (no native-tls/OpenSSL on any platform).
        // ring is the portable crypto provider (no CMake/NASM C build); rustls 0.23.48 marks
        // ring's default provider deprecated only because it has no post-quantum key exchange.
        #[allow(deprecated)]
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let tls_config = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(provider)
            .build();
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .tls_config(tls_config)
                .timeout_global(Some(timeout))
                .timeout_recv_body(Some(timeout))
                // Redirects are never followed: the Authorization header (API key) must not be
                // forwarded to another location; a 3xx response is a typed error instead.
                .max_redirects(0)
                .max_redirects_will_error(false)
                .http_status_as_error(false)
                .build(),
        );
        Ok(OpenAiCompatibleProvider {
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            api_key_env: api_key_env.to_string(),
            api_key,
            timeout,
            agent,
        })
    }

    fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base_url.trim_end_matches('/'))
    }
}

/// Convert the provider-neutral request into the OpenAI chat-completions JSON body.
pub fn openai_request_body(request: &CompletionRequest) -> Value {
    let mut messages = Vec::with_capacity(request.messages.len());
    for m in &request.messages {
        match m {
            ChatMessage::System { content } => messages.push(json!({"role": "system", "content": content})),
            ChatMessage::User { content } => messages.push(json!({"role": "user", "content": content})),
            ChatMessage::Assistant {
                content,
                tool_calls,
            } => {
                if tool_calls.is_empty() {
                    messages.push(json!({"role": "assistant", "content": content}));
                } else {
                    let calls: Vec<Value> = tool_calls
                        .iter()
                        .map(|tc| {
                            let arguments = serde_json::to_string(&tc.arguments)
                                .unwrap_or_else(|_| "{}".to_string());
                            json!({
                                "id": tc.id,
                                "type": "function",
                                "function": { "name": tc.name, "arguments": arguments }
                            })
                        })
                        .collect();
                    messages.push(json!({
                        "role": "assistant",
                        "content": if content.is_empty() { Value::Null } else { Value::String(content.clone()) },
                        "tool_calls": calls
                    }));
                }
            }
            ChatMessage::Tool {
                tool_call_id,
                content,
                ..
            } => messages.push(json!({
                "role": "tool",
                "tool_call_id": tool_call_id,
                "content": content
            })),
        }
    }
    let mut body = json!({
        "model": request.model,
        "messages": messages,
        "max_tokens": request.max_output_tokens,
    });
    if let Some(t) = request.temperature {
        body["temperature"] = json!(t);
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters,
                    }
                })
            })
            .collect();
        body["tools"] = Value::Array(tools);
        body["tool_choice"] = json!("auto");
    }
    body
}

fn content_to_text(content: Option<&Value>) -> String {
    match content {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| {
                p.get("text")
                    .and_then(Value::as_str)
                    .or_else(|| p.as_str())
                    .map(|s| s.to_string())
            })
            .collect::<Vec<_>>()
            .join(""),
        Some(other) => other.to_string(),
    }
}

/// Parse an OpenAI chat-completions response JSON into a `CompletionResponse`.
pub fn parse_openai_response(value: &Value) -> AgentResult<CompletionResponse> {
    let choices = value
        .get("choices")
        .and_then(Value::as_array)
        .ok_or_else(|| AgentError::new(codes::PROVIDER_ERROR, "chat completions response has no choices array"))?;
    let choice = choices
        .first()
        .ok_or_else(|| AgentError::new(codes::PROVIDER_ERROR, "chat completions response has no choices"))?;
    let message = choice
        .get("message")
        .ok_or_else(|| AgentError::new(codes::PROVIDER_ERROR, "chat completions choice has no message"))?;
    let text = content_to_text(message.get("content"));
    let mut tool_calls = Vec::new();
    if let Some(calls_val) = message.get("tool_calls") {
        if !calls_val.is_null() {
            let calls = calls_val.as_array().ok_or_else(|| {
                AgentError::new(codes::PROVIDER_ERROR, "chat completions tool_calls is not an array")
            })?;
            if calls.len() > MAX_TOOL_CALLS_PER_RESPONSE {
                return Err(AgentError::new(
                    codes::PROVIDER_ERROR,
                    format!(
                        "chat completions response has {} tool calls; at most {} are accepted",
                        calls.len(),
                        MAX_TOOL_CALLS_PER_RESPONSE
                    ),
                ));
            }
            for (i, c) in calls.iter().enumerate() {
                let id = match c.get("id").and_then(Value::as_str) {
                    Some(s) if s.is_empty() || s.len() > MAX_TOOL_CALL_ID_BYTES || s.chars().any(|ch| ch.is_control()) => {
                        return Err(AgentError::new(
                            codes::PROVIDER_ERROR,
                            format!("tool call #{i} id is empty, too long or contains control characters"),
                        ))
                    }
                    Some(s) => s.to_string(),
                    None => format!("call-{i}"),
                };
                let func = c.get("function").ok_or_else(|| {
                    AgentError::new(codes::PROVIDER_ERROR, "chat completions tool_call has no function")
                })?;
                let name = func
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| AgentError::new(codes::PROVIDER_ERROR, "chat completions tool_call has no function.name"))?
                    .to_string();
                if name.is_empty()
                    || name.len() > MAX_TOOL_CALL_NAME_BYTES
                    || !name
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
                {
                    return Err(AgentError::new(
                        codes::PROVIDER_ERROR,
                        format!(
                            "tool call #{i} name is invalid (empty, longer than {} bytes, or contains characters outside letters/digits/'_'/'-'/'.')",
                            MAX_TOOL_CALL_NAME_BYTES
                        ),
                    ));
                }
                let raw_args = func.get("arguments").cloned().unwrap_or_else(|| json!("{}"));
                let arguments = match raw_args {
                    Value::String(s) if s.trim().is_empty() => json!({}),
                    Value::String(s) => {
                        if s.len() > MAX_TOOL_CALL_ARGUMENTS_BYTES {
                            return Err(AgentError::new(
                                codes::PROVIDER_ERROR,
                                format!(
                                    "tool call '{}' arguments are {} bytes; at most {} are accepted",
                                    crate::util::truncate_text(&name, 64),
                                    s.len(),
                                    MAX_TOOL_CALL_ARGUMENTS_BYTES
                                ),
                            ));
                        }
                        serde_json::from_str::<Value>(&s).map_err(|e| {
                            AgentError::new(
                                codes::PROVIDER_ERROR,
                                format!("tool call '{name}' arguments are not valid JSON: {e}"),
                            )
                        })?
                    }
                    other => other,
                };
                tool_calls.push(ToolCall { id, name, arguments });
            }
        }
    }
    let usage = value.get("usage").map(|u| TokenUsage {
        prompt_tokens: u.get("prompt_tokens").and_then(Value::as_u64).unwrap_or(0),
        completion_tokens: u.get("completion_tokens").and_then(Value::as_u64).unwrap_or(0),
        total_tokens: u.get("total_tokens").and_then(Value::as_u64).unwrap_or(0),
    });
    let finish_reason = choice
        .get("finish_reason")
        .and_then(Value::as_str)
        .map(|s| s.to_string());
    Ok(CompletionResponse {
        text,
        tool_calls,
        usage,
        finish_reason,
    })
}

impl ModelProvider for OpenAiCompatibleProvider {
    fn name(&self) -> &str {
        "openai-compatible"
    }

    fn complete(&mut self, request: &CompletionRequest) -> AgentResult<CompletionResponse> {
        let mut req = request.clone();
        req.model = self.model.clone();
        let body = openai_request_body(&req);
        let body_text = serde_json::to_string(&body)
            .map_err(|e| AgentError::new(codes::PROVIDER_ERROR, format!("cannot encode request: {e}")))?;
        let response = self
            .agent
            .post(&self.endpoint())
            .header("Authorization", &format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .send(body_text)
            .map_err(|e| match e {
                ureq::Error::Timeout(_) => AgentError::new(
                    codes::TIMEOUT,
                    format!(
                        "provider request exceeded the time budget ({} ms)",
                        self.timeout.as_millis()
                    ),
                ),
                other => AgentError::new(
                    codes::PROVIDER_ERROR,
                    format!("provider request failed: {other}"),
                ),
            })?;
        let status = response.status().as_u16();
        let mut response = response;
        if (300..400).contains(&status) {
            return Err(AgentError::new(
                codes::PROVIDER_ERROR,
                format!(
                    "chat completions returned HTTP {status} redirect; redirects are not followed (the API key is never forwarded to another location)"
                ),
            ));
        }
        if status >= 400 {
            let text = read_bounded_body(
                response.body_mut(),
                MAX_PROVIDER_ERROR_BODY_BYTES,
                self.timeout,
            )?;
            let detail = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| {
                    v.get("error")
                        .and_then(|e| e.get("message"))
                        .and_then(Value::as_str)
                        .map(|s| s.to_string())
                })
                .unwrap_or_else(|| crate::util::truncate_text(&text, 400));
            return Err(AgentError::new(
                codes::PROVIDER_ERROR,
                format!("chat completions returned HTTP {status}: {detail}"),
            ));
        }
        if !(200..300).contains(&status) {
            return Err(AgentError::new(
                codes::PROVIDER_ERROR,
                format!("chat completions returned unexpected HTTP {status}"),
            ));
        }
        let text = read_bounded_body(
            response.body_mut(),
            MAX_PROVIDER_RESPONSE_BYTES,
            self.timeout,
        )?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| AgentError::new(codes::PROVIDER_ERROR, format!("chat completions response is not JSON: {e}")))?;
        parse_openai_response(&value)
    }
}

/// Read an HTTP response body with a hard byte cap (bounded memory; a larger body stops with a
/// typed `ProviderError` instead of being buffered). Timeouts during the body read are `Timeout`.
fn read_bounded_body(body: &mut ureq::Body, limit: usize, timeout: Duration) -> AgentResult<String> {
    match body.with_config().limit(limit as u64).read_to_string() {
        Ok(s) => Ok(s),
        Err(ureq::Error::BodyExceedsLimit(v)) => Err(AgentError::new(
            codes::PROVIDER_ERROR,
            format!("provider response body exceeded the {v} byte cap"),
        )),
        Err(ureq::Error::Timeout(_)) => Err(AgentError::new(
            codes::TIMEOUT,
            format!(
                "provider response body exceeded the time budget ({} ms)",
                timeout.as_millis()
            ),
        )),
        Err(other) => Err(AgentError::new(
            codes::PROVIDER_ERROR,
            format!("cannot read provider response: {other}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_provider_is_deterministic_and_exhausts_to_final_text() {
        let scenario = r#"{
            "schema": "scarpa.agent.mock/1",
            "turns": [
                {"text": "checking", "tool_calls": [{"name": "report", "args": {}}, {"name": "drawing_line_create", "args": {"layer": "curves", "a_um": [0,0], "b_um": [1000,0], "mode": "commit"}}]},
                {"text": "done", "tool_calls": []}
            ],
            "final_text": "nothing left to do"
        }"#;
        let req = CompletionRequest {
            model: "scripted".into(),
            messages: vec![],
            tools: vec![],
            temperature: None,
            max_output_tokens: 100,
        };
        let mut a = MockProvider::from_scenario_json(scenario).unwrap();
        let r1 = a.complete(&req).unwrap();
        assert_eq!(r1.text, "checking");
        assert_eq!(r1.tool_calls.len(), 2);
        assert_eq!(r1.tool_calls[0].id, "call-1-1");
        assert_eq!(r1.tool_calls[1].id, "call-1-2");
        assert_eq!(r1.tool_calls[1].name, "drawing_line_create");
        assert_eq!(r1.tool_calls[1].arguments["mode"], "commit");
        let r2 = a.complete(&req).unwrap();
        assert_eq!(r2.text, "done");
        assert!(r2.tool_calls.is_empty());
        let r3 = a.complete(&req).unwrap();
        assert_eq!(r3.text, "nothing left to do");
        assert!(r3.tool_calls.is_empty());
        // deterministic: a second provider returns identical output
        let mut b = MockProvider::from_scenario_json(scenario).unwrap();
        assert_eq!(b.complete(&req).unwrap(), r1);
    }

    #[test]
    fn mock_scenario_is_strict() {
        let bad = r#"{"turns": [], "unknown_key": 1}"#;
        let err = MockScenario::parse(bad).unwrap_err();
        assert_eq!(err.code, codes::PROVIDER_CONFIG);
        let bad_schema = r#"{"schema": "scarpa.agent.mock/9", "turns": []}"#;
        assert!(MockScenario::parse(bad_schema).is_err());
        let bad_turn = r#"{"turns": [{"text": "x", "extra": true}]}"#;
        assert!(MockScenario::parse(bad_turn).is_err());
        let empty_call = r#"{"turns": [{"tool_calls": [{"name": ""}]}]}"#;
        assert!(MockScenario::parse(empty_call).is_err());
    }

    #[test]
    fn openai_request_body_maps_messages_and_tools() {
        let tools = vec![ToolSpec {
            name: "report".into(),
            description: "Read report".into(),
            parameters: json!({"type": "object", "properties": {}}),
            kind: crate::tools::ToolKind::Query { query: "report".into() },
        }];
        let req = CompletionRequest {
            model: "m".into(),
            messages: vec![
                ChatMessage::system("sys"),
                ChatMessage::user("hi"),
                ChatMessage::assistant("", vec![ToolCall::new("call-1", "report", json!({}))]),
                ChatMessage::tool("call-1", "report", "{\"ok\":true}"),
            ],
            tools,
            temperature: Some(0.1),
            max_output_tokens: 256,
        };
        let body = openai_request_body(&req);
        assert_eq!(body["model"], "m");
        assert_eq!(body["max_tokens"], 256);
        assert_eq!(body["temperature"], 0.1);
        assert_eq!(body["tool_choice"], "auto");
        assert_eq!(body["messages"][0], json!({"role":"system","content":"sys"}));
        assert_eq!(body["messages"][2]["tool_calls"][0]["function"]["name"], "report");
        assert_eq!(body["messages"][2]["tool_calls"][0]["function"]["arguments"], "{}");
        assert_eq!(body["messages"][3], json!({"role":"tool","tool_call_id":"call-1","content":"{\"ok\":true}"}));
        assert_eq!(body["tools"][0]["function"]["name"], "report");
    }

    #[test]
    fn openai_response_bounds_tool_calls_names_ids_and_arguments() {
        let mk = |name: &str, args: &str| {
            json!({"choices": [{"message": {"tool_calls": [{"id": "c", "type": "function", "function": {"name": name, "arguments": args}}]}, "finish_reason": "tool_calls"}]})
        };
        assert!(parse_openai_response(&mk("report", "{}")).is_ok());
        assert!(parse_openai_response(&json!({"choices": [{"message": {"content": "ok", "tool_calls": null}}]})).is_ok());

        let long = "a".repeat(MAX_TOOL_CALL_NAME_BYTES + 1);
        let err = parse_openai_response(&mk(&long, "{}")).unwrap_err();
        assert_eq!(err.code, codes::PROVIDER_ERROR);
        assert!(err.message.contains("name is invalid"), "{}", err.message);
        assert!(!err.message.contains(&long), "the oversized name must not be echoed in full");
        for bad in ["has space", "slash/name", "", "colon:name", "ctrl\u{1}name"] {
            let err = parse_openai_response(&mk(bad, "{}")).unwrap_err();
            assert_eq!(err.code, codes::PROVIDER_ERROR, "name {bad:?} must be refused");
        }

        let calls: Vec<Value> = (0..=MAX_TOOL_CALLS_PER_RESPONSE)
            .map(|i| json!({"id": format!("c{i}"), "type": "function", "function": {"name": "report", "arguments": "{}"}}))
            .collect();
        let err = parse_openai_response(&json!({"choices": [{"message": {"tool_calls": calls}}]})).unwrap_err();
        assert_eq!(err.code, codes::PROVIDER_ERROR);
        assert!(err.message.contains("at most"), "{}", err.message);

        let big_args = format!("{{\"x\":\"{}\"}}", "a".repeat(MAX_TOOL_CALL_ARGUMENTS_BYTES));
        let err = parse_openai_response(&mk("report", &big_args)).unwrap_err();
        assert_eq!(err.code, codes::PROVIDER_ERROR);
        assert!(err.message.contains("arguments"), "{}", err.message);
        assert!(err.message.contains("at most"), "{}", err.message);

        let long_id = "x".repeat(MAX_TOOL_CALL_ID_BYTES + 1);
        let err = parse_openai_response(&json!({"choices": [{"message": {"tool_calls": [{"id": long_id, "type": "function", "function": {"name": "report", "arguments": "{}"}}]}}]})).unwrap_err();
        assert_eq!(err.code, codes::PROVIDER_ERROR);
        assert!(err.message.contains("id"), "{}", err.message);

        let bad_type = json!({"choices": [{"message": {"tool_calls": "nope"}}]});
        assert!(parse_openai_response(&bad_type).unwrap_err().message.contains("not an array"));
    }

    #[test]
    fn openai_response_parses_text_tool_calls_and_usage() {
        let v = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "thinking",
                    "tool_calls": [
                        {"id": "call_a", "type": "function", "function": {"name": "report", "arguments": "{}"}},
                        {"id": "call_b", "type": "function", "function": {"name": "drawing_line_create", "arguments": "{\"layer\":\"curves\",\"mode\":\"preview\"}"}}
                    ]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}
        });
        let r = parse_openai_response(&v).unwrap();
        assert_eq!(r.text, "thinking");
        assert_eq!(r.tool_calls.len(), 2);
        assert_eq!(r.tool_calls[1].arguments["layer"], "curves");
        assert_eq!(r.usage.unwrap().total_tokens, 15);
        assert_eq!(r.finish_reason.as_deref(), Some("tool_calls"));

        let bad = json!({"choices": [{"message": {"tool_calls": [{"id": "c", "type": "function", "function": {"name": "x", "arguments": "{not json"}}]}}]});
        let err = parse_openai_response(&bad).unwrap_err();
        assert_eq!(err.code, codes::PROVIDER_ERROR);
        assert!(parse_openai_response(&json!({"nothing": true})).is_err());
    }
}
