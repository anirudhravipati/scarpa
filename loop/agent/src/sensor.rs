//! Sensor tool backends (`scarpa-sense`, `scarpa-trace`) and workspace path confinement.
//!
//! Sensor binaries are invoked as subprocesses with input/output paths that must resolve inside
//! the session workspace (the plan's directory). Nothing is inferred from pixels by the runtime:
//! coordinates come from the deterministic sensor/kernel executables only.

use crate::error::{codes, AgentError, AgentResult};
use crate::loop_cli::{run_process, LoopCli};
use crate::util::{bound_json, unique_suffix};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

/// Find `scarpa-sense` (kind `sense`) or `scarpa-trace` (kind `trace`).
pub fn discover_sensor_exe(kind: &str, loop_cli: &LoopCli) -> Option<PathBuf> {
    let (env_key, base) = match kind {
        "sense" => ("SCARPA_SENSE_EXE", "scarpa-sense"),
        "trace" => ("SCARPA_TRACE_EXE", "scarpa-trace"),
        _ => return None,
    };
    if let Ok(p) = std::env::var(env_key) {
        if !p.trim().is_empty() {
            let path = PathBuf::from(p);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let name = exe_name(base);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = loop_cli.exe.parent() {
        candidates.push(dir.join(&name));
        candidates.push(dir.join("build").join(&name));
        let mut anc = dir.parent();
        while let Some(a) = anc {
            candidates.push(a.join("build").join(&name));
            candidates.push(a.join(&name));
            anc = a.parent();
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut anc = Some(cwd.as_path());
        while let Some(a) = anc {
            candidates.push(a.join("build").join(&name));
            anc = a.parent();
        }
    }
    let mut anc = Some(Path::new(env!("CARGO_MANIFEST_DIR")));
    while let Some(a) = anc {
        candidates.push(a.join("build").join(&name));
        anc = a.parent();
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn canonical_workspace(workspace: &Path) -> AgentResult<PathBuf> {
    fs::canonicalize(workspace)
        .map(|p| crate::util::normalize_path(&p))
        .map_err(|e| {
        AgentError::new(
            codes::IO,
            format!("cannot resolve workspace '{}': {e}", workspace.display()),
        )
    })
}

/// Lexically resolve `p` against `root`, refusing any path whose `..` components escape the
/// workspace (before touching the filesystem). Symlinks are still checked by canonicalization
/// in the callers.
fn lexical_confine(root: &Path, path_str: &str, label: &str) -> AgentResult<PathBuf> {
    let p = Path::new(path_str);
    if p.is_absolute() {
        let mut normalized = PathBuf::new();
        for comp in p.components() {
            match comp {
                std::path::Component::Prefix(pre) => normalized.push(pre.as_os_str()),
                std::path::Component::RootDir => normalized.push(std::path::MAIN_SEPARATOR.to_string()),
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    normalized.pop();
                }
                std::path::Component::Normal(c) => normalized.push(c),
            }
        }
        // Compare without the Windows verbatim prefix, which canonicalize() adds.
        let root_n = crate::util::normalize_path(root);
        let norm_n = crate::util::normalize_path(&normalized);
        if !norm_n.starts_with(&root_n) {
            return Err(AgentError::new(
                codes::PATH_OUTSIDE_WORKSPACE,
                format!("sensor {label} '{path_str}' is outside the workspace '{}'", root.display()),
            ));
        }
        return Ok(normalized);
    }
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for comp in p.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if parts.pop().is_none() {
                    return Err(AgentError::new(
                        codes::PATH_OUTSIDE_WORKSPACE,
                        format!("sensor {label} '{path_str}' escapes the workspace '{}'", root.display()),
                    ));
                }
            }
            std::path::Component::Normal(c) => parts.push(c.to_os_string()),
            _ => {
                return Err(AgentError::new(
                    codes::PATH_OUTSIDE_WORKSPACE,
                    format!("sensor {label} '{path_str}' must be a relative path inside the workspace"),
                ))
            }
        }
    }
    let mut out = root.to_path_buf();
    for part in parts {
        out.push(part);
    }
    Ok(out)
}

/// Resolve an existing input path inside the workspace. Refuses absolute or relative paths that
/// escape the workspace (lexically or through canonicalization/symlinks).
pub fn confined_input(workspace: &Path, path_str: &str) -> AgentResult<PathBuf> {
    if path_str.is_empty() || path_str.contains('\0') {
        return Err(AgentError::new(
            codes::PATH_OUTSIDE_WORKSPACE,
            "sensor input path must be a non-empty path inside the workspace",
        ));
    }
    let root = canonical_workspace(workspace)?;
    let candidate = lexical_confine(&root, path_str, "input")?;
    let resolved = crate::util::normalize_path(&fs::canonicalize(&candidate).map_err(|e| {
        AgentError::new(
            codes::IO,
            format!("sensor input '{path_str}' cannot be resolved: {e}"),
        )
    })?);
    if !resolved.starts_with(&root) {
        return Err(AgentError::new(
            codes::PATH_OUTSIDE_WORKSPACE,
            format!(
                "sensor input '{path_str}' resolves outside the workspace '{}'",
                root.display()
            ),
        ));
    }
    if !resolved.is_file() {
        return Err(AgentError::new(
            codes::IO,
            format!("sensor input '{path_str}' is not a file"),
        ));
    }
    Ok(resolved)
}

/// Resolve an output file/directory path inside the workspace, creating parent directories as
/// needed (still refusing any path whose parent resolves outside the workspace).
pub fn confined_output(workspace: &Path, path_str: &str) -> AgentResult<PathBuf> {
    if path_str.is_empty() || path_str.contains('\0') {
        return Err(AgentError::new(
            codes::PATH_OUTSIDE_WORKSPACE,
            "sensor output path must be a non-empty path inside the workspace",
        ));
    }
    let root = canonical_workspace(workspace)?;
    let candidate = lexical_confine(&root, path_str, "output")?;
    let file_name = candidate
        .file_name()
        .ok_or_else(|| AgentError::new(codes::IO, "sensor output path has no file name"))?
        .to_os_string();
    let parent = candidate
        .parent()
        .ok_or_else(|| AgentError::new(codes::IO, "sensor output path has no parent"))?;
    fs::create_dir_all(parent).map_err(|e| {
        AgentError::new(
            codes::IO,
            format!("cannot create output directory '{}': {e}", parent.display()),
        )
    })?;
    let parent_c = crate::util::normalize_path(&fs::canonicalize(parent).map_err(|e| {
        AgentError::new(
            codes::IO,
            format!("cannot resolve output directory '{}': {e}", parent.display()),
        )
    })?);
    if !parent_c.starts_with(&root) {
        return Err(AgentError::new(
            codes::PATH_OUTSIDE_WORKSPACE,
            format!(
                "sensor output '{path_str}' resolves outside the workspace '{}'",
                root.display()
            ),
        ));
    }
    Ok(parent_c.join(file_name))
}

fn work_path(workspace: &Path, prefix: &str, suffix: &str) -> AgentResult<PathBuf> {
    let dir = workspace.join(".scarpa-agent").join("work");
    fs::create_dir_all(&dir).map_err(|e| {
        AgentError::new(
            codes::IO,
            format!("cannot create '{}': {e}", dir.display()),
        )
    })?;
    Ok(dir.join(format!("{prefix}-{}{suffix}", unique_suffix())))
}

fn rel(workspace: &Path, path: &Path) -> String {
    let root = crate::util::normalize_path(&fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf()));
    let resolved = crate::util::normalize_path(&fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()));
    match resolved.strip_prefix(&root) {
        Ok(r) => r.to_string_lossy().replace('\\', "/"),
        Err(_) => resolved.to_string_lossy().replace('\\', "/"),
    }
}

