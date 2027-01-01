# Provider layer for the Scarpa agent — design memo

Role: LLM gateway / agent provider engineer. Date: 2027-01-01. Design-only; no product code changed.
Per the principal clarification, this layer serves a **general architecture-intern-level tool-using
agent** (arbitrary requests, questions, plan edits, selected images, questions back, streaming,
multi-turn memory), not a follow-me script. "Follow me" is only one long-running image-bearing,
multi-turn scenario that exercises the same primitives. Any agent spec/session can choose any
connection/model and run the existing tool loop (`loop/agent/src/session.rs`).

## 1. Recommendation

Grow `loop/agent/src/provider.rs` into a `provider/` module: a normalized streaming turn API (text
deltas, tool-call deltas assembled with bounds, usage, finish reason, typed errors), multimodal
user parts (text + prepared image bytes), and capability declarations; adapters for OpenAI-compatible
Chat Completions, native Anthropic Messages, and the deterministic mock; built-in **profiles**
(OpenAI, Anthropic, OpenRouter, OrcaRouter, Fireworks, Vercel AI Gateway, local Ollama/llama.cpp,
custom URLs) separate from **named connections** in a secret-free `scarpa.providers/1` file; v0
auth from environment variables only (`*_API_KEY`, `VERCEL_OIDC_TOKEN`), request-scoped BYOK passed
from env into the request body and never persisted; explicit-only cross-model fallback; retries,
timeouts, cancellation, budgets and redaction in the runtime. Preserve `ModelProvider::complete`,
`CompletionRequest`, `ChatMessage` and `OpenAiCompatibleProvider` exactly so all 159 existing
`loop/agent` tests and specs keep passing.

## 2. What exists today (grounded)

- `provider.rs:128-132`: `ModelProvider { name(); complete(&mut self, &CompletionRequest) ->
  AgentResult<CompletionResponse> }`; `ChatMessage` `System/User(String)/Assistant/Tool`;
  `CompletionRequest` has 5 fields; only `MockProvider` and `OpenAiCompatibleProvider`
  (non-streaming `POST <base_url>/chat/completions`, Bearer key from env, no redirects, 2 MiB/64 KiB
  caps, rustls+ring+webpki in `loop/agent/Cargo.toml:22-24`).
- `spec.rs:55-82,585-705`: strict `scarpa.agent/1` `model {provider: mock|openai-compatible, model,
  base_url?, api_key_env?, temperature?, max_output_tokens}`; `api_key_env` is an env-var name;
  base URL `http(s)://host[/…]`, no userinfo/query/fragment.
- `session.rs:520-577`: system + context user message; blocking `complete` per step; wall-clock
  `permissions.timeout_ms` bounds the **whole run**; token budget checked before the next call from
  reported usage; `read:false` never reads plan bytes.
- Provider construction is duplicated: `main.rs:652-728` and `bridge.rs:2390-2432` (defaults
  missing base URL to OpenAI, key env to `SCARPA_LLM_API_KEY`). Bridge runs turns on a worker
  (`bridge.rs:2434-2485`) and only collects final `AgentEvent::Text`; `ProviderChoice` =
  `mock|openai` (`bridge.rs:55-75`). `context.rs:19-40` is 16 KiB JSON with no images.
