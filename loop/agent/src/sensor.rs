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

/// True when metadata describes a symbolic link, junction, mount point or any other reparse
/// point (Windows) — anything that could redirect a path outside the workspace. On Unix this is
/// `FileType::is_symlink`; on Windows `FILE_ATTRIBUTE_REPARSE_POINT` catches junctions too.
pub fn is_link_like(md: &fs::Metadata) -> bool {
    if md.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        (md.file_attributes() & 0x400) != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Lexically resolve `path_str` to path components relative to the workspace root, refusing
/// any path whose `..` components escape the workspace or that names a different root. No
/// filesystem access happens here.
fn relative_parts(root: &Path, path_str: &str, label: &str) -> AgentResult<Vec<std::ffi::OsString>> {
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
        let rel = norm_n.strip_prefix(&root_n).map_err(|_| {
            AgentError::new(
                codes::PATH_OUTSIDE_WORKSPACE,
                format!("sensor {label} '{path_str}' is outside the workspace '{}'", root.display()),
            )
        })?;
        let mut parts: Vec<std::ffi::OsString> = Vec::new();
        for comp in rel.components() {
            match comp {
                std::path::Component::CurDir => {}
                std::path::Component::Normal(c) => parts.push(c.to_os_string()),
                _ => {
                    return Err(AgentError::new(
                        codes::PATH_OUTSIDE_WORKSPACE,
                        format!("sensor {label} '{path_str}' is outside the workspace '{}'", root.display()),
                    ))
                }
            }
        }
        return Ok(parts);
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
    Ok(parts)
}

fn rel_text(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().replace('\\', "/"))
}

