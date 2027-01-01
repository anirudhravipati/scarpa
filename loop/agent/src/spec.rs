//! `scarpa.agent/1` — the declarative agent specification, loaded strictly.
//!
//! Agents are data: a JSON file validated here. Unknown keys are refused at every level, ids
//! are tokens, permissions must be internally consistent (an agent cannot grant itself tools or
//! commits beyond its spec), and `commit: "auto"` is scoped to exact, non-destructive commands
//! in `commit_command_allow`.

use crate::catalog::CommandCatalog;
use crate::error::{AgentError, AgentResult};
use crate::glob::{any_pattern_matches, validate_pattern};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const AGENT_SCHEMA: &str = "scarpa.agent/1";

/// Query tools a spec may request in `tools.queries`.
pub const KNOWN_QUERIES: &[&str] = &["report", "export-json", "commands", "sensors"];
/// Sensor tools a spec may request in `tools.sensors`.
pub const KNOWN_SENSORS: &[&str] = &["dxf", "image", "trace"];

/// Exact command names that are destructive by definition and can never be auto-committed.
/// The catalog's `requires_confirm` flag is checked in addition to this list at validation time.
pub const DESTRUCTIVE_COMMANDS: &[&str] = &["drawing.erase", "drawing.accept"];

/// The commit policy of an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommitMode {
    Never,
    Confirm,
    Auto,
}

impl CommitMode {
    pub fn as_str(self) -> &'static str {
        match self {
            CommitMode::Never => "never",
            CommitMode::Confirm => "confirm",
            CommitMode::Auto => "auto",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "never" => Some(CommitMode::Never),
            "confirm" => Some(CommitMode::Confirm),
            "auto" => Some(CommitMode::Auto),
            _ => None,
        }
    }
}

/// Model provider named in a spec file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderKind {
    #[serde(rename = "mock")]
    Mock,
    #[serde(rename = "openai-compatible")]
    OpenAiCompatible,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::Mock => "mock",
            ProviderKind::OpenAiCompatible => "openai-compatible",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelConfig {
    pub provider: ProviderKind,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    pub max_output_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolConfig {
    pub commands: Vec<String>,
    pub queries: Vec<String>,
    pub sensors: Vec<String>,
    pub code_mode: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Permissions {
    pub read: bool,
    pub preview: bool,
    pub commit: CommitMode,
    pub commit_command_allow: Vec<String>,
    pub max_commands_per_run: usize,
    pub max_script_ops: u64,
    pub timeout_ms: u64,
    pub max_tool_calls: usize,
    pub max_tokens_per_run: u64,
}

impl Permissions {
    /// Permissions for a standalone human-run script (not an agent spec): full command
    /// visibility, policy chosen on the command line, default policy `confirm` (propose only).
    pub fn for_standalone_script(commit: CommitMode, allowlist: Vec<String>) -> Self {
        Permissions {
            read: true,
            preview: true,
            commit,
            commit_command_allow: allowlist,
            max_commands_per_run: 500,
            max_script_ops: 200_000,
            timeout_ms: 60_000,
            max_tool_calls: 64,
            max_tokens_per_run: 200_000,
        }
    }

    /// May `command` be auto-committed directly under this policy? Exact allowlist match only,
    /// and the command must not be destructive by name.
    pub fn auto_allows(&self, command: &str) -> bool {
        self.commit == CommitMode::Auto
            && self
                .commit_command_allow
                .iter()
                .any(|allowed| allowed == command)
            && !is_destructive_name(command)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextConfig {
    pub selection: bool,
    pub active_space: bool,
    pub report: bool,
    pub nearby: bool,
    pub conventions: bool,
}

impl Default for ContextConfig {
    fn default() -> Self {
        ContextConfig {
            selection: false,
            active_space: false,
            report: true,
            nearby: false,
            conventions: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_notes: Option<String>,
}

/// The validated `scarpa.agent/1` spec.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentSpec {
    pub schema: String,
    pub id: String,
    pub name: String,
    pub version: u32,
    pub description: String,
    pub model: ModelConfig,
    pub instructions: String,
    pub tools: ToolConfig,
    pub permissions: Permissions,
    pub context: ContextConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemoryConfig>,
    /// Origin file (not part of the spec JSON; informational).
    #[serde(skip)]
    pub source: Option<String>,
}

/// A plan token: 1..=64 ASCII characters from `[A-Za-z0-9_.#-]`, starting alphanumeric.
pub fn is_token(s: &str) -> bool {
    if s.is_empty() || s.len() > 64 {
        return false;
    }
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '#'))
}

/// Syntactic destructive-command rule. It intentionally errs on the side of refusing auto
/// commits: anything that erases, deletes, accepts, removes, clears, purges, quits or resets is
/// destructive, and the catalog's `requires_confirm` flag is consulted in addition.
pub fn is_destructive_name(name: &str) -> bool {
    if DESTRUCTIVE_COMMANDS.contains(&name) {
        return true;
    }
    const SUFFIXES: &[&str] = &[
        ".erase",
        ".delete",
        ".accept",
        ".remove",
        ".clear",
        ".purge",
        ".quit",
        ".reset",
        ".undo",
        ".redo",
        "erase",
        "accept",
    ];
    SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
}

/// Is `api_key_env` a plausible environment variable NAME (never a literal secret)?
pub fn is_env_var_name(s: &str) -> bool {
    if s.is_empty() || s.len() > 64 {
        return false;
    }
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    s.chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' || c.is_ascii_lowercase())
}

/// Is `s` a safe, relative, workspace-confined **file** path (no absolute prefix, no `..`, no
/// NUL, and not a directory-shaped path such as `"."`, `"./"`, `"notes/"` or `"a/."`)? A leading
/// `"./"` before a real file name (`"./notes.md"`) is allowed.
pub fn is_relative_confined_path(s: &str) -> bool {
    if s.is_empty() || s.len() > 256 || s.contains('\0') || s.contains('\\') {
        return false;
    }
    // Directory-shaped paths that name a directory (or the workspace itself) rather than a file.
    if s == "." || s.ends_with('/') || s.ends_with("/.") {
        return false;
    }
    let path = std::path::Path::new(s);
    if path.is_absolute() {
        return false;
    }
    // Refuse Windows drive-prefixed paths such as `C:foo` and any parent/root component.
    if s.contains(':') {
        return false;
    }
    let mut has_normal = false;
    for c in path.components() {
        match c {
            std::path::Component::Normal(_) => has_normal = true,
            std::path::Component::CurDir => {}
            _ => return false,
        }
    }
    has_normal
}

fn check_keys(obj: &Map<String, Value>, allowed: &[&str], what: &str) -> AgentResult<()> {
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(AgentError::invalid_spec(format!(
                "{what}: unknown key '{key}' (allowed: {})",
                allowed.join(", ")
            )));
        }
    }
    Ok(())
}

fn expect_object<'a>(v: &'a Value, what: &str) -> AgentResult<&'a Map<String, Value>> {
    v.as_object()
        .ok_or_else(|| AgentError::invalid_spec(format!("{what} must be a JSON object")))
}