fn sense_error(program: &str, stderr: &str, exit: Option<i32>) -> AgentError {
    let line = stderr
        .lines()
        .find(|l| l.starts_with(program))
        .unwrap_or(stderr.trim());
    let marker = format!("{program} for ");
    let reason = if let Some(rest) = line.strip_prefix(&marker) {
        if let Some(idx) = rest.find(": ") {
            rest[idx + 2..].to_string()
        } else {
            rest.to_string()
        }
    } else {
        line.to_string()
    };
    let code = if exit == Some(2) {
        codes::INVALID_ARGS
    } else {
        codes::SENSOR_FAILED
    };
    AgentError::new(
        code,
        if reason.is_empty() {
            format!("{program} exited with {exit:?}")
        } else {
            reason
        },
    )
}

fn require_obj<'a>(args: &'a Value, what: &str) -> AgentResult<&'a Map<String, Value>> {
    args.as_object()
        .ok_or_else(|| AgentError::new(codes::INVALID_ARGS, format!("{what} args must be an object")))
}

fn check_keys(obj: &Map<String, Value>, allowed: &[&str], what: &str) -> AgentResult<()> {
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(AgentError::new(
                codes::INVALID_ARGS,
                format!("{what}: unknown arg '{key}' (allowed: {})", allowed.join(", ")),
            ));
        }
    }
    Ok(())
}

