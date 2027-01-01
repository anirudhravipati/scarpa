//! The command catalog read from `scarpa-loop commands --json`.
//!
//! The agent's command tools are generated from this catalog, never from hand-written prose.
//! Commands whose name contains a dot (`namespace.name`) are executable through the
//! `scarpa.command/1` envelope; bare names (`report`, `export-json`, `exec-batch`, ...) are the
//! CLI-only file-level verbs and are exposed as query tools or not at all.

use crate::error::{codes, AgentError, AgentResult};
use crate::spec::is_destructive_name;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArgInfo {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandInfo {
    pub name: String,
    pub version: u32,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub args: Vec<ArgInfo>,
    #[serde(default)]
    pub mutates: String,
    #[serde(default)]
    pub undoable: bool,
    #[serde(default)]
    pub requires_confirm: bool,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// True for commands that would write/change the document or workspace.
    #[serde(default)]
    pub needs_commit: bool,
}

impl CommandInfo {
    /// Executable through `scarpa.command/1` / `exec-batch` (not a CLI-only file verb).
    pub fn envelope_executable(&self) -> bool {
        self.name.contains('.')
    }

    /// Destructive or confirmation-requiring by catalog flag or by name rule.
    pub fn is_destructive(&self) -> bool {
        self.requires_confirm || is_destructive_name(&self.name)
    }

    /// A preview is required before commit for mutating commands.
    pub fn mutates_document(&self) -> bool {
        self.mutates == "document"
    }

    /// Tool name for the model: command names use dots that OpenAI tool names forbid.
    pub fn tool_name(&self) -> String {
        self.name.replace('.', "_")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandCatalog {
    pub commands: Vec<CommandInfo>,
}

impl CommandCatalog {
    pub fn from_json_value(value: &Value) -> AgentResult<CommandCatalog> {
        let arr = value.as_array().ok_or_else(|| {
            AgentError::new(codes::LOOP_FAILED, "command catalog is not a JSON array")
        })?;
        let mut commands = Vec::with_capacity(arr.len());
        for (i, item) in arr.iter().enumerate() {
            let info: CommandInfo = serde_json::from_value(item.clone()).map_err(|e| {
                AgentError::new(
                    codes::LOOP_FAILED,
                    format!("command catalog entry {i} is malformed: {e}"),
                )
            })?;
            if info.name.is_empty() {
                return Err(AgentError::new(
                    codes::LOOP_FAILED,
                    format!("command catalog entry {i} has an empty name"),
                ));
            }
            commands.push(info);
        }
        Ok(CommandCatalog { commands })
    }

    pub fn from_json_str(text: &str) -> AgentResult<CommandCatalog> {
        let value: Value = serde_json::from_str(text).map_err(|e| {
            AgentError::new(codes::LOOP_FAILED, format!("invalid command catalog JSON: {e}"))
        })?;
        Self::from_json_value(&value)
    }

    /// Run `<loop_exe> commands --json` and parse the catalog.
    pub fn load_from_exe(loop_exe: &Path) -> AgentResult<CommandCatalog> {
        let out = Command::new(loop_exe)
            .arg("commands")
            .arg("--json")
            .output()
            .map_err(|e| {
                AgentError::new(
                    codes::LOOP_UNAVAILABLE,
                    format!(
                        "cannot run '{} commands --json': {e}",
                        loop_exe.display()
                    ),
                )
            })?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(AgentError::new(
                codes::LOOP_FAILED,
                format!(
                    "'{} commands --json' failed (exit {:?}): {}",
                    loop_exe.display(),
                    out.status.code(),
                    stderr.trim()
                ),
            ));
        }
        let text = String::from_utf8(out.stdout).map_err(|_| {
            AgentError::new(codes::LOOP_FAILED, "command catalog stdout is not UTF-8")
        })?;
        Self::from_json_str(&text)
    }

    pub fn find(&self, name: &str) -> Option<&CommandInfo> {
        self.commands.iter().find(|c| c.name == name)
    }

    pub fn command_by_tool_name(&self, tool_name: &str) -> Option<&CommandInfo> {
        self.commands
            .iter()
            .find(|c| c.envelope_executable() && c.tool_name() == tool_name)
    }

    pub fn envelope_commands(&self) -> impl Iterator<Item = &CommandInfo> {
        self.commands.iter().filter(|c| c.envelope_executable())
    }

    /// The catalog as raw JSON (array form, as printed by `scarpa-loop commands --json`).
    pub fn to_json_value(&self) -> Value {
        serde_json::to_value(&self.commands).unwrap_or(Value::Null)
    }

    /// JSON schema for one command's arguments, generated from the catalog's typed args plus a
    /// synthetic `mode` field (`preview` by default, `commit` through the permission gate).
    pub fn tool_parameters(&self, cmd: &CommandInfo) -> Value {
        let mut props = serde_json::Map::new();
        let mut required: Vec<Value> = Vec::new();
        for arg in &cmd.args {
            props.insert(arg.name.clone(), arg_json_schema(arg));
            if arg.required {
                required.push(Value::String(arg.name.clone()));
            }
        }
        props.insert(
            "mode".to_string(),
            json!({
                "type": "string",
                "enum": ["preview", "commit"],
                "default": "preview",
                "description": "preview runs the command with zero side effects (default); commit routes the command through the permission gate (proposal in confirm mode, direct execution only when the command is explicitly allowlisted under commit=auto)."
            }),
        );
        json!({
            "type": "object",
            "properties": props,
            "required": required,
            "additionalProperties": false
        })
    }
}

/// Map a catalog argument type to a JSON-schema fragment. The catalog type is always named in
/// the description; the loop re-validates every arg authoritatively.
pub fn arg_json_schema(arg: &ArgInfo) -> Value {
    let ty = arg.ty.as_str();
    let desc = format!("catalog type: {ty}");
    match ty {
        "bool" => json!({ "type": "boolean", "description": desc }),
        "point_um" => json!({
            "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2,
            "description": format!("{desc} — [x, y] integer micrometres")
        }),
        "points_um" | "bulge_mdeg_list" => json!({
            "type": "array", "items": { "type": "array", "items": { "type": "integer" } },
            "description": format!("{desc} — array of integer arrays")
        }),
        "entity_id_list" | "layer_list" | "sheet_id_list" | "ids" => json!({
            "type": "array", "items": { "type": "string" },
            "description": format!("{desc} — array of tokens")
        }),
        "positive_um" | "angle_mdeg" | "scale_denominator" | "int" | "integer" => {
            json!({ "type": "integer", "description": desc })
        }
        "millimetre" | "number" => json!({ "type": "number", "description": desc }),
        _ => json!({ "type": "string", "description": desc }),
    }
}

/// Candidate locations for the `scarpa-loop` executable, most explicit first.
pub fn loop_exe_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(p) = std::env::var("SCARPA_LOOP_EXE") {
        if !p.trim().is_empty() {
            out.push(PathBuf::from(p));
        }
    }
    let exe_name = if cfg!(windows) {
        "scarpa-loop.exe"
    } else {
        "scarpa-loop"
    };
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(Path::to_path_buf);
        while let Some(d) = dir {
            out.push(d.join(exe_name));
            let build = d.join("build").join(exe_name);
            out.push(build);
            dir = d.parent().map(Path::to_path_buf);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut dir = Some(cwd);
        while let Some(d) = dir {
            out.push(d.join("build").join(exe_name));
            out.push(d.join(exe_name));
            dir = d.parent().map(Path::to_path_buf);
        }
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut dir = Some(manifest);
    while let Some(d) = dir {
        out.push(d.join("build").join(exe_name));
        dir = d.parent();
    }
    out
}

/// Prefer an explicit path (CLI `--loop-exe` / `SCARPA_LOOP_EXE`), otherwise discover the built
/// `scarpa-loop` beside this executable or in the repository's `build/` directory.
pub fn resolve_loop_exe(explicit: Option<&Path>) -> AgentResult<PathBuf> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        return Err(AgentError::new(
            codes::LOOP_UNAVAILABLE,
            format!("scarpa-loop executable not found at '{}'", p.display()),
        ));
    }
    for cand in loop_exe_candidates() {
        if cand.is_file() {
            return Ok(cand);
        }
    }
    Err(AgentError::new(
        codes::LOOP_UNAVAILABLE,
        "cannot find scarpa-loop (set SCARPA_LOOP_EXE or build with scripts/loop-build.ps1)",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_catalog_and_filters_envelope_commands() {
        let json = r#"[
            {"name":"report","version":1,"summary":"Report","description":"","args":[],"mutates":"none","undoable":false,"requires_confirm":false,"aliases":[]},
            {"name":"drawing.line.create","version":1,"summary":"Create a line.","description":"d","args":[{"name":"layer","type":"layer_name","required":true},{"name":"a_um","type":"point_um","required":true},{"name":"closed","type":"bool","required":false}],"mutates":"document","undoable":false,"requires_confirm":false,"aliases":["L"]},
            {"name":"drawing.erase","version":1,"summary":"Erase","description":"","args":[{"name":"id","type":"entity_id","required":true}],"mutates":"document","undoable":false,"requires_confirm":true,"aliases":["E"]}
        ]"#;
        let cat = CommandCatalog::from_json_str(json).unwrap();
        assert_eq!(cat.commands.len(), 3);
        assert!(cat.find("report").unwrap().envelope_executable() == false);
        let line = cat.find("drawing.line.create").unwrap();
        assert!(line.envelope_executable());
        assert_eq!(line.tool_name(), "drawing_line_create");
        assert!(!line.is_destructive());
        assert!(cat.find("drawing.erase").unwrap().is_destructive());
        assert_eq!(cat.envelope_commands().count(), 2);
        let params = cat.tool_parameters(line);
        assert_eq!(params["required"], json!(["layer", "a_um"]));
        assert_eq!(params["properties"]["mode"]["enum"], json!(["preview", "commit"]));
        assert_eq!(params["additionalProperties"], json!(false));
        assert_eq!(params["properties"]["a_um"]["maxItems"], json!(2));
    }
}