fn req_str(obj: &Map<String, Value>, key: &str, what: &str) -> AgentResult<String> {
    let v = obj
        .get(key)
        .ok_or_else(|| AgentError::invalid_spec(format!("{what}: missing key '{key}'")))?;
    v.as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| AgentError::invalid_spec(format!("{what}.{key} must be a string")))
}

fn opt_str(obj: &Map<String, Value>, key: &str, what: &str) -> AgentResult<Option<String>> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(AgentError::invalid_spec(format!(
            "{what}.{key} must be a string"
        ))),
    }
}

fn opt_bool(obj: &Map<String, Value>, key: &str, default: bool, what: &str) -> AgentResult<bool> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(AgentError::invalid_spec(format!(
            "{what}.{key} must be a boolean"
        ))),
    }
}

fn opt_u64(
    obj: &Map<String, Value>,
    key: &str,
    default: u64,
    what: &str,
) -> AgentResult<u64> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(n)) => n
            .as_u64()
            .ok_or_else(|| AgentError::invalid_spec(format!("{what}.{key} must be a non-negative integer"))),
        Some(_) => Err(AgentError::invalid_spec(format!(
            "{what}.{key} must be an integer"
        ))),
    }
}

fn string_list(
    obj: &Map<String, Value>,
    key: &str,
    default_empty: bool,
    what: &str,
) -> AgentResult<Option<Vec<String>>> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(if default_empty { Some(Vec::new()) } else { None }),
        Some(Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                let s = item.as_str().ok_or_else(|| {
                    AgentError::invalid_spec(format!("{what}.{key}[{i}] must be a string"))
                })?;
                out.push(s.to_string());
            }
            Ok(Some(out))
        }
        Some(_) => Err(AgentError::invalid_spec(format!(
            "{what}.{key} must be an array of strings"
        ))),
    }
}

impl AgentSpec {
    /// Parse and validate a spec from JSON text (syntax, keys, permissions consistency and
    /// self-escalation checks that do not need the command catalog). Call
    /// [`AgentSpec::validate_against`] with the live catalog before trusting it for a session.
    pub fn parse(json_text: &str, source: Option<&str>) -> AgentResult<AgentSpec> {
        // Strip a UTF-8 BOM if a Windows editor added one.
        let text = json_text.strip_prefix('\u{feff}').unwrap_or(json_text);
        let value: Value = serde_json::from_str(text)
            .map_err(|e| AgentError::invalid_spec(format!("invalid JSON: {e}")))?;
        let mut spec = Self::from_value(&value)?;
        spec.source = source.map(|s| s.to_string());
        Ok(spec)
    }