/// Resolve an existing input path inside the workspace. Walks the path component by component
/// without following links: every component must be a plain file/directory, so a symlink,
/// junction or reparse point anywhere on the path is refused (`PathOutsideWorkspace`) before
/// the target is touched. Canonicalization is re-checked at the end as defense in depth.
pub fn confined_input(workspace: &Path, path_str: &str) -> AgentResult<PathBuf> {
    if path_str.is_empty() || path_str.contains('\0') {
        return Err(AgentError::new(
            codes::PATH_OUTSIDE_WORKSPACE,
            "sensor input path must be a non-empty path inside the workspace",
        ));
    }
    let root = canonical_workspace(workspace)?;
    let parts = relative_parts(&root, path_str, "input")?;
    if parts.is_empty() {
        return Err(AgentError::new(
            codes::IO,
            format!("sensor input '{path_str}' is not a file"),
        ));
    }
    let mut current = root.clone();
    for (i, part) in parts.iter().enumerate() {
        let next = current.join(part);
        let md = fs::symlink_metadata(&next).map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("sensor input '{path_str}' cannot be resolved: {e}"),
            )
        })?;
        if is_link_like(&md) {
            return Err(AgentError::new(
                codes::PATH_OUTSIDE_WORKSPACE,
                format!(
                    "sensor input '{path_str}' traverses a symbolic link, junction or reparse point at '{}'; paths must be plain files inside the workspace",
                    rel_text(&root, &next)
                ),
            ));
        }
        let last = i + 1 == parts.len();
        if last {
            if !md.is_file() {
                return Err(AgentError::new(
                    codes::IO,
                    format!("sensor input '{path_str}' is not a file"),
                ));
            }
        } else if !md.is_dir() {
            return Err(AgentError::new(
                codes::IO,
                format!("sensor input '{path_str}' has a parent that is not a directory"),
            ));
        }
        current = next;
    }
    let resolved = crate::util::normalize_path(&fs::canonicalize(&current).map_err(|e| {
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
    Ok(resolved)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OutputKind {
    File,
    Dir,
}

/// Symlink-safe output resolution. Every existing parent component is inspected with
/// `symlink_metadata` and must be a plain directory (links/junctions/reparse points are refused
/// before anything is created or written). Missing parent directories are created one level at a
/// time under an already-verified plain parent; the final component is refused if it already
/// exists as a link/junction, and for `Dir` outputs it is created as a plain directory.
fn confined_output_impl(workspace: &Path, path_str: &str, kind: OutputKind) -> AgentResult<PathBuf> {
    if path_str.is_empty() || path_str.contains('\0') {
        return Err(AgentError::new(
            codes::PATH_OUTSIDE_WORKSPACE,
            "sensor output path must be a non-empty path inside the workspace",
        ));
    }
    let root = canonical_workspace(workspace)?;
    let parts = relative_parts(&root, path_str, "output")?;
    if parts.is_empty() {
        return Err(AgentError::new(
            codes::IO,
            format!("sensor output '{path_str}' names the workspace itself, not a file or directory"),
        ));
    }
    let (last, dirs) = parts.split_last().expect("non-empty parts");
    let mut current = root.clone();
    for part in dirs {
        let next = current.join(part);
        match fs::symlink_metadata(&next) {
            Ok(md) => {
                if is_link_like(&md) {
                    return Err(AgentError::new(
                        codes::PATH_OUTSIDE_WORKSPACE,
                        format!(
                            "sensor output '{path_str}' would traverse a symbolic link, junction or reparse point at '{}'; refusing without creating anything",
                            rel_text(&root, &next)
                        ),
                    ));
                }
                if !md.is_dir() {
                    return Err(AgentError::new(
                        codes::IO,
                        format!("sensor output '{path_str}': '{}' is not a directory", rel_text(&root, &next)),
                    ));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&next).map_err(|e| {
                    AgentError::new(
                        codes::IO,
                        format!("cannot create output directory '{}': {e}", next.display()),
                    )
                })?;
                let md = fs::symlink_metadata(&next).map_err(|e| {
                    AgentError::new(
                        codes::IO,
                        format!("cannot inspect created directory '{}': {e}", next.display()),
                    )
                })?;
                if is_link_like(&md) || !md.is_dir() {
                    return Err(AgentError::new(
                        codes::PATH_OUTSIDE_WORKSPACE,
                        format!(
                            "sensor output '{path_str}': '{}' is not a plain directory",
                            rel_text(&root, &next)
                        ),
                    ));
                }
            }
            Err(e) => {
                return Err(AgentError::new(
                    codes::IO,
                    format!("cannot inspect output directory '{}': {e}", next.display()),
                ))
            }
        }
        current = next;
    }
    let target = current.join(last);
    match fs::symlink_metadata(&target) {
        Ok(md) => {
            if is_link_like(&md) {
                return Err(AgentError::new(
                    codes::PATH_OUTSIDE_WORKSPACE,
                    format!(
                        "sensor output '{path_str}' is an existing symbolic link, junction or reparse point; refusing to write through it"
                    ),
                ));
            }
            match kind {
                OutputKind::File => {
                    if md.is_dir() {
                        return Err(AgentError::new(
                            codes::IO,
                            format!("sensor output '{path_str}' is a directory"),
                        ));
                    }
                }
                OutputKind::Dir => {
                    if !md.is_dir() {
                        return Err(AgentError::new(
                            codes::IO,
                            format!("sensor output '{path_str}' exists and is not a directory"),
                        ));
                    }
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if kind == OutputKind::Dir {
                fs::create_dir(&target).map_err(|e| {
                    AgentError::new(
                        codes::IO,
                        format!("cannot create output directory '{}': {e}", target.display()),
                    )
                })?;
                let md = fs::symlink_metadata(&target).map_err(|e| {
                    AgentError::new(
                        codes::IO,
                        format!("cannot inspect created directory '{}': {e}", target.display()),
                    )
                })?;
                if is_link_like(&md) || !md.is_dir() {
                    return Err(AgentError::new(
                        codes::PATH_OUTSIDE_WORKSPACE,
                        format!("sensor output '{path_str}' could not be created as a plain directory"),
                    ));
                }
            }
        }
        Err(e) => {
            return Err(AgentError::new(
                codes::IO,
                format!("cannot inspect output path '{}': {e}", target.display()),
            ))
        }
    }
    Ok(target)
}

/// Resolve an output **file** path inside the workspace, symlink-safe (see
/// [`confined_output_impl`]). Parent directories are created only after each existing component
/// has been verified to be a plain directory inside the workspace.
pub fn confined_output(workspace: &Path, path_str: &str) -> AgentResult<PathBuf> {
    confined_output_impl(workspace, path_str, OutputKind::File)
}

/// Resolve (and create if needed) an output **directory** path inside the workspace.
pub fn confined_output_dir(workspace: &Path, path_str: &str) -> AgentResult<PathBuf> {
    confined_output_impl(workspace, path_str, OutputKind::Dir)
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
    // Sensor tools read workspace files and measure paper: they require permissions.read even
    // when invoked directly on a ToolContext (spec validation already refuses sensors when
    // read=false).
    if !ctx.policy.permissions.read {
        return Err(AgentError::new(
            codes::PERMISSION_DENIED,
            format!(
                "{} has permissions.read=false: sensor tools are refused; nothing was read or sensed",
                ctx.policy.actor_label
            ),
        ));
    }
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
                None => {
                    let default_rel = format!(".scarpa-agent/work/dxf-{}.sensed.json", unique_suffix());
                    confined_output(&ctx.workspace, &default_rel)?
                }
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
                None => {
                    let default_rel = format!(".scarpa-agent/work/image-{}.sensed.json", unique_suffix());
                    confined_output(&ctx.workspace, &default_rel)?
                }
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
                Some(o) => confined_output_dir(&ctx.workspace, o)?,
                None => {
                    let default_rel = format!(".scarpa-agent/work/trace-{}", unique_suffix());
                    confined_output_dir(&ctx.workspace, &default_rel)?
                }
            };
            // Refuse to let scarpa-trace write its known outputs through a pre-existing link.
            for name in ["result.json", "overlay.png"] {
                if let Ok(md) = fs::symlink_metadata(out_dir.join(name)) {
                    if is_link_like(&md) {
                        return Err(AgentError::new(
                            codes::PATH_OUTSIDE_WORKSPACE,
                            format!("sensor_trace: output '{name}' in '{}' is a symbolic link, junction or reparse point; refusing to write through it", out_dir.display()),
                        ));
                    }
                }
            }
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