fn stringify_args(pairs: Vec<(&str, String)>) -> Vec<String> {
    let mut out = Vec::new();
    for (flag, value) in pairs {
        out.push(flag.to_string());
        out.push(value);
    }
    out
}

fn run_sense(
    ctx: &crate::tools::ToolContext,
    exe: &Path,
    cli_args: Vec<String>,
) -> AgentResult<(bool, String, String, Option<i32>)> {
    let out = run_process(
        exe,
        &cli_args,
        Some(&ctx.workspace),
        Duration::from_millis(ctx.policy.permissions.timeout_ms.min(120_000)),
        Some(ctx.cancel.as_ref()),
    )?;
    Ok((
        out.exit_code == Some(0),
        out.stdout,
        out.stderr,
        out.exit_code,
    ))
}

/// Summarize a `scarpa.sensed/1` JSON file without sending every primitive to the model.
fn sensed_summary(sensed: &Value) -> Value {
    let entities = sensed
        .get("entities")
        .and_then(Value::as_array)
        .map(|a| a.as_slice())
        .unwrap_or(&[]);
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    let mut proposed = 0usize;
    for e in entities {
        let kind = e.get("kind").and_then(Value::as_str).unwrap_or("unknown");
        *by_kind.entry(kind.to_string()).or_insert(0) += 1;
        if e.get("state").and_then(Value::as_str) == Some("proposed") {
            proposed += 1;
        }
    }
    json!({
        "schema": sensed.get("schema").cloned().unwrap_or(Value::Null),
        "source": sensed.get("source").cloned().unwrap_or(Value::Null),
        "paper": sensed.get("paper").cloned().unwrap_or(Value::Null),
        "entity_count": entities.len(),
        "by_kind": by_kind,
        "note": "coordinates and residuals come from the deterministic sensor; the sensed file keeps PROPOSED primitives and is not part of the plan until imported and accepted",
        "proposed_marked": proposed,
    })
}