    /// Validate an already-parsed JSON value strictly.
    pub fn from_value(value: &Value) -> AgentResult<AgentSpec> {
        let root = expect_object(value, "agent spec")?;
        check_keys(
            root,
            &[
                "schema",
                "id",
                "name",
                "version",
                "description",
                "model",
                "instructions",
                "tools",
                "permissions",
                "context",
                "memory",
            ],
            "agent spec",
        )?;

        let schema = req_str(root, "schema", "agent spec")?;
        if schema != AGENT_SCHEMA {
            return Err(AgentError::invalid_spec(format!(
                "agent schema must be {AGENT_SCHEMA:?}, got {schema:?}"
            )));
        }

        let id = req_str(root, "id", "agent spec")?;
        if !is_token(&id) {
            return Err(AgentError::invalid_spec(format!(
                "id must be a token (letters, digits, '_', '-', '.', '#') of at most 64 characters, got {id:?}"
            )));
        }

        let name = req_str(root, "name", "agent spec")?;
        if name.trim().is_empty() || name.len() > 128 || name.chars().any(|c| c.is_control()) {
            return Err(AgentError::invalid_spec(
                "name must be 1..=128 characters with no control characters",
            ));
        }

        let version = match root.get("version") {
            Some(Value::Number(n)) => n
                .as_u64()
                .filter(|v| (1..=u32::MAX as u64).contains(v))
                .ok_or_else(|| AgentError::invalid_spec("version must be a positive integer"))?
                as u32,
            _ => return Err(AgentError::invalid_spec("version must be a positive integer")),
        };

        let description = opt_str(root, "description", "agent spec")?.unwrap_or_default();
        if description.len() > 2048 || description.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
            return Err(AgentError::invalid_spec(
                "description must be at most 2048 characters with no control characters",
            ));
        }

        let instructions = req_str(root, "instructions", "agent spec")?;
        if instructions.trim().is_empty() {
            return Err(AgentError::invalid_spec("instructions must not be empty"));
        }
        if instructions.len() > 65_536 {
            return Err(AgentError::invalid_spec(
                "instructions must be at most 65536 bytes",
            ));
        }
        if instructions.contains('\0') {
            return Err(AgentError::invalid_spec(
                "instructions must not contain NUL characters",
            ));
        }

        let model = parse_model(root.get("model"))?;
        let tools = parse_tools(root.get("tools"))?;
        let permissions = parse_permissions(root.get("permissions"), &tools)?;

        let context = match root.get("context") {
            None | Some(Value::Null) => ContextConfig::default(),
            Some(v) => {
                let obj = expect_object(v, "context")?;
                check_keys(
                    obj,
                    &["selection", "active_space", "report", "nearby", "conventions"],
                    "context",
                )?;
                ContextConfig {
                    selection: opt_bool(obj, "selection", false, "context")?,
                    active_space: opt_bool(obj, "active_space", false, "context")?,
                    report: opt_bool(obj, "report", true, "context")?,
                    nearby: opt_bool(obj, "nearby", false, "context")?,
                    conventions: opt_bool(obj, "conventions", false, "context")?,
                }
            }
        };