- `prefs.rs:1-8,203-230`: `scarpa.settings/1` holds only non-secret prefs ("No API keys live
  here"); no provider UI. Speech precedent (`docs/paper-loop/speech.md:131-183`): embedded catalog,
  explicit download showing size/source/licence, SHA-256 verified, CLI for UI/agent.

## 3. Normalized provider model (additive, test-compatible)

Existing tests construct `CompletionRequest` with 5 fields, pattern-match `ChatMessage::User {
content }`, and assert exact `openai_request_body`/`parse_openai_response` shapes
(`loop/agent/tests/context_tests.rs:96-101`, `openai_provider_tests.rs:142`, `provider.rs:735-833`).
So do **not** add fields to `CompletionRequest` or change existing `ChatMessage` variants; add a
parallel streaming surface:

```rust
pub struct StreamRequest {
    pub base: CompletionRequest,   // model, messages, tools, temperature, max_output_tokens
    pub routing: RoutingOptions,   // explicit upstream order/only/zdr per call
    pub byok: ByokRequest,         // resolved SecretStrings, redacted Debug
    pub cancel: CancelToken,       // Arc<AtomicBool> + deadline
    pub turn_timeout: Duration,    // this model call only
    pub max_stream_bytes: usize,   // default 4 MiB total, 256 KiB event/line
}
pub trait ModelProvider {
    fn name(&self) -> &str;
    fn complete(&mut self, request: &CompletionRequest) -> AgentResult<CompletionResponse>;
    fn capabilities(&self) -> Capabilities { Capabilities::legacy() }
    /// Default = legacy non-streaming: emits NO deltas, returns whole response (mock/tests unchanged).
    fn stream_turn(&mut self, req: &StreamRequest,
                   sink: &mut dyn FnMut(StreamDelta) -> ControlFlow<()>)
        -> AgentResult<CompletionResponse> { /* wraps complete(&req.base) */ }
}
```

- Additive message variant `ChatMessage::UserParts { parts: Vec<ContentPart> }` (tag
  `user_parts`): `Text(String)` | `Image(ImagePart { media_type: Jpeg|Png|WebP, bytes: Vec<u8>,
  label: String, provenance: ImageProvenance })`. Provenance (frame id, capture time, source label
  — **no geometry**) feeds audit metadata and a model-visible caption; the vision/relay layer
  prepares/resizes pixels, adapters only base64-encode.
- `StreamDelta`: `Text { text }`, `ToolCallStart { index, id, name }`, `ToolCallArgs { index,
  delta }`, `Usage(TokenUsage)` (normalized cumulative for the turn), `Finish(FinishReason)`,
  `Retry { attempt, after_ms, reason }`, `ProviderNotice { kind, text }` (bounded; e.g. gateway
  upstream fallback unknown to us, never invented).
- `FinishReason { Stop, ToolCalls, Length, ContentFilter, Refusal, Other(String) }`; existing
  `CompletionResponse.finish_reason: Option<String>` stays (canonical string). `Length` with
  incomplete tool JSON → typed error; `ContentFilter`/`Refusal` → honest error event, never an empty
  answer. `TokenUsage` keeps the 3 fields; optionally adds `cached_prompt_tokens`,
  `reasoning_tokens` with `serde(default, skip_serializing_if)`.
- One shared **`TurnAssembler`** turns adapter events into `CompletionResponse`: ≤64 tool calls,
  ids ≤256 B (no control chars), names ≤128 B `[A-Za-z0-9_.-]`, argument JSON ≤256 KiB (reuse
  `provider.rs:16-26`), accumulates fragments by index, parses JSON only at block/stream end,
  bounds total text. Adapters never construct `ToolCall`s themselves; the assembler is tested once
  against every wire fixture.
- New stable error codes in `error.rs` alongside existing ones: `ProviderAuth` (401/403/402),
  `ProviderRateLimited` (429), `ProviderUnavailable` (5xx/connect), `CapabilityUnsupported`,
  `ContextTooLarge`, `ProviderRefused`, `ProviderStreamBroken` (bad/premature SSE), `TlsError`;
  reuse `ProviderConfig`, `ProviderError`, `BudgetExceeded`, `Timeout`, `Cancelled`. Messages name
  profile/model/status and a bounded provider message; never a key.

## 4. Adapters, profiles, capability matrix

One adapter per **API flavour**; profiles are data (flavour + base URL + auth style + headers):

| profile | flavour | base URL | v0 auth (env) | notes (verified 2027-01-01 unless marked) |
|---|---|---|---|---|
| `openai` | OpenAI Chat | `https://api.openai.com/v1` | Bearer `OPENAI_API_KEY` | `/v1/models` ids only; `image_url` data URL |
| `anthropic` | Anthropic Messages | `https://api.anthropic.com` → `/v1/messages` | `x-api-key` + required `anthropic-version`, `ANTHROPIC_API_KEY` | native content blocks; `/v1/models` |
| `openrouter` | OpenAI Chat | `https://openrouter.ai/api/v1` | Bearer `OPENROUTER_API_KEY` | `/api/v1/models` rich metadata; body `provider{}` routing |
| `orcarouter` | OpenAI Chat (also Messages) | `https://api.orcarouter.ai/v1` | Bearer `sk-orca-…`, `ORCAROUTER_API_KEY` | `/v1/models`; Messages base `https://api.orcarouter.ai` |
| `fireworks` | OpenAI Chat | `https://api.fireworks.ai/inference/v1` | Bearer `fw_…`, `FIREWORKS_API_KEY` | ids `accounts/fireworks/models/…`; also Messages/Responses endpoints |
| `vercel-ai-gateway` | OpenAI Chat (also Messages) | `https://ai-gateway.vercel.sh/v1` (Messages: base `https://ai-gateway.vercel.sh`) | Bearer `AI_GATEWAY_API_KEY` or `VERCEL_OIDC_TOKEN` | `/v1/models`; `providerOptions.gateway` routing/BYOK/ZDR |
| `ollama` | OpenAI Chat | `http://localhost:11434/v1` | none / placeholder `ollama` ignored | loopback http allowed; base64 images (image URL unsupported per docs); tools/streaming |
| `llama-cpp` | OpenAI Chat | `http://localhost:8080/v1` | none | model-dependent; endpoints beyond chat unverified |
| `custom-openai`, `custom-anthropic` | either | user URL | none or env | user-declared model metadata |

Verified wire facts:

- **OpenAI Chat Completions**: `stream: true` + `stream_options: {"include_usage": true}`; chunks
  `choices[].delta.content` and `delta.tool_calls[]` (`index`, `id`, `function.name`,
  `function.arguments` fragments); usage arrives in an extra empty-`choices` chunk before
  `data: [DONE]` and is absent if interrupted (report usage unknown, not zero). Images: user
  `content` array `{"type":"text","text":…}` + `{"type":"image_url","image_url":{"url":
  "data:image/jpeg;base64,…","detail":"auto|low|high|original"}}`. Tools: `{"type":"function",
  "function":{name,description,parameters}}`, `tool_choice:"auto"`.
- **Anthropic Messages**: top-level `system`; user blocks `{"type":"text"}` and `{"type":"image",
  "source":{"type":"base64","media_type":"image/jpeg|png|webp|gif","data":…}}`; tools use
  `input_schema`; assistant `tool_use` `{id,name,input:{…}}`; tool results in the **next user
  message** as `{"type":"tool_result","tool_use_id","content":…}` (multiple results combined into
  one user turn); `max_tokens` required. SSE: `message_start` (input usage), `content_block_start/
  delta/stop`, `message_delta` (cumulative output usage, `stop_reason`), `message_stop`, `ping`,
  `error`; `text_delta`, `input_json_delta.partial_json` (final input is an object),
  `thinking_delta`/`signature_delta` ignored for v0 and not shown as answer.
- **OpenRouter**: body `provider {order, only, ignore, allow_fallbacks (default true),
  data_collection: "allow"|"deny", zdr: true}`, `models[]` for fallback; `/api/v1/models` filters
  `input_modalities=image`, `supported_parameters=tools`, `context`. Attribution headers
  `HTTP-Referer` (creates a **public app page** by default), `X-OpenRouter-Title`, `X-OpenRouter-
  App-Visibility: hidden` — default Scarpa sends none (no public listing); optional title+hidden
  if the user enables attribution.
- **Vercel AI Gateway**: `/v1/chat/completions` and `/v1/messages`; `providerOptions.gateway.
  {order, only, sort, zeroDataRetention, byok}` in the JSON body for both flavours; `order` is
  upstream provider attempt order with failover. Default routing already fails over between
  providers serving the same model. ZDR: paid plans or purchased credits/active Token Pass;
  `zeroDataRetention: true` routes only through ZDR providers; request-scoped BYOK credentials
  can carry `zeroDataRetention: true` and are tried in array order.
- **OrcaRouter**: OpenAI SDK-compatible at `https://api.orcarouter.ai/v1`, Bearer `sk-orca-…`,
  `/v1/models` returns `supported_endpoint_types`; docs list streaming, tools, vision.
- **Vercel "token pass"** (flagged ambiguity — three verified readings, all supported):
  (1) **Token Pass** is a real AI Gateway subscription billed for featured models served by the
  `token-pass` provider (currently Wafer), ZDR included; standard keys, Token Pass-scoped keys
  (ordinary API keys limited to featured models), OIDC tokens and Vercel access tokens all spend
  it; no special request header. (2) **OIDC** `Authorization: Bearer $VERCEL_OIDC_TOKEN` replaces
  an API key (API key wins if both sent); on Vercel the token arrives in the Function's inbound
  `x-vercel-oidc-token` header, locally `vercel env pull` writes `VERCEL_OIDC_TOKEN` (12 h
  expiry); a desktop app reads only the env var and never sends `x-vercel-oidc-token` to the
  gateway. (3) **Request-scoped BYOK / token pass-through**: `providerOptions.gateway.byok`
  carries a provider key per request (e.g. `anthropic: [{apiKey, zeroDataRetention}]`); it goes in
  the request body, is never logged, and the gateway falls back to Vercel's keys on failure unless
  the team enables "No Fallback to Vercel Keys" in the dashboard (we cannot set that per request).

**Capability matrix** (truth for the flavour/profile; per-model flags come from catalog metadata
and are labelled `declared` / `user-declared`, never shown as verified):

| capability | OpenAI Chat | Anthropic | OpenRouter | OrcaRouter | Fireworks | Vercel GW | Ollama/llama.cpp | Mock |
|---|---|---|---|---|---|---|---|---|
| SSE streaming | yes | typed events | OpenAI SSE | yes | yes | yes | yes | no (one-shot) |
| tool calls | yes | blocks | OpenAI | yes | yes | yes | model-dependent | scripted |
| image input | `image_url` data URL | base64 block | `image_url` data URL | model-dependent | model-dependent | upstream-dependent | base64, model-dependent | no |
| model list | `/v1/models` | `/v1/models` | `/api/v1/models` | `/v1/models` | endpoint unverified path | `/v1/models` | unverified | n/a |
| metadata | ids | ids/names | rich | ids/endpoints | catalog only | rich | local model_meta | n/a |

`Capabilities { streaming, tools, images, model_listing, max_context: Option<u32>, source:
Declared|UserDeclared|Catalog }`. **Images fail closed**: if the model is not declared image-capable,
`stream_turn` returns `CapabilityUnsupported` before any network call (no pixels leave, no cost).
An explicit per-model user override is stored as `user_declared`. Tools are required for the tool
loop: a non-tool model is refused at session start (plain chat agents excepted). Streaming
unsupported → transparent non-streaming call (no semantic loss). A 400 naming an unsupported
optional field (`stream_options`, `provider` routing) may be retried once without that field only
after headers and before any content; record the downgrade in the audit row.

## 5. Configuration, profiles and auth

- **`scarpa.providers/1`** lives in the user data dir beside settings (resolved like
  `resolve_settings_path` in `loop/ui/src/prefs.rs`; `SCARPA_PROVIDERS_PATH` override for tests),
  never in the install root, never auto-loaded from a plan workspace (a shared plan dir is
  untrusted input). Strict schema (`deny_unknown_fields`); **no secret values** — keys named
  `api_key`, `token`, `secret`, `password` or inline `byok` values are refused at any depth:
  ```json
  { "schema": "scarpa.providers/1",
    "connections": [{ "id": "work-vercel", "profile": "vercel-ai-gateway", "label": "Work Vercel",
      "base_url": null, "auth": {"kind": "env", "env": "AI_GATEWAY_API_KEY"},
      "models": ["anthropic/claude-sonnet-5"],
      "model_meta": {"anthropic/claude-sonnet-5": {"context_window": 200000, "vision": true,
                     "tools": true, "declared_by": "user"}},
      "byok": {"anthropic": {"env": "ANTHROPIC_API_KEY", "zero_data_retention": true}},
      "routing": {"order": ["anthropic"], "zero_data_retention": true} }],
    "defaults": {"connection": "work-vercel", "model": "anthropic/claude-sonnet-5"},
    "fallback": {"mode": "explicit", "chain": [{"connection": "openrouter", "model": "…"}]} }
  ```
  Auth kinds: `{"kind":"env","env":"VAR"}`, `{"kind":"vercel_oidc","env":"VERCEL_OIDC_TOKEN"}`
  (token re-read per call so rotation is picked up), `{"kind":"env_preferred","env":"…",
  "fallback_env":"VERCEL_OIDC_TOKEN"}`, `{"kind":"none"}` (loopback only). Empty/missing env var →
  typed `ProviderConfig` naming only the variable. Multiple keys per provider in v0 = one env var
  per connection (user can define two connections); automatic multi-key rotation is not v0 (BYOK
  arrays are supported through Vercel only when the user maps several env vars, tried in order by
  the gateway).
- **Spec evolution (additive, `scarpa.agent/1`)**: `model` keeps today's inline form unchanged
  (`provider: mock|openai-compatible` + `base_url`/`api_key_env`; all existing validation/tests
  untouched) **or** names a connection: `{"connection":"work-vercel","model":
  "anthropic/claude-sonnet-5","temperature":0.1,"max_output_tokens":4096}` (`ProviderKind::
  Connection`, `provider` omitted). Mixing inline fields with `connection` is refused. Specs carry
  behaviour/permissions only; connection + model are chosen per run/session (`run --connection X
  --model Y`, UI selector) and the override is recorded in the session event and audit. Legacy
  specs construct an implicit inline connection.
- **Secrets v0 = env vars only** (consistent with the spec rule and `prefs.rs`). No keychain
  dependency yet; Preferences names the expected env var per connection and shows only whether it
  is set. OIDC status decodes the JWT `exp` locally (unsigned, labelled as a local estimate) to
  warn about the 12 h rollover. Token Pass is described as account billing context, not verified
  entitlement. OS keychain is a later slice with its own licence/security review.
- **Redaction/validation**: `SecretString` (private bytes, `Debug`/`Display` → `<redacted>`); all
  configured secret values are scrubbed from provider error text before events/audit/CLI; headers
  and bodies are never logged; adapters/connections redact auth in `Debug`. Base URLs: `https`
  anywhere, `http` only for loopback (`localhost`, `127.0.0.1`, `[::1]`), ≤512 chars, no userinfo/
  query/fragment. Redirects stay disabled (`max_redirects(0)`; 3xx typed so keys are never
  forwarded). TLS = rustls+ring+webpki roots only: corporate/system CAs and self-signed local
  HTTPS fail typed (`TlsError`) in v0. No implicit proxy; no network at launch, idle or model-list
  refresh unless the user clicks.
- **UI Preferences flow** (desktop-ux memo owns layout): connection list with honest status
  (`key present in AI_GATEWAY_API_KEY` / `VERCEL_OIDC_TOKEN present, local expiry ~…` / `key
  missing` / `not verified`); add connection (profile → optional base URL → auth env name → BYOK
  env mappings); **only** explicit network actions are "Test connection" and "Refresh models"
  (one bounded request, timestamped result); model picker from cache + manual id; default and
  fallback chain editor with a plain privacy warning ("if the first fails, text/pixels may go to
  the next provider"); per-agent/session override. No telemetry, no silent probe.

## 6. Runtime behaviour

- **Streaming into session/bridge/relay/UI**: session calls `stream_turn` instead of `complete`.
  Default `stream_turn` emits no deltas → one `AgentEvent::Text` per turn exactly as today (all
  session/mock/JSONL tests unchanged). Streaming adapters emit `AgentEvent::TextDelta { step,
  delta }` live to the `run_streaming` sink only (ephemeral, not stored in `RunReport.events`);
  the assembled turn text still becomes one authoritative `AgentEvent::Text` (reconcile), so
  `report.texts()` and old consumers stay right. Bridge switches to `run_streaming` with a sink
  forwarding to its worker channel, coalesces deltas into the active transcript entry (throttled
  publication ~100–200 ms, measured), reconciles on `Text`, and exposes an additive
  `streaming: true` flag on the in-progress entry for the phone page. Tool calls emit `ToolCall`
  only after assembly/validation, before execution; permission gate, proposals, audit and
  `read:false` behaviour are untouched.
- **Tool-call assembly**: shared `TurnAssembler` (§3). OpenAI id/name fragments append until
  arguments start (then frozen); Anthropic id/name from `content_block_start`, input from
  `input_json_delta` fragments. Incomplete JSON or `finish_reason: length` → typed `ProviderError`,
  nothing executed. Calls execute sequentially under existing cancel/deadline checks
  (`session.rs:604-641`).
- **Retries/backoff**: only before **any content or tool event has been emitted** to the user (a
  retry after partial text would duplicate/contradict it). Retryable: connect/handshake timeouts,
  408, 429, 500/502/503/504/529, or a 200 stream that breaks before its first delta. Honour
  `Retry-After` (seconds/HTTP date) and OpenRouter `X-RateLimit-Reset` (ms epoch); wait capped at
  `min(remaining turn budget, 30 s)`; max 2 retries (3 attempts), 0.5 s/1.5 s exponential + jitter
  (injectable clock/sleeper for deterministic tests). Never retried: 400/401/402/403/404/413/422,
  redirects, TLS errors, capability errors, malformed SSE/JSON, budget/cancel. Exhausted 429 →
  `ProviderRateLimited` with wait hint; no fallback unless an explicit chain exists.
- **Timeouts/cancellation**: connect + response-header timeouts; streaming uses
  `timeout_recv_body(None)` + `timeout_per_read(Some(idle))` (ureq 3.6.1 exposes
  `timeout_per_read`/`timeout_per_call` and incremental `Body::as_reader`/`into_reader`), plus a
  turn deadline `min(turn_timeout default 120 s, remaining budget)`. A blocking read cannot see an
  `AtomicBool`, so each streaming call runs on a short-lived reader thread owning the `BodyReader`
  and parsing SSE into an `mpsc` channel; the session waits with `recv_timeout(100 ms)`, checking
  cancel/deadline each tick. Cancel/timeout → typed immediately, receiver dropped; the reader sees
  the closed channel at its next chunk or idle timeout and closes the socket. One reader thread per
  active stream. Existing `run()` wall-clock semantics stay for CLI/tests; persistent sessions use
  `run_turn` so `timeout_ms` bounds each model/tool call/turn, not idle time between user messages.
- **Budgets/cost**: keep `max_tokens_per_run`; add session `max_requests` (model calls),
  `max_total_tokens`, `max_images_per_turn`/`max_image_bytes`, optional `max_cost_usd`. Preflight
  before each call: estimate tokens (chars/4 + fixed conservative per-image allowance, labelled
  ESTIMATE) and refuse `ContextTooLarge` if over context; enforce token/request budgets from
  previous reported usage; cost = tokens × catalog price with price source/date, labelled
  ESTIMATE, never zero when price is unknown. Streaming usage arrives only at turn end (absent if
  interrupted): budgets stop **between calls**, already-streamed text is not retracted, tool calls
  are not executed after a budget stop, and missing usage is recorded as unknown.
- **Fallback policy**: default **one target, no automatic cross-model/cross-provider fallback** —
  silent fallback would send plan text/pixels to a provider the user did not pick (privacy consent)
  and change cost/model behaviour unannounced. Same-target transient retries are allowed. An
  explicit ordered chain (`fallback.chain` or per-session override) is tried only on transient
  failures (429/5xx/timeout/no-content stream error) and only to entries whose declared
  capabilities cover the request (tools; images if the request carries images). An image-blind
  entry is skipped with a typed note — images are **never dropped**. Each switch emits a visible
  event/notice and audit row (`from`, `to`, reason) and the UI/phone shows "answered by <model>
  after <first> was rate-limited". Vendor-internal routing (OpenRouter `allow_fallbacks`, Vercel
  Gateway provider failover) is part of the connection's disclosed routing; OpenRouter
  `data_collection`/`zdr`/`allow_fallbacks` and Vercel `zeroDataRetention`/`order` are explicit
  options shown in Preferences (no hidden Scarpa privacy downgrade; default = gateway defaults).
- **Context trimming**: keep 16 KiB plan context; for growing conversations never drop the system
  prompt, the current user request, or tool results paired with the latest assistant tool calls.
  Order: (1) elide old tool-result contents to `[tool result elided: <n> bytes, call <id>]`;
  (2) collapse oldest assistant/tool exchanges to a compact marker; (3) drop oldest image parts
  first, replaced by `[image omitted to fit context: <label>, <media>, <bytes>, provenance…]`;
  (4) still too large → `ContextTooLarge`, not a silent cut of the request. Every elision emits a
  `context_trimmed` event/audit record. LLM summarisation of old turns is later, explicit,
  cost/privacy-disclosed, never automatic.
- **Audit/logging**: per model call append `provider_request` (connection id, profile, model,
  step, message/part counts, image count/bytes/sha256-8, estimated request tokens, routing with
  env var **names** only) and `provider_response`/`provider_error` (HTTP status, finish reason,
  usage, estimated cost, latency, retries, fallback-from, error code). Never keys, auth headers,
  bodies, prompt text or pixels. CLI `--jsonl` gets additive event types (`text_delta`,
  `provider_call`, `provider_notice`, `context_trimmed`); existing shapes unchanged.

## 7. Catalog, discovery, offline tests

- Built-in **profiles** are Rust constants; a tiny curated model hint list per profile carries ids
  with `declared_by: "scarpa-catalog"` and a date, not asserted capabilities/prices. Users add
  `model_meta` (`declared_by: "user"`).
- **Discovery is explicit**: `GET` per flavour (`/v1/models`, OpenRouter `/api/v1/models` with
  filters, Anthropic `/v1/models`) parsed tolerantly into `ModelInfo { id, display_name,
  context_window?, input_modalities?, tools?, pricing?, source_url, fetched_at }`; cached in
  `<data-dir>/providers.cache.json`, shown stale after 24 h (display only, no auto-refresh).
  Cache is untrusted display metadata (≤2000 models, capped strings); it never by itself permits
  sending pixels without user confirmation.
- **Offline tests**: local HTTP/1.1 fixture server (as in `tests/openai_provider_tests.rs`)
  serving recorded JSON/SSE: OpenAI text/tool/usage chunks; Anthropic typed events with split
  `input_json_delta`; Vercel BYOK/OIDC request capture (assert exact headers/body and no secret in
  Debug/errors/audit); OpenRouter routing; OrcaRouter/Fireworks; Ollama/llama.cpp no-auth;
  `/models`; error matrix (400/401/402/403/429+Retry-After/500/529/redirect/oversize/slow idle/
  stalled stream/premature EOF/malformed SSE/JSON); an image-bearing multi-turn tool loop proving
  pixels appear only in the intended JSON field and never in logs/audit. No real network, keys or
  models in the default gate.

## 8. Code-level sketch, migration, dependencies

```
loop/agent/src/provider/
  mod.rs        // re-exports, ModelProvider defaults, Capabilities, legacy helpers
  types.rs      // StreamRequest, StreamDelta, FinishReason, ContentPart, ImagePart, SecretString
  sse.rs        // incremental SSE: event/data/id/retry/comments, multi-line data, CRLF/LF,
                //   UTF-8 across chunks, [DONE], 256 KiB line cap, 4 MiB total cap
  assembler.rs  // TurnAssembler: text/tool slots/usage/finish → CompletionResponse + bounds
  http.rs       // ureq agent factory (rustls ring/webpki, no redirects, timeouts), bounded bodies
  openai.rs     // Chat flavour: request body (keeps openai_request_body legacy shape), SSE, /models
  anthropic.rs  // Messages flavour: system, blocks, tool_use/tool_result grouping, typed SSE
  mock.rs       // MockProvider stays non-streaming; optional scripted deltas (new additive key)
  profiles.rs   // built-in profiles, flavours, auth kinds, headers
  config.rs     // scarpa.providers/1 strict parse/validate, SecretString resolution, URL rules
  resolve.rs    // resolve_provider(spec, connections, overrides, cancel) → Box<dyn ModelProvider>
  budget.rs     // token/cost estimates from metadata, counters
```

Wire example (only place pixels appear), OpenAI Chat with image:
```json
{ "model": "gpt-…", "stream": true, "stream_options": {"include_usage": true},
  "max_tokens": 4096, "temperature": 0.1, "tool_choice": "auto", "tools": [ … ],
  "messages": [
    {"role": "system", "content": "…"},
    {"role": "user", "content": [
      {"type": "text", "text": "Selected frame f-12 (relay camera, 2027-01-01T10:02:11Z). Architect request: …"},
      {"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,/9j/4AAQ…", "detail": "auto"}}]}] }
```
Chunks map: `delta.content` → `Text`; `delta.tool_calls[{index:0,id:"call_1",function:{name:
"drawing_line_create",arguments:"{\"layer\":"}}]` → `ToolCallStart`/`ToolCallArgs`;
`usage{…}` → `Usage`; `finish_reason` → `Finish`; `[DONE]` → end. Anthropic: `system` top-level,
`tools[].input_schema`, base64 `image` block, `content_block_start` tool_use → `ToolCallStart`,
`input_json_delta.partial_json` → `ToolCallArgs`, usage from `message_start` + `message_delta`,
`stop_reason end_turn|tool_use|max_tokens`. Vercel BYOK: `Authorization: Bearer
$AI_GATEWAY_API_KEY` (or `$VERCEL_OIDC_TOKEN`) plus body `"providerOptions":{"gateway":{"order":
[…],"zeroDataRetention":true,"byok":{"anthropic":[{"apiKey":"…","zeroDataRetention":true}]}}}`,
assembled from `SecretString`s at send time; body `Debug` redacted, never written to disk.

**Migration**: (1) `OpenAiCompatibleProvider::new(base_url, model, api_key_env, timeout)` and its
impl stay, re-expressed on the `openai` flavour with legacy body/parse functions verbatim
(`provider.rs` + `openai_provider_tests.rs` green). (2) Built-in specs/examples and bridge's
legacy defaults unchanged; `ProviderKind::Connection` only for the new shape. (3) `main.rs` and
`bridge.rs` both call `resolve_provider`; bridge keeps `mock|openai` parsing and defaults, adds
`--connection/--model` and `scarpa-agent providers list|status|models [--refresh]`. (4) Session
adds `stream_turn`/`run_turn`, additive events and audit rows. (5) Any edit to existing
tests/fixtures is a separate `Oracle-change:` commit; new fixture/property tests are additions by
the independent pod.

**Dependencies/licences**: no new HTTP stack — ureq 3.6.1 (MIT/Apache-2.0) already has
`Body::as_reader`/`into_reader`, `timeout_per_read`/`timeout_per_call` (verified in
`ureq-3.6.1/src/body/mod.rs`, `config.rs`); reuse rustls 0.23.48 ring/webpki. No reqwest/hyper/
tokio in `scarpa-agent` (tokio already exists in bridge/relay if ever needed). Add `base64 =
"=0.22.1"` (MIT/Apache-2.0; already in bridge/relay lockfiles); hand-written `sse.rs` (~120
lines) avoids another crate. No vendor/paid SDKs, no JS. Keychain later adds platform crates and a
licence review; not v0.

## 9. Phases and what must be measured

- **P1 foundations (no behaviour change)**: module split, types, SSE, assembler, HTTP factory,
  profiles + `scarpa.providers/1` validation + `resolve_provider`, CLI `providers list/status`.
  Measure: existing 159/159 tests; zero new network calls; config/secret-refusal/URL properties.
- **P2 streaming + tools + images (OpenAI flavour, local profiles)**: reader thread, `TextDelta`,
  `stream_turn`, image parts, capability refusal, Ollama/llama.cpp/custom, audit rows. Measure:
  time-to-first-delta, deltas/s overhead, cancel latency (<250 ms stalled), memory caps, phone
  reconcile, fixture matrix.
- **P3 Anthropic native + Gateway auth/BYOK/routing**: Messages non-stream + SSE, tool_result
  grouping, split JSON; Anthropic-compatible profiles; Vercel key/OIDC/Token Pass key, BYOK+ZDR,
  `providerOptions.gateway` routing; OpenRouter/OrcaRouter/Fireworks. Measure: captured request per
  profile; secret-scrub property (no secret in any event/error/audit/Debug output); TLS/redirect/
  body-cap regressions.
- **P4 persistent sessions + product surface**: `run_turn`, trimming, request/token/cost budgets,
  explicit fallback chain + notices, Preferences providers flow, discovery cache, relay-window
  streaming, cloud-pixel/Token Pass/BYOK disclosure. Measure: token estimate vs reported prompt
  tokens (state error honestly), budget stops, fallback privacy matrix; keyed real-LLM smoke run
  only as a manual non-gate demo.

## 10. Open questions

1. **"Vercel token pass"**: Vercel **Token Pass** (billing/featured models), Vercel **OIDC token**
   (`VERCEL_OIDC_TOKEN`), or a **provider key per request** (BYOK)? All three are supported.
2. **Key storage v0**: env vars only (no keychain yet) with expected-variable/presence in
   Preferences — acceptable, or required for the first slice?
3. **BYOK fallback**: gateway may fall back to Vercel's keys unless disabled in the team dashboard
   — is a warning + optional ZDR flag enough, or must Scarpa refuse non-ZDR BYOK?
4. **Cross-provider fallback**: explicit-only with a visible notice (recommended) vs opt-in
   automatic failover on rate limits?
5. **Routing privacy defaults**: strict ZDR/no-data-collection by default (may fail on some
   models/accounts) or gateway defaults with a visible toggle?
6. **Image budget**: max frames/turn, bytes, and re-encoding (vision/relay layer) — which limits in
   Preferences?
7. **Cost budgets**: estimated USD cap in v0, or tokens/requests only until prices are curated?
8. **OpenAI Responses API**: needed for any target model, or is Chat Completions enough for v1?
9. **Streaming persistence**: ephemeral deltas only with final `Text` recorded (proposed), or
   deltas kept in JSONL for replay?
10. **Anthropic version header**: pin documented `2023-06-01` or the `2026-10-21` seen in one
    current docs example?