/// Execute one sensor tool (`dxf`, `image`, `trace`). Returns the tool result content or a typed
/// error. Paths are confined to the workspace; sensor stderr is mapped to typed errors.
pub fn execute_sensor(ctx: &crate::tools::ToolContext, sensor: &str, args: &Value) -> AgentResult<Value> {
    let obj = require_obj(args, &format!("sensor_{sensor}"))?;
    match sensor {
        "dxf" => {
            check_keys(obj, &["input", "output", "paper", "units"], "sensor_dxf")?;
            let input = obj
                .get("input")
                .and_then(Value::as_str)
                .ok_or_else(|| AgentError::new(codes::INVALID_ARGS, "sensor_dxf: missing string arg 'input' (workspace-relative .dxf path)"))?;
            // Validate every argument before touching the filesystem.
            let mut pairs: Vec<(&str, String)> = Vec::new();
            if let Some(paper) = obj.get("paper") {
                let p = paper.as_str().ok_or_else(|| AgentError::new(codes::INVALID_ARGS, "sensor_dxf: paper must be a string like '420x297'"))?;
                pairs.push(("--paper", p.to_string()));
            }
            if let Some(units) = obj.get("units") {
                let u = units.as_str().ok_or_else(|| AgentError::new(codes::INVALID_ARGS, "sensor_dxf: units must be 'mm', 'cm' or 'm'"))?;
                if !matches!(u, "mm" | "cm" | "m") {
                    return Err(AgentError::new(codes::INVALID_ARGS, "sensor_dxf: units must be 'mm', 'cm' or 'm'"));
                }
                pairs.push(("--units", u.to_string()));
            }
            let input_path = confined_input(&ctx.workspace, input)?;
            let output_path = match obj.get("output").and_then(Value::as_str) {
                Some(o) => confined_output(&ctx.workspace, o)?,
                None => confined_output(
                    &ctx.workspace,
                    &rel(&ctx.workspace, &work_path(&ctx.workspace, "dxf", ".sensed.json")?),
                )?,
            };
            let exe = discover_sensor_exe("sense", &ctx.loop_cli).ok_or_else(|| {
                AgentError::new(
                    codes::SENSOR_UNAVAILABLE,
                    "scarpa-sense executable is not available (set SCARPA_SENSE_EXE or build it with scripts/loop-build.ps1)",
                )
            })?;
            let mut cli = vec![
                "dxf".to_string(),
                input_path.display().to_string(),
                output_path.display().to_string(),
            ];
            cli.extend(stringify_args(pairs));
            let (ok, _stdout, stderr, exit) = run_sense(ctx, &exe, cli)?;
            if !ok {
                let _ = fs::remove_file(&output_path);
                return Err(sense_error("scarpa-sense", &stderr, exit));
            }
            let text = fs::read_to_string(&output_path).map_err(|e| {
                AgentError::new(codes::SENSOR_FAILED, format!("cannot read sensed output: {e}"))
            })?;
            let sensed: Value = serde_json::from_str(&text).map_err(|e| {
                AgentError::new(codes::SENSOR_FAILED, format!("sensed output is not JSON: {e}"))
            })?;
            Ok(json!({
                "sensor": "dxf",
                "ok": true,
                "output": rel(&ctx.workspace, &output_path),
                "summary": sensed_summary(&sensed),
            }))
        }
        "image" => {
            check_keys(obj, &["input", "output", "paper", "max_res"], "sensor_image")?;
            let input = obj
                .get("input")
                .and_then(Value::as_str)
                .ok_or_else(|| AgentError::new(codes::INVALID_ARGS, "sensor_image: missing string arg 'input' (workspace-relative .png path)"))?;
            // Validate every argument before touching the filesystem.
            let mut extras: Vec<String> = Vec::new();
            if let Some(paper) = obj.get("paper") {
                let p = paper.as_str().ok_or_else(|| AgentError::new(codes::INVALID_ARGS, "sensor_image: paper must be a string like '420x297'"))?;
                extras.push("--paper".to_string());
                extras.push(p.to_string());
            }
            if let Some(max_res) = obj.get("max_res") {
                let n = max_res
                    .as_u64()
                    .filter(|n| (200..=4000).contains(n))
                    .ok_or_else(|| AgentError::new(codes::INVALID_ARGS, "sensor_image: max_res must be an integer 200..=4000"))?;
                extras.push("--max-res".to_string());
                extras.push(n.to_string());
            }
            let input_path = confined_input(&ctx.workspace, input)?;
            let output_path = match obj.get("output").and_then(Value::as_str) {
                Some(o) => confined_output(&ctx.workspace, o)?,
                None => confined_output(
                    &ctx.workspace,
                    &rel(&ctx.workspace, &work_path(&ctx.workspace, "image", ".sensed.json")?),
                )?,
            };
            let mut cli = vec![
                "image".to_string(),
                input_path.display().to_string(),
                "--out".to_string(),
                output_path.display().to_string(),
            ];
            cli.extend(extras);
            let exe = discover_sensor_exe("sense", &ctx.loop_cli).ok_or_else(|| {
                AgentError::new(
                    codes::SENSOR_UNAVAILABLE,
                    "scarpa-sense executable is not available (set SCARPA_SENSE_EXE or build it with scripts/loop-build.ps1)",
                )
            })?;
            let (ok, _stdout, stderr, exit) = run_sense(ctx, &exe, cli)?;
            if !ok {
                let _ = fs::remove_file(&output_path);
                return Err(sense_error("scarpa-sense", &stderr, exit));
            }
            let text = fs::read_to_string(&output_path).map_err(|e| {
                AgentError::new(codes::SENSOR_FAILED, format!("cannot read sensed output: {e}"))
            })?;
            let sensed: Value = serde_json::from_str(&text).map_err(|e| {
                AgentError::new(codes::SENSOR_FAILED, format!("sensed output is not JSON: {e}"))
            })?;
            Ok(json!({
                "sensor": "image",
                "ok": true,
                "output": rel(&ctx.workspace, &output_path),
                "summary": sensed_summary(&sensed),
            }))
        }
        "trace" => {
            check_keys(obj, &["op", "spec", "out"], "sensor_trace")?;
            let op = obj
                .get("op")
                .and_then(Value::as_str)
                .filter(|s| matches!(*s, "fit" | "check"))
                .ok_or_else(|| AgentError::new(codes::INVALID_ARGS, "sensor_trace: op must be 'fit' or 'check'"))?;
            let spec_s = obj
                .get("spec")
                .and_then(Value::as_str)
                .ok_or_else(|| AgentError::new(codes::INVALID_ARGS, "sensor_trace: missing string arg 'spec' (workspace-relative scarpa.trace/1 JSON)"))?;
            let spec_path = confined_input(&ctx.workspace, spec_s)?;
            let out_dir = match obj.get("out").and_then(Value::as_str) {
                Some(o) => confined_output(&ctx.workspace, o)?,
                None => confined_output(
                    &ctx.workspace,
                    &rel(&ctx.workspace, &work_path(&ctx.workspace, "trace", "")?),
                )?,
            };
            let exe = discover_sensor_exe("trace", &ctx.loop_cli).ok_or_else(|| {
                AgentError::new(
                    codes::SENSOR_UNAVAILABLE,
                    "scarpa-trace executable is not available (set SCARPA_TRACE_EXE or build with `cargo build --release` in loop/trace)",
                )
            })?;
            let cli = vec![
                op.to_string(),
                "--spec".to_string(),
                spec_path.display().to_string(),
                "--out".to_string(),
                out_dir.display().to_string(),
            ];
            let out = run_process(
                &exe,
                &cli,
                Some(&ctx.workspace),
                Duration::from_millis(ctx.policy.permissions.timeout_ms.min(120_000)),
                Some(ctx.cancel.as_ref()),
            )?;
            let result_path = out_dir.join("result.json");
            let overlay_path = out_dir.join("overlay.png");
            if result_path.is_file() {
                let text = fs::read_to_string(&result_path).map_err(|e| {
                    AgentError::new(codes::SENSOR_FAILED, format!("cannot read trace result.json: {e}"))
                })?;
                let result: Value = serde_json::from_str(&text).map_err(|e| {
                    AgentError::new(codes::SENSOR_FAILED, format!("trace result.json is not JSON: {e}"))
                })?;
                let fit_ok = result.get("ok").and_then(Value::as_bool).unwrap_or(false);
                let within = result
                    .get("statistics")
                    .and_then(|s| s.get("within_tolerance"))
                    .and_then(Value::as_bool);
                let ok = out.exit_code == Some(0) && fit_ok;
                let mut content = json!({
                    "sensor": "trace",
                    "ok": ok,
                    "op": op,
                    "result": bound_json(&result, 12_000),
                    "result_path": rel(&ctx.workspace, &result_path),
                    "overlay_path": if overlay_path.is_file() { Value::String(rel(&ctx.workspace, &overlay_path)) } else { Value::Null },
                    "fit_ok": fit_ok,
                    "within_tolerance": within,
                });
                if !ok {
                    content["reason"] = result.get("reason").cloned().unwrap_or(Value::Null);
                }
                return Ok(content);
            }
            if out.exit_code == Some(0) {
                Ok(json!({
                    "sensor": "trace",
                    "ok": true,
                    "op": op,
                    "result": Value::Null,
                    "result_path": Value::Null,
                    "note": "scarpa-trace exited 0 but wrote no result.json",
                }))
            } else {
                Err(sense_error("scarpa-trace", &out.stderr, out.exit_code))
            }
        }
        other => Err(AgentError::new(
            codes::INVALID_ARGS,
            format!("unknown sensor tool '{other}'"),
        )),
    }
}