        let memory = match root.get("memory") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let obj = expect_object(v, "memory")?;
                check_keys(obj, &["project_notes"], "memory")?;
                let project_notes = opt_str(obj, "project_notes", "memory")?;
                if let Some(p) = &project_notes {
                    if !is_relative_confined_path(p) {
                        return Err(AgentError::invalid_spec(
                            "memory.project_notes must be a relative path inside the workspace (no '..', no drive or leading slash)",
                        ));
                    }
                }
                Some(MemoryConfig { project_notes })
            }
        };

        // Cross-section consistency (self-escalation / nonsense combinations).
        if permissions.preview && !permissions.read {
            return Err(AgentError::invalid_spec(
                "permissions.preview requires permissions.read",
            ));
        }
        if permissions.commit != CommitMode::Never && !permissions.preview {
            return Err(AgentError::invalid_spec(
                "commit 'confirm' or 'auto' requires permissions.preview (commits are previewed first)",
            ));
        }
        if !permissions.read {
            for q in &tools.queries {
                if q != "commands" {
                    return Err(AgentError::invalid_spec(format!(
                        "tools.queries '{q}' reads the plan/workspace and requires permissions.read"
                    )));
                }
            }
            if !tools.sensors.is_empty() {
                return Err(AgentError::invalid_spec(
                    "tools.sensors reads workspace files and requires permissions.read",
                ));
            }
        }
        if tools.code_mode && !permissions.read {
            return Err(AgentError::invalid_spec(
                "tools.code_mode requires permissions.read (scripts read catalog/plan/report)",
            ));
        }

        Ok(AgentSpec {
            schema,
            id,
            name,
            version,
            description,
            model,
            instructions,
            tools,
            permissions,
            context,
            memory,
            source: None,
        })
    }

    /// Validate against the live command catalog: every command pattern matches at least one
    /// envelope-executable command, and every auto-commit allowlist entry is an exact, existing,
    /// non-destructive command covered by `tools.commands`.
    pub fn validate_against(&self, catalog: &CommandCatalog) -> AgentResult<()> {
        for pattern in &self.tools.commands {
            validate_pattern(pattern).map_err(|e| AgentError::invalid_spec(format!("tools.commands: {e}")))?;
            let matched = catalog
                .commands
                .iter()
                .filter(|c| c.envelope_executable() && crate::glob::pattern_matches(pattern, &c.name))
                .count();
            if matched == 0 {
                return Err(AgentError::invalid_spec(format!(
                    "tools.commands pattern '{pattern}' matches no command executable through the command envelope"
                )));
            }
        }
        let tool_patterns = &self.tools.commands;
        for allowed in &self.permissions.commit_command_allow {
            if allowed.contains('*') {
                return Err(AgentError::invalid_spec(format!(
                    "permissions.commit_command_allow must list exact command names, not a pattern: '{allowed}'"
                )));
            }
            let cmd = catalog.find(allowed).ok_or_else(|| {
                AgentError::invalid_spec(format!(
                    "permissions.commit_command_allow names unknown command '{allowed}'"
                ))
            })?;
            if !cmd.envelope_executable() {
                return Err(AgentError::invalid_spec(format!(
                    "permissions.commit_command_allow names '{allowed}', which is not executable through the command envelope"
                )));
            }
            if cmd.is_destructive() || is_destructive_name(allowed) {
                return Err(AgentError::invalid_spec(format!(
                    "permissions.commit_command_allow names destructive command '{allowed}', which can never be auto-committed"
                )));
            }
            if !any_pattern_matches(tool_patterns, allowed) {
                return Err(AgentError::invalid_spec(format!(
                    "permissions.commit_command_allow names '{allowed}' but tools.commands does not allow it (self-escalation refused)"
                )));
            }
        }
        Ok(())
    }

    /// Parse and validate against a catalog in one step.
    pub fn parse_with_catalog(json_text: &str, source: Option<&str>, catalog: &CommandCatalog) -> AgentResult<AgentSpec> {
        let spec = Self::parse(json_text, source)?;
        spec.validate_against(catalog)?;
        Ok(spec)
    }

    /// Pretty JSON of the validated spec (without the origin path).
    pub fn to_pretty_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }
}

fn parse_model(v: Option<&Value>) -> AgentResult<ModelConfig> {
    let v = v.ok_or_else(|| AgentError::invalid_spec("agent spec: missing key 'model'"))?;
    let obj = expect_object(v, "model")?;
    check_keys(
        obj,
        &[
            "provider",
            "model",
            "base_url",
            "api_key_env",
            "temperature",
            "max_output_tokens",
        ],
        "model",
    )?;
    let provider_str = req_str(obj, "provider", "model")?;
    let provider = match provider_str.as_str() {
        "mock" => ProviderKind::Mock,
        "openai-compatible" => ProviderKind::OpenAiCompatible,
        other => {
            return Err(AgentError::invalid_spec(format!(
                "model.provider must be 'mock' or 'openai-compatible', got {other:?}"
            )))
        }
    };
    let model = req_str(obj, "model", "model")?;
    if model.trim().is_empty() || model.len() > 128 || model.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AgentError::invalid_spec(
            "model.model must be 1..=128 non-whitespace characters",
        ));
    }
    // For the mock provider a `.json` model name is treated as a workspace-relative scenario
    // file by the CLI, so it must stay confined to the workspace: no `..`, drive prefix, or
    // backslash path tricks.
    if provider == ProviderKind::Mock && model.ends_with(".json") && !is_relative_confined_path(&model) {
        return Err(AgentError::invalid_spec(
            "model.model names a mock scenario file and must be a workspace-relative path with no '..', drive prefix or backslash",
        ));
    }
    let base_url = opt_str(obj, "base_url", "model")?;
    if let Some(url) = &base_url {
        validate_base_url(url)?;
    }
    let api_key_env = opt_str(obj, "api_key_env", "model")?;
    if let Some(env_name) = &api_key_env {
        if !is_env_var_name(env_name) {
            return Err(AgentError::invalid_spec(format!(
                "model.api_key_env must name an environment variable (letters, digits, '_'), never a literal secret: {env_name:?}"
            )));
        }
    }
    if provider == ProviderKind::OpenAiCompatible {
        if base_url.is_none() {
            return Err(AgentError::invalid_spec(
                "model.base_url is required for provider 'openai-compatible'",
            ));
        }
        if api_key_env.is_none() {
            return Err(AgentError::invalid_spec(
                "model.api_key_env is required for provider 'openai-compatible' (it names the env var holding the key)",
            ));
        }
    }
    let temperature = match obj.get("temperature") {
        None | Some(Value::Null) => None,
        Some(Value::Number(n)) => {
            let t = n
                .as_f64()
                .ok_or_else(|| AgentError::invalid_spec("model.temperature must be a number"))?;
            if !t.is_finite() || !(0.0..=2.0).contains(&t) {
                return Err(AgentError::invalid_spec(
                    "model.temperature must be between 0.0 and 2.0",
                ));
            }
            Some(t)
        }
        Some(_) => {
            return Err(AgentError::invalid_spec(
                "model.temperature must be a number",
            ))
        }
    };
    let max_output_tokens = opt_u64(obj, "max_output_tokens", 4096, "model")?;
    if !(1..=131_072).contains(&max_output_tokens) {
        return Err(AgentError::invalid_spec(
            "model.max_output_tokens must be between 1 and 131072",
        ));
    }
    Ok(ModelConfig {
        provider,
        model,
        base_url,
        api_key_env,
        temperature,
        max_output_tokens: max_output_tokens as u32,
    })
}

