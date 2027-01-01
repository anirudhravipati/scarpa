# Addendum (principal follow-up, same day) — the agent side and "Scarpa follow me"

The principal added a second half that every relevant memo must address:

## What the agent must do

- Audio → transcript and video/frames are not just shown on the phone: they must reach the
  **agent inside Scarpa** and actually act on what it sees on the paper the architect is drawing.
- Example: the architect is drawing a plan on paper and says **"Scarpa, follow me — follow me and
  make this plan in the app as I keep doing it."** Scarpa should translate the paper drawing into
  the plan in the app incrementally as the architect keeps drawing.
- The agent **asks questions back**, and asks important questions rather than inventing facts:
  e.g. unknown scale ("what is this scale?"), material ("what is this material?"), whether an
  annotation/dimension is required, etc. Answers (voice or chat) feed the plan/proposal.
- It must perform whatever is requested **that Scarpa itself can actually do** — honest capability
  boundaries (typed refusal / not claimed where the plan or kernel cannot represent it yet), not
  hallucinated geometry or silent assumptions. Paper reading/measuring stays deterministic
  (sensor measures, kernel computes, agent names/proposes); the architect remains the controller.

## Provider requirement

- There must be an **agent layer that supports a wide variety of inference providers**:
  **OpenRouter, OrcaRouter, Fireworks, Anthropic, OpenAI-compatible APIs**, and especially in our
  case **Vercel AI Gateway token pass** (principal said "versal token pass"; likely means Vercel
  AI Gateway auth/token — API key, `VERCEL_OIDC_TOKEN` / OIDC bearer, and/or request-scoped BYOK
  "token pass" — research and design for all of these; flag the wording ambiguity honestly).
- Existing facts (verify in `loop/agent/src/`): `ModelProvider` trait with only `MockProvider` and
  one `OpenAiCompatibleProvider` (chat completions, non-streaming, text/tool calls only, API key
  from a named env var, timeout/cancel bounded); no image inputs, no Anthropic Messages API, no
  streaming, no provider/model catalog, no OIDC/BYOK, no fallback routing. `scarpa.agent/1` specs
  carry `model {provider, model, base_url, api_key_env, temperature, max_output_tokens}`. No
  secrets in specs/settings currently; API keys live in env.
- Design must cover: provider profiles/catalog (base URLs, auth header styles, model ids),
  OpenAI-compatible chat completions vs Anthropic Messages vs Responses-style where relevant,
  streaming (SSE) + tool calling + **image content parts** (for selected paper frames),
  auth methods (env key, OIDC token, Vercel token pass/BYOK), model listing/discovery, retries/
  timeouts/rate limits/429s/fallback order, capability detection (vision/tools/streaming/context
  size), cost/token budgets, cancellation, errors as typed rows, privacy disclosure (what
  pixels/text leave the machine when a cloud provider is used), offline/mock tests, and where
  keys live (env, OS keychain? never plain settings). Also decide how the UI Preferences exposes
  provider/model choice and account/token status honestly.

## Clarification (principal, same day): "follow me" is only an example

- "Scarpa follow me" is **illustrative of the complexity and smoothness**, not a fixed script, a
  single feature, or the only thing the agent does. Do **not** hard-code a follow-me-specific
  pipeline as the scope.
- The agent must handle **whatever one could reasonably ask of an architecture intern** working
  in Scarpa: understand the open plan and project context; read the screen/paper through selected
  frames and deterministic sensed data; answer questions about the drawing (sizes, areas,
  intersections, layers, sheets, what changed, consistency); propose and perform plan edits
  (draw/move/copy/rotate/trim/offset/layer/sheet/text), import sensed geometry, check the plan
  against conventions/notes, explain consequences, draft options, and ask good clarifying
  questions when information is missing or ambiguous; use agent memory/project notes across
  turns; know what Scarpa can and cannot do and refuse honestly.
- So design a **general tool-using agent runtime and conversation model** (system instructions,
  plan/paper context, tools = command catalog + queries + sensors + frame lookup + ask_user,
  memory, permissions, proposals, audit, streaming, provider harness) where follow-me is one
  stress case (long-running, real-time, question-rich, incremental). Any request type must work
  through the same loop.

## What each memo should now cover

Add a section addressing this addendum from your role's perspective:
- **architecture**: agent host + provider layer placement, UI wiring (agent session owned where),
  streamed events to phone/relay window, config/key storage, follow-me session lifecycle.
- **vision-events**: what the agent receives for "follow me" (paper observations + selected
  frames + temporal events), incremental diff/change detection, how questions/answers reference
  moments/frames, frame/observation provenance and honesty labels.
- **speech-agent**: follow-me mode state machine, question/answer turn-taking, scale/material/
  annotation clarifications, voice confirmation semantics for follow-me proposals, transcript +
  question cards, provider streaming/tool calls through the bridge.
- **phone-ux**: how "follow me" and agent questions appear in the 2-tab Camera/Chat design
  without clutter (voice-first Q&A, inline answer chips/reply, follow-me indicator, proposal
  confirmation).
- **desktop-ux**: follow-me / live translation status and agent questions in the relay window and
  main app, provider/model setup in Preferences, honest cloud-disclosure.
- **installer-platform**: provider keys/env/OIDC token handling, no secrets in install dir or
  settings, first-run provider setup, model/provider config data.
- **security-honesty**: LLM vision limits (never coordinates/measurements), cloud pixel
  disclosure and consent, key storage/redaction, prompt injection via transcript/paper text,
  voice-answer confirmation safety, "follow me" standing consent vs per-proposal confirm.
- **qa-oracle**: fake provider server matrix (Anthropic/OpenAI-compatible/gateway/OIDC/BYOK),
  deterministic follow-me scenarios, capability/budget tests, what must be measured.
- **field-workflow**: "follow me" as the flagship field scenario; question cadence/annoyance,
  scale calibration, material/annotation questions, corrections/undo, trust.
