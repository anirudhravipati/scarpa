//! Agent registry: built-in specs (`loop/agent/agents/*.json`), `--agents-dir` /
//! `$SCARPA_AGENTS_DIR` directories and `<workspace>/agents/*.json`. Every file is validated
//! strictly against the live command catalog; duplicate ids are refused.

use crate::catalog::CommandCatalog;
use crate::error::{codes, AgentError, AgentResult};
use crate::spec::{is_token, AgentSpec};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// One directory searched for agent specs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentDir {
    pub path: PathBuf,
    /// A required directory that does not exist is an error (explicit `--agents-dir` / env).
    pub required: bool,
}

impl AgentDir {
    pub fn required(path: impl Into<PathBuf>) -> AgentDir {
        AgentDir {
            path: path.into(),
            required: true,
        }
    }

    pub fn optional(path: impl Into<PathBuf>) -> AgentDir {
        AgentDir {
            path: path.into(),
            required: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RegistryOptions {
    /// Built-in agents directory; `None` discovers `loop/agent/agents`.
    pub builtin_dir: Option<PathBuf>,
    pub include_builtin: bool,
    pub user_dirs: Vec<AgentDir>,
}

impl Default for RegistryOptions {
    fn default() -> Self {
        RegistryOptions {
            builtin_dir: None,
            include_builtin: true,
            user_dirs: Vec::new(),
        }
    }
}

/// Discover the built-in agents directory (`loop/agent/agents`).
pub fn discover_builtin_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("SCARPA_BUILTIN_AGENTS_DIR") {
        if !p.trim().is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let direct = manifest.join("agents");
    if direct.is_dir() {
        return Some(direct);
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut anc = exe.parent();
        while let Some(d) = anc {
            let cand = d.join("loop").join("agent").join("agents");
            if cand.is_dir() {
                return Some(cand);
            }
            anc = d.parent();
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut anc = Some(cwd.as_path());
        while let Some(d) = anc {
            let cand = d.join("loop").join("agent").join("agents");
            if cand.is_dir() {
                return Some(cand);
            }
            anc = d.parent();
        }
    }
    None
}

/// Validated agents in load order.
#[derive(Debug, Clone)]
pub struct AgentRegistry {
    specs: Vec<AgentSpec>,
}

impl AgentRegistry {
    /// Load built-in and user specs, validating each against `catalog`. Duplicate ids are
    /// refused even between a built-in and a user spec (no silent override).
    pub fn load(opts: &RegistryOptions, catalog: &CommandCatalog) -> AgentResult<AgentRegistry> {
        let mut dirs: Vec<(PathBuf, &'static str, bool)> = Vec::new();
        if opts.include_builtin {
            let dir = match &opts.builtin_dir {
                Some(d) => d.clone(),
                None => discover_builtin_dir().ok_or_else(|| {
                    AgentError::new(
                        codes::IO,
                        "cannot find the built-in agents directory (loop/agent/agents); set SCARPA_BUILTIN_AGENTS_DIR",
                    )
                })?,
            };
            dirs.push((dir, "builtin", true));
        }
        for d in &opts.user_dirs {
            dirs.push((d.path.clone(), "user", d.required));
        }

        let mut specs: Vec<AgentSpec> = Vec::new();
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for (dir, kind, required) in dirs {
            if !dir.exists() {
                if required {
                    return Err(AgentError::new(
                        codes::IO,
                        format!("{kind} agents directory '{}' does not exist", dir.display()),
                    ));
                }
                continue;
            }
            if !dir.is_dir() {
                return Err(AgentError::new(
                    codes::IO,
                    format!("{kind} agents path '{}' is not a directory", dir.display()),
                ));
            }
            let mut files: Vec<PathBuf> = Vec::new();
            let entries = fs::read_dir(&dir).map_err(|e| {
                AgentError::new(
                    codes::IO,
                    format!("cannot read agents directory '{}': {e}", dir.display()),
                )
            })?;
            for entry in entries {
                let entry = entry.map_err(|e| {
                    AgentError::new(
                        codes::IO,
                        format!("cannot read entry in '{}': {e}", dir.display()),
                    )
                })?;
                let path = entry.path();
                if path.is_file()
                    && path
                        .extension()
                        .map(|e| e.eq_ignore_ascii_case("json"))
                        .unwrap_or(false)
                {
                    files.push(path);
                }
            }
            files.sort();
            if kind == "builtin" && files.is_empty() {
                return Err(AgentError::new(
                    codes::IO,
                    format!("built-in agents directory '{}' contains no *.json specs", dir.display()),
                ));
            }
            for path in files {
                let text = fs::read_to_string(&path).map_err(|e| {
                    AgentError::new(
                        codes::IO,
                        format!("cannot read agent spec '{}': {e}", path.display()),
                    )
                })?;
                let source = path.display().to_string();
                let spec = AgentSpec::parse_with_catalog(&text, Some(&source), catalog).map_err(|e| {
                    AgentError::new(e.code.as_str(), format!("{}: {}", path.display(), e.message))
                })?;
                if let Some(previous) = seen.get(&spec.id) {
                    return Err(AgentError::new(
                        codes::DUPLICATE_AGENT,
                        format!(
                            "duplicate agent id '{}' in '{}' (already defined in '{}'); ids are unique across built-in and user specs",
                            spec.id, source, previous
                        ),
                    ));
                }
                seen.insert(spec.id.clone(), source);
                specs.push(spec);
            }
        }
        Ok(AgentRegistry { specs })
    }

    pub fn list(&self) -> &[AgentSpec] {
        &self.specs
    }

    pub fn get(&self, id: &str) -> Option<&AgentSpec> {
        self.specs.iter().find(|s| s.id == id)
    }

    pub fn require(&self, id: &str) -> AgentResult<&AgentSpec> {
        self.get(id).ok_or_else(|| {
            let known: Vec<&str> = self.specs.iter().map(|s| s.id.as_str()).collect();
            AgentError::new(
                codes::UNKNOWN_AGENT,
                format!(
                    "unknown agent '{id}' (available: {}); use `scarpa-agent list` or add a spec file",
                    if known.is_empty() { "none".to_string() } else { known.join(", ") }
                ),
            )
        })
    }

    /// Deterministic table for `scarpa-agent list`.
    pub fn list_text(&self) -> String {
        let mut out = String::new();
        out.push_str("ID\tNAME\tVERSION\tPROVIDER\tCOMMIT\tCODE\tSOURCE\n");
        for s in &self.specs {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                s.id,
                s.name,
                s.version,
                s.model.provider.as_str(),
                s.permissions.commit.as_str(),
                if s.tools.code_mode { "yes" } else { "no" },
                s.source.as_deref().unwrap_or("-")
            ));
        }
        out
    }

    pub fn list_json(&self) -> serde_json::Value {
        serde_json::json!(self
            .specs
            .iter()
            .map(|s| serde_json::json!({
                "id": s.id,
                "name": s.name,
                "version": s.version,
                "description": s.description,
                "provider": s.model.provider.as_str(),
                "commit": s.permissions.commit.as_str(),
                "code_mode": s.tools.code_mode,
                "source": s.source,
            }))
            .collect::<Vec<_>>())
    }

    /// Human `scarpa-agent show ID` text: one-line header, source and pretty spec JSON.
    pub fn show_text(&self, id: &str) -> AgentResult<String> {
        let spec = self.require(id)?;
        let mut out = String::new();
        out.push_str(&format!("agent {} — {} (v{})\n", spec.id, spec.name, spec.version));
        out.push_str(&format!("source: {}\n", spec.source.as_deref().unwrap_or("-")));
        if !spec.description.is_empty() {
            out.push_str(&format!("description: {}\n", spec.description));
        }
        out.push_str(&format!(
            "commit: {}  allow: [{}]\n",
            spec.permissions.commit.as_str(),
            spec.permissions.commit_command_allow.join(", ")
        ));
        out.push_str(&format!(
            "tools: commands=[{}] queries=[{}] sensors=[{}] code_mode={}\n",
            spec.tools.commands.join(", "),
            spec.tools.queries.join(", "),
            spec.tools.sensors.join(", "),
            spec.tools.code_mode
        ));
        out.push_str(&format!(
            "model: {} / {}\n",
            spec.model.provider.as_str(),
            spec.model.model
        ));
        out.push_str(&spec.to_pretty_json());
        out.push('\n');
        Ok(out)
    }
}

/// Helper used by the CLI to build options: built-ins, explicit `--agents-dir` dirs, env
/// `$SCARPA_AGENTS_DIR` (all required) and `<workspace>/agents` (optional).
pub fn workspace_registry_options(workspace: &Path, explicit_dirs: &[PathBuf]) -> RegistryOptions {
    let mut user_dirs: Vec<AgentDir> = Vec::new();
    for d in explicit_dirs {
        user_dirs.push(AgentDir::required(d.clone()));
    }
    if let Ok(env_dir) = std::env::var("SCARPA_AGENTS_DIR") {
        if !env_dir.trim().is_empty() {
            user_dirs.push(AgentDir::required(PathBuf::from(env_dir)));
        }
    }
    user_dirs.push(AgentDir::optional(workspace.join("agents")));
    RegistryOptions {
        builtin_dir: None,
        include_builtin: true,
        user_dirs,
    }
}

/// Validate a standalone agent id argument (for error messages before registry lookup).
pub fn validate_agent_id_arg(id: &str) -> AgentResult<()> {
    if is_token(id) {
        Ok(())
    } else {
        Err(AgentError::new(
            codes::INVALID_ARGS,
            format!("agent id must be a token, got {id:?}"),
        ))
    }
}