fn validate_base_url(url: &str) -> AgentResult<()> {
    if url.len() > 512 || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AgentError::invalid_spec(
            "model.base_url must be a single URL without whitespace",
        ));
    }
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| AgentError::invalid_spec("model.base_url must start with http:// or https://"))?;
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(AgentError::invalid_spec(
            "model.base_url must name a host without embedded credentials",
        ));
    }
    if rest.contains('?') || rest.contains('#') {
        return Err(AgentError::invalid_spec(
            "model.base_url must not contain a query string or fragment",
        ));
    }
    Ok(())
}

fn parse_tools(v: Option<&Value>) -> AgentResult<ToolConfig> {
    let v = v.ok_or_else(|| AgentError::invalid_spec("agent spec: missing key 'tools'"))?;
    let obj = expect_object(v, "tools")?;
    check_keys(obj, &["commands", "queries", "sensors", "code_mode"], "tools")?;
    let commands = string_list(obj, "commands", false, "tools")?
        .ok_or_else(|| AgentError::invalid_spec("tools: missing key 'commands' (may be [])"))?;
    if commands.len() > 128 {
        return Err(AgentError::invalid_spec(
            "tools.commands may list at most 128 patterns",
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for pattern in &commands {
        validate_pattern(pattern).map_err(|e| AgentError::invalid_spec(format!("tools.commands: {e}")))?;
        if !seen.insert(pattern.clone()) {
            return Err(AgentError::invalid_spec(format!(
                "tools.commands lists '{pattern}' more than once"
            )));
        }
    }
    let queries = string_list(obj, "queries", true, "tools")?.unwrap_or_default();
    let mut qseen = std::collections::BTreeSet::new();
    for q in &queries {
        if !KNOWN_QUERIES.contains(&q.as_str()) {
            return Err(AgentError::invalid_spec(format!(
                "tools.queries names unknown query '{q}' (known: {})",
                KNOWN_QUERIES.join(", ")
            )));
        }
        if !qseen.insert(q.clone()) {
            return Err(AgentError::invalid_spec(format!(
                "tools.queries lists '{q}' more than once"
            )));
        }
    }
    let sensors = string_list(obj, "sensors", true, "tools")?.unwrap_or_default();
    let mut sseen = std::collections::BTreeSet::new();
    for s in &sensors {
        if !KNOWN_SENSORS.contains(&s.as_str()) {
            return Err(AgentError::invalid_spec(format!(
                "tools.sensors names unknown sensor '{s}' (known: {})",
                KNOWN_SENSORS.join(", ")
            )));
        }
        if !sseen.insert(s.clone()) {
            return Err(AgentError::invalid_spec(format!(
                "tools.sensors lists '{s}' more than once"
            )));
        }
    }
    let code_mode = opt_bool(obj, "code_mode", false, "tools")?;
    Ok(ToolConfig {
        commands,
        queries,
        sensors,
        code_mode,
    })
}

fn parse_permissions(v: Option<&Value>, tools: &ToolConfig) -> AgentResult<Permissions> {
    let v = v.ok_or_else(|| AgentError::invalid_spec("agent spec: missing key 'permissions'"))?;
    let obj = expect_object(v, "permissions")?;
    check_keys(
        obj,
        &[
            "read",
            "preview",
            "commit",
            "commit_command_allow",
            "max_commands_per_run",
            "max_script_ops",
            "timeout_ms",
            "max_tool_calls",
            "max_tokens_per_run",
        ],
        "permissions",
    )?;
    let read = opt_bool(obj, "read", false, "permissions")?;
    let preview = opt_bool(obj, "preview", false, "permissions")?;
    let commit_str = req_str(obj, "commit", "permissions")?;
    let commit = CommitMode::parse(&commit_str).ok_or_else(|| {
        AgentError::invalid_spec(format!(
            "permissions.commit must be 'never', 'confirm' or 'auto', got {commit_str:?}"
        ))
    })?;
    let allow_raw = string_list(obj, "commit_command_allow", true, "permissions")?.unwrap_or_default();
    if allow_raw.len() > 128 {
        return Err(AgentError::invalid_spec(
            "permissions.commit_command_allow may list at most 128 commands",
        ));
    }
    let mut allow = Vec::with_capacity(allow_raw.len());
    let mut seen = std::collections::BTreeSet::new();
    for name in &allow_raw {
        if name.contains('*') || validate_pattern(name).is_err() {
            return Err(AgentError::invalid_spec(format!(
                "permissions.commit_command_allow must list exact command names, got {name:?}"
            )));
        }
        if !seen.insert(name.clone()) {
            return Err(AgentError::invalid_spec(format!(
                "permissions.commit_command_allow lists '{name}' more than once"
            )));
        }
        if is_destructive_name(name) {
            return Err(AgentError::invalid_spec(format!(
                "permissions.commit_command_allow names destructive command '{name}', which can never be auto-committed"
            )));
        }
        if !any_pattern_matches(&tools.commands, name) {
            return Err(AgentError::invalid_spec(format!(
                "permissions.commit_command_allow names '{name}' but tools.commands does not allow it (self-escalation refused)"
            )));
        }
        allow.push(name.clone());
    }
    match commit {
        CommitMode::Auto => {
            if allow.is_empty() {
                return Err(AgentError::invalid_spec(
                    "permissions.commit 'auto' requires a non-empty commit_command_allow list of exact commands",
                ));
            }
        }
        CommitMode::Never | CommitMode::Confirm => {
            if !allow.is_empty() {
                return Err(AgentError::invalid_spec(format!(
                    "permissions.commit_command_allow is only valid with commit 'auto' (commit is '{}')",
                    commit.as_str()
                )));
            }
        }
    }
    let max_commands_per_run = opt_u64(obj, "max_commands_per_run", 500, "permissions")?;
    if !(1..=10_000).contains(&max_commands_per_run) {
        return Err(AgentError::invalid_spec(
            "permissions.max_commands_per_run must be between 1 and 10000",
        ));
    }
    let max_script_ops = opt_u64(obj, "max_script_ops", 200_000, "permissions")?;
    if !(1..=10_000_000).contains(&max_script_ops) {
        return Err(AgentError::invalid_spec(
            "permissions.max_script_ops must be between 1 and 10000000",
        ));
    }
    let timeout_ms = opt_u64(obj, "timeout_ms", 60_000, "permissions")?;
    if !(100..=3_600_000).contains(&timeout_ms) {
        return Err(AgentError::invalid_spec(
            "permissions.timeout_ms must be between 100 and 3600000",
        ));
    }
    let max_tool_calls = opt_u64(obj, "max_tool_calls", 64, "permissions")?;
    if !(1..=10_000).contains(&max_tool_calls) {
        return Err(AgentError::invalid_spec(
            "permissions.max_tool_calls must be between 1 and 10000",
        ));
    }
    let max_tokens_per_run = opt_u64(obj, "max_tokens_per_run", 200_000, "permissions")?;
    if !(1..=100_000_000).contains(&max_tokens_per_run) {
        return Err(AgentError::invalid_spec(
            "permissions.max_tokens_per_run must be between 1 and 100000000",
        ));
    }
    Ok(Permissions {
        read,
        preview,
        commit,
        commit_command_allow: allow,
        max_commands_per_run: max_commands_per_run as usize,
        max_script_ops,
        timeout_ms,
        max_tool_calls: max_tool_calls as usize,
        max_tokens_per_run,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn base_spec() -> Value {
        json!({
            "schema": "scarpa.agent/1",
            "id": "test-agent",
            "name": "Test Agent",
            "version": 1,
            "description": "A test agent.",
            "model": { "provider": "mock", "model": "scripted" },
            "instructions": "You are a test agent.",
            "tools": { "commands": ["drawing.*", "layer.set"], "queries": ["report", "commands"], "sensors": ["dxf"], "code_mode": true },
            "permissions": { "read": true, "preview": true, "commit": "confirm", "max_commands_per_run": 100, "max_script_ops": 10000, "timeout_ms": 5000 },
            "context": { "selection": true, "active_space": true, "report": true, "nearby": false, "conventions": true }
        })
    }

    fn parse(v: &Value) -> AgentResult<AgentSpec> {
        AgentSpec::from_value(v)
    }

    #[test]
    fn valid_spec_parses() {
        let spec = parse(&base_spec()).expect("valid");
        assert_eq!(spec.schema, AGENT_SCHEMA);
        assert_eq!(spec.id, "test-agent");
        assert_eq!(spec.permissions.commit, CommitMode::Confirm);
        assert!(spec.tools.code_mode);
        assert!(spec.permissions.commit_command_allow.is_empty());
        assert_eq!(spec.permissions.max_tool_calls, 64);
    }

    #[test]
    fn unknown_keys_refused_at_every_level() {
        let mut v = base_spec();
        v.as_object_mut().unwrap().insert("extra".into(), json!(1));
        assert!(parse(&v).unwrap_err().to_string().contains("unknown key 'extra'"));

        let mut v = base_spec();
        v["model"].as_object_mut().unwrap().insert("api_key".into(), json!("sk-123"));
        let err = parse(&v).unwrap_err().to_string();
        assert!(err.contains("model: unknown key 'api_key'"), "{err}");

        let mut v = base_spec();
        v["tools"].as_object_mut().unwrap().insert("shell".into(), json!(true));
        assert!(parse(&v).unwrap_err().to_string().contains("tools: unknown key 'shell'"));

        let mut v = base_spec();
        v["permissions"].as_object_mut().unwrap().insert("sudo".into(), json!(true));
        assert!(parse(&v).unwrap_err().to_string().contains("permissions: unknown key 'sudo'"));

        let mut v = base_spec();
        v["context"].as_object_mut().unwrap().insert("pixels".into(), json!(true));
        assert!(parse(&v).unwrap_err().to_string().contains("context: unknown key 'pixels'"));

        let mut v = base_spec();
        v["memory"] = json!({"project_notes": "notes.md", "extra": 1});
        assert!(parse(&v).unwrap_err().to_string().contains("memory: unknown key 'extra'"));
    }

    #[test]
    fn schema_and_ids_are_strict() {
        let mut v = base_spec();
        v["schema"] = json!("scarpa.agent/2");
        assert!(parse(&v).unwrap_err().to_string().contains("agent schema must be"));

        for bad in ["", "has space", "bad/slash", "a:b", "-leading", &"a".repeat(65)] {
            let mut v = base_spec();
            v["id"] = json!(bad);
            assert!(parse(&v).is_err(), "id {bad:?} should be refused");
        }
        let mut v = base_spec();
        v["id"] = json!("paper-reader.v2");
        assert!(parse(&v).is_ok());

        let mut v = base_spec();
        v["version"] = json!(0);
        assert!(parse(&v).is_err());
    }

    #[test]
    fn model_config_validation() {
        let mut v = base_spec();
        v["model"] = json!({"provider": "openai-compatible", "model": "gpt-x"});
        assert!(parse(&v).unwrap_err().to_string().contains("base_url is required"));

        let mut v = base_spec();
        v["model"] = json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://api.example.com/v1", "api_key_env": "sk-literal-secret"});
        assert!(parse(&v).unwrap_err().to_string().contains("api_key_env"));

        let mut v = base_spec();
        v["model"] = json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "ftp://example.com", "api_key_env": "KEY"});
        assert!(parse(&v).unwrap_err().to_string().contains("http://"));

        let mut v = base_spec();
        v["model"] = json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://api.example.com/v1", "api_key_env": "SCARPA_LLM_API_KEY", "temperature": 3.0});
        assert!(parse(&v).unwrap_err().to_string().contains("temperature"));

        let mut v = base_spec();
        v["model"] = json!({"provider": "bogus", "model": "m"});
        assert!(parse(&v).is_err());

        let mut v = base_spec();
        v["model"] = json!({"provider": "openai-compatible", "model": "gpt-x", "base_url": "https://api.example.com/v1", "api_key_env": "SCARPA_LLM_API_KEY", "max_output_tokens": 4096});
        assert!(parse(&v).is_ok());
    }

    #[test]
    fn tool_lists_are_validated() {
        let mut v = base_spec();
        v["tools"]["commands"] = json!(["drawing.*.create"]);
        assert!(parse(&v).is_err());

        let mut v = base_spec();
        v["tools"]["queries"] = json!(["report", "shell"]);
        assert!(parse(&v).unwrap_err().to_string().contains("unknown query 'shell'"));

        let mut v = base_spec();
        v["tools"]["sensors"] = json!(["camera"]);
        assert!(parse(&v).unwrap_err().to_string().contains("unknown sensor 'camera'"));

        let mut v = base_spec();
        v["tools"]["commands"] = json!(["drawing.*", "drawing.*"]);
        assert!(parse(&v).unwrap_err().to_string().contains("more than once"));
    }

    #[test]
    fn permission_consistency_is_enforced() {
        let mut v = base_spec();
        v["permissions"]["preview"] = json!(false);
        // commit confirm without preview
        assert!(parse(&v).unwrap_err().to_string().contains("requires permissions.preview"));

        let mut v = base_spec();
        v["permissions"]["read"] = json!(false);
        v["permissions"]["preview"] = json!(false);
        v["permissions"]["commit"] = json!("never");
        v["tools"]["code_mode"] = json!(false);
        v["tools"]["queries"] = json!(["commands"]);
        v["tools"]["sensors"] = json!([]);
        v["tools"]["commands"] = json!([]);
        assert!(parse(&v).is_ok());
        // report needs read
        let mut v2 = v.clone();
        v2["tools"]["queries"] = json!(["report"]);
        assert!(parse(&v2).unwrap_err().to_string().contains("permissions.read"));
        // code mode needs read
        let mut v3 = v.clone();
        v3["tools"]["code_mode"] = json!(true);
        assert!(parse(&v3).unwrap_err().to_string().contains("permissions.read"));
        // sensors need read
        let mut v4 = v.clone();
        v4["tools"]["sensors"] = json!(["dxf"]);
        assert!(parse(&v4).unwrap_err().to_string().contains("permissions.read"));
    }

    #[test]
    fn auto_commit_is_scoped_and_refuses_self_escalation() {
        // auto without allowlist
        let mut v = base_spec();
        v["permissions"]["commit"] = json!("auto");
        assert!(parse(&v).unwrap_err().to_string().contains("non-empty commit_command_allow"));

        // wildcard allowlist
        let mut v = base_spec();
        v["permissions"]["commit"] = json!("auto");
        v["permissions"]["commit_command_allow"] = json!(["drawing.*"]);
        assert!(parse(&v).unwrap_err().to_string().contains("exact command names"));

        // destructive allowlist entries
        for bad in ["drawing.erase", "drawing.accept", "sheet.viewport.delete", "drawing.clear", "app.quit"] {
            let mut v = base_spec();
            v["permissions"]["commit"] = json!("auto");
            v["permissions"]["commit_command_allow"] = json!([bad]);
            v["tools"]["commands"] = json!(["*"]);
            assert!(parse(&v).is_err(), "destructive command {bad} must be refused");
        }

        // allowlist entry outside tools.commands
        let mut v = base_spec();
        v["permissions"]["commit"] = json!("auto");
        v["permissions"]["commit_command_allow"] = json!(["layer.create"]);
        let err = parse(&v).unwrap_err().to_string();
        assert!(err.contains("self-escalation"), "{err}");

        // allowlist with non-auto policy
        let mut v = base_spec();
        v["permissions"]["commit"] = json!("never");
        v["permissions"]["commit_command_allow"] = json!(["drawing.line.create"]);
        assert!(parse(&v).unwrap_err().to_string().contains("only valid with commit 'auto'"));

        // a sound auto spec
        let mut v = base_spec();
        v["permissions"]["commit"] = json!("auto");
        v["permissions"]["commit_command_allow"] = json!(["drawing.line.create", "drawing.polyline.create"]);
        let spec = parse(&v).expect("valid auto spec");
        assert!(spec.permissions.auto_allows("drawing.line.create"));
        assert!(!spec.permissions.auto_allows("drawing.erase"));
        assert!(!spec.permissions.auto_allows("layer.set"));
    }

    #[test]
    fn budgets_and_memory_paths_are_bounded() {
        let mut v = base_spec();
        v["permissions"]["max_commands_per_run"] = json!(0);
        assert!(parse(&v).is_err());
        let mut v = base_spec();
        v["permissions"]["timeout_ms"] = json!(10);
        assert!(parse(&v).is_err());
        let mut v = base_spec();
        v["permissions"]["max_tool_calls"] = json!(100_000);
        assert!(parse(&v).is_err());

        for bad in [
            "../escape.md", "/abs.md", "C:\\x.md", "a/../../b.md", "", ".", "./", "..", "notes/",
            "notes/.", "a/b/.", "./.",
        ] {
            let mut v = base_spec();
            v["memory"] = json!({ "project_notes": bad });
            assert!(parse(&v).is_err(), "memory path {bad:?} should be refused");
            assert!(!is_relative_confined_path(bad), "{bad:?}");
        }
        for ok in ["agent-memory.md", "./notes.md", "notes/a.md", "notes/./a.md"] {
            let mut v = base_spec();
            v["memory"] = json!({ "project_notes": ok });
            assert!(parse(&v).is_ok(), "memory path {ok:?} should be accepted");
            assert!(is_relative_confined_path(ok), "{ok:?}");
        }
    }

    #[test]
    fn mock_scenario_model_path_is_confined_to_the_workspace() {
        for bad in [
            "../x.json",
            "a/../x.json",
            "..\\x.json",
            "C:x.json",
            "/abs.json",
            "\\\\server\\share\\x.json",
        ] {
            let mut v = base_spec();
            v["model"] = json!({ "provider": "mock", "model": bad });
            let err = parse(&v).unwrap_err();
            assert!(err.message.contains("model.model"), "path {bad:?} should be refused: {err}");
        }
        for ok in ["scenario.json", "scenarios/demo.json", "my-scenario.v2.json"] {
            let mut v = base_spec();
            v["model"] = json!({ "provider": "mock", "model": ok });
            assert!(parse(&v).is_ok(), "path {ok:?} should be accepted");
        }
        // Non-mock model names are identifiers, never workspace file paths.
        let mut v = base_spec();
        v["model"] = json!({ "provider": "openai-compatible", "model": "vendor/model.json", "base_url": "https://api.example.com/v1", "api_key_env": "KEY" });
        assert!(parse(&v).is_ok());
    }

    #[test]
    fn token_and_env_helpers() {
        assert!(is_token("drafter"));
        assert!(is_token("e12"));
        assert!(is_token("paper-reader.v2"));
        assert!(!is_token(""));
        assert!(!is_token("a b"));
        assert!(!is_token("agent:drafter"));
        assert!(is_env_var_name("SCARPA_LLM_API_KEY"));
        assert!(!is_env_var_name("sk-abc123"));
        assert!(!is_env_var_name("1KEY"));
    }
}
