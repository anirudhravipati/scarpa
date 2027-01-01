//! Bounded structured context sent to the model.
//!
//! Built from `scarpa-loop export-json` (never from pixels), the deterministic `report`, the
//! session's selection / active space / conventions / project notes and recent proposals. The
//! serialized context is bounded to [`MAX_CONTEXT_BYTES`]; anything dropped is marked as
//! truncated rather than silently omitted.

use crate::error::{codes, AgentError, AgentResult};
use crate::proposals::ProposalSummary;
use crate::spec::AgentSpec;
use crate::util::truncate_text;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Hard upper bound on the serialized context handed to a provider.
pub const MAX_CONTEXT_BYTES: usize = 16 * 1024;
const MAX_REPORT_CHARS: usize = 4096;
const MAX_MEMORY_CHARS: usize = 4096;
const MAX_LAYERS: usize = 64;
const MAX_SHEETS: usize = 16;
const MAX_VIEWPORTS: usize = 16;
const MAX_SELECTION: usize = 64;
const MAX_RECENT_PROPOSALS: usize = 5;
const MAX_NEARBY: usize = 16;

/// Caller-supplied session context (from CLI flags or a library caller).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionContext {
    /// Selected entity ids (tokens); only included if `spec.context.selection` is true.
    pub selection: Vec<String>,
    /// Active space id (`model` or a sheet id); only included if `spec.context.active_space`.
    pub active_space: Option<String>,
    /// Declared conventions text (`--conventions-file` or plan-adjacent `<stem>.conventions.md`).
    pub conventions: Option<String>,
    /// Project notes from the agent's declared `memory.project_notes` file.
    pub notes: Option<String>,
}

impl SessionContext {
    pub fn empty() -> Self {
        Self::default()
    }
}

fn str_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn arr_field<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| a.as_slice())
        .unwrap_or(&[])
}

fn all_entities(plan: &Value) -> Vec<(&Value, String)> {
    let mut out: Vec<(&Value, String)> = Vec::new();
    for e in arr_field(plan, "entities") {
        out.push((e, "model".to_string()));
    }
    for sheet in arr_field(plan, "sheets") {
        let sid = str_field(sheet, "id").unwrap_or("").to_string();
        for e in arr_field(sheet, "entities") {
            out.push((e, sid.clone()));
        }
    }
    out
}

fn count_states<'a>(entities: impl Iterator<Item = &'a Value>) -> (usize, usize) {
    let mut confirmed = 0;
    let mut proposed = 0;
    for e in entities {
        match str_field(e, "state").unwrap_or("") {
            "confirmed" => confirmed += 1,
            "proposed" => proposed += 1,
            _ => {}
        }
    }
    (confirmed, proposed)
}

fn kind_counts<'a>(entities: impl Iterator<Item = &'a Value>) -> BTreeMap<String, usize> {
    let mut map = BTreeMap::new();
    for e in entities {
        let kind = str_field(e, "kind").unwrap_or("unknown").to_string();
        *map.entry(kind).or_insert(0) += 1;
    }
    map
}

/// A compact, bounded summary of the plan: spaces/sheets/viewports, layers, entity counts.
pub fn plan_summary(plan: &Value) -> Value {
    let entities = all_entities(plan);
    let total = entities.len();
    let (confirmed, proposed) = count_states(entities.iter().map(|(e, _)| *e));
    let by_kind = kind_counts(entities.iter().map(|(e, _)| *e));

    let mut by_space: BTreeMap<String, usize> = BTreeMap::new();
    by_space.insert("model".to_string(), arr_field(plan, "entities").len());
    for sheet in arr_field(plan, "sheets") {
        let sid = str_field(sheet, "id").unwrap_or("").to_string();
        by_space.insert(format!("sheet:{sid}"), arr_field(sheet, "entities").len());
    }

    // Layers with entity counts (shared across model and sheets).
    let mut layer_entity_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (e, _) in &entities {
        if let Some(layer) = str_field(e, "layer") {
            *layer_entity_counts.entry(layer.to_string()).or_insert(0) += 1;
        }
    }
    let layers_all = arr_field(plan, "layers");
    let mut layers = Vec::new();
    for l in layers_all.iter().take(MAX_LAYERS) {
        let name = str_field(l, "name").unwrap_or("").to_string();
        layers.push(json!({
            "name": name,
            "visible": l.get("visible").and_then(Value::as_bool).unwrap_or(true),
            "locked": l.get("locked").and_then(Value::as_bool).unwrap_or(false),
            "linetype": str_field(l, "linetype").unwrap_or("continuous"),
            "lineweight_mm": l.get("lineweight_mm").cloned().unwrap_or(Value::Null),
            "entities": layer_entity_counts.get(&name).copied().unwrap_or(0),
        }));
    }

    let sheets_all = arr_field(plan, "sheets");
    let mut sheets = Vec::new();
    for sheet in sheets_all.iter().take(MAX_SHEETS) {
        let sent = arr_field(sheet, "entities");
        let (sc, sp) = count_states(sent.iter());
        let vps_all = arr_field(sheet, "viewports");
        let mut vps = Vec::new();
        for vp in vps_all.iter().take(MAX_VIEWPORTS) {
            vps.push(json!({
                "id": str_field(vp, "id").unwrap_or(""),
                "scale_denominator": vp.get("scale_denominator").cloned().unwrap_or(Value::Null),
                "rotation_mdeg": vp.get("rotation_mdeg").cloned().unwrap_or(json!(0)),
                "locked": vp.get("locked").cloned().unwrap_or(json!(false)),
                "center_um": vp.get("center_um").cloned().unwrap_or(Value::Null),
                "width_um": vp.get("width_um").cloned().unwrap_or(Value::Null),
                "height_um": vp.get("height_um").cloned().unwrap_or(Value::Null),
                "model_center_um": vp.get("model_center_um").cloned().unwrap_or(Value::Null),
            }));
        }
        let mut sv = json!({
            "id": str_field(sheet, "id").unwrap_or(""),
            "name": str_field(sheet, "name").unwrap_or(""),
            "paper": sheet.get("paper").cloned().unwrap_or(Value::Null),
            "entities": sent.len(),
            "confirmed": sc,
            "proposed": sp,
            "viewports": vps,
        });
        if vps_all.len() > MAX_VIEWPORTS {
            sv["viewports_omitted"] = json!(vps_all.len() - MAX_VIEWPORTS);
        }
        sheets.push(sv);
    }

    let mut summary = json!({
        "name": str_field(plan, "name").unwrap_or(""),
        "paper": plan.get("paper").cloned().unwrap_or(Value::Null),
        "next_id": plan.get("next_id").cloned().unwrap_or(Value::Null),
        "entity_counts": {
            "total": total,
            "confirmed": confirmed,
            "proposed": proposed,
            "by_kind": by_kind,
            "by_space": by_space,
        },
        "model_space": {
            "entities": arr_field(plan, "entities").len(),
            "by_kind": kind_counts(arr_field(plan, "entities").iter()),
        },
        "layers": layers,
        "layers_total": layers_all.len(),
        "sheets": sheets,
        "sheets_total": sheets_all.len(),
        "note": "Counts come from scarpa-loop export-json; model space is true size, each sheet is a separate paper space with a viewport scale.",
    });
    if layers_all.len() > MAX_LAYERS {
        summary["layers_omitted"] = json!(layers_all.len() - MAX_LAYERS);
    }
    if sheets_all.len() > MAX_SHEETS {
        summary["sheets_omitted"] = json!(sheets_all.len() - MAX_SHEETS);
    }
    summary
}

fn entity_geometry_brief(e: &Value) -> Value {
    let kind = str_field(e, "kind").unwrap_or("");
    let mut obj = Map::new();
    obj.insert("id".into(), json!(str_field(e, "id").unwrap_or("")));
    obj.insert("kind".into(), json!(kind));
    obj.insert("layer".into(), json!(str_field(e, "layer").unwrap_or("")));
    obj.insert("state".into(), json!(str_field(e, "state").unwrap_or("")));
    match kind {
        "line" => {
            obj.insert("a_um".into(), e.get("a_um").cloned().unwrap_or(Value::Null));
            obj.insert("b_um".into(), e.get("b_um").cloned().unwrap_or(Value::Null));
        }
        "circle" | "arc" => {
            obj.insert("center_um".into(), e.get("center_um").cloned().unwrap_or(Value::Null));
            obj.insert("radius_um".into(), e.get("radius_um").cloned().unwrap_or(Value::Null));
        }
        "polyline" => {
            let pts = arr_field(e, "points_um");
            obj.insert(
                "points_um".into(),
                Value::Array(pts.iter().take(8).cloned().collect()),
            );
            obj.insert("point_count".into(), json!(pts.len()));
            obj.insert("closed".into(), e.get("closed").cloned().unwrap_or(json!(false)));
        }
        "text" => {
            obj.insert("text".into(), json!(truncate_text(str_field(e, "text").unwrap_or(""), 128)));
            obj.insert("position_um".into(), e.get("position_um").cloned().unwrap_or(Value::Null));
        }
        _ => {}
    }
    Value::Object(obj)
}

fn find_entity<'a>(plan: &'a Value, id: &str) -> Option<(&'a Value, String)> {
    for (e, space) in all_entities(plan) {
        if str_field(e, "id") == Some(id) {
            return Some((e, space));
        }
    }
    None
}

/// Extract the honesty-register line (`register ...`) from report text.
pub fn extract_register(report: &str) -> Option<String> {
    report
        .lines()
        .find(|l| l.starts_with("register "))
        .map(|l| l.to_string())
}

/// Assemble the context object. `report` is the deterministic `scarpa-loop report` text.
///
/// `permissions.read == false` means no plan-derived data at all: the plan summary, selection,
/// active space, nearby briefs, report/register and recent proposals are omitted and an honest
/// `read_permission: false` note is sent instead. Only declared conventions (caller-supplied
/// instructions) may still be included; workspace project notes are not read.
pub fn build_context(
    spec: &AgentSpec,
    plan: &Value,
    report: Option<&str>,
    ctx: &SessionContext,
    recent_proposals: &[ProposalSummary],
) -> Value {
    let mut out = Map::new();
    if !spec.permissions.read {
        out.insert("read_permission".into(), json!(false));
        out.insert(
            "note".into(),
            json!(
                "permissions.read is false: no plan-derived data (plan summary, selection, active space, nearby entities, report/register, recent proposals) was read or included in this context"
            ),
        );
        if spec.context.conventions {
            let conv = ctx.conventions.as_deref();
            out.insert(
                "conventions".into(),
                json!({
                    "text": conv.map(|t| truncate_text(t, MAX_MEMORY_CHARS)),
                    "provided": conv.is_some(),
                    "truncated": conv.map(|t| t.len() > MAX_MEMORY_CHARS).unwrap_or(false),
                    "note": if conv.is_some() { "caller-supplied conventions; not read from the plan" } else { "no conventions were supplied for this session" },
                }),
            );
            out.insert(
                "project_notes".into(),
                json!({
                    "text": null,
                    "provided": false,
                    "truncated": false,
                    "note": "read=false: workspace project notes were not read",
                }),
            );
        }
        return Value::Object(out);
    }
    out.insert("plan".into(), plan_summary(plan));

    if spec.context.active_space {
        if let Some(space) = &ctx.active_space {
            let exists = space == "model"
                || arr_field(plan, "sheets")
                    .iter()
                    .any(|s| str_field(s, "id") == Some(space.as_str()));
            let kind = if space == "model" { "model" } else { "sheet" };
            let mut detail = json!({ "id": space, "kind": kind, "exists": exists });
            if !exists {
                detail["note"] = json!("not model and not a sheet id in this plan; 'model' is the model space and sheet ids are listed under plan.sheets");
            }
            out.insert("active_space".into(), detail);
        }
    }

    if spec.context.selection {
        let mut items = Vec::new();
        for id in ctx.selection.iter().take(MAX_SELECTION) {
            match find_entity(plan, id) {
                Some((e, space)) => items.push(json!({
                    "id": id,
                    "exists": true,
                    "kind": str_field(e, "kind").unwrap_or(""),
                    "layer": str_field(e, "layer").unwrap_or(""),
                    "state": str_field(e, "state").unwrap_or(""),
                    "space": space,
                })),
                None => items.push(json!({ "id": id, "exists": false })),
            }
        }
        let mut selection = json!({ "ids": ctx.selection.iter().take(MAX_SELECTION).collect::<Vec<_>>(), "entities": items });
        if ctx.selection.len() > MAX_SELECTION {
            selection["omitted"] = json!(ctx.selection.len() - MAX_SELECTION);
        }
        if !ctx.selection.is_empty() {
            out.insert("selection".into(), selection);
        }
    }

    if spec.context.nearby {
        // A file-based session has no cursor; "nearby" is honestly defined as the selected
        // entities themselves (geometry briefs from export-json, not pixels).
        let mut nearby = Vec::new();
        for id in ctx.selection.iter().take(MAX_NEARBY) {
            if let Some((e, space)) = find_entity(plan, id) {
                let mut brief = entity_geometry_brief(e);
                brief["space"] = json!(space);
                nearby.push(brief);
            }
        }
        out.insert(
            "nearby".into(),
            json!({
                "note": "no cursor exists in a file-based session; nearby lists the selected entities' geometry from export-json",
                "entities": nearby,
            }),
        );
    }

    if spec.context.report {
        if let Some(text) = report {
            let truncated = text.len() > MAX_REPORT_CHARS;
            out.insert(
                "report".into(),
                json!({
                    "register": extract_register(text),
                    "text": truncate_text(text, MAX_REPORT_CHARS),
                    "text_truncated": truncated,
                }),
            );
        }
    }

    if spec.context.conventions {
        let conv = ctx.conventions.as_deref();
        let notes = ctx.notes.as_deref();
        out.insert(
            "conventions".into(),
            json!({
                "text": conv.map(|t| truncate_text(t, MAX_MEMORY_CHARS)),
                "provided": conv.is_some(),
                "truncated": conv.map(|t| t.len() > MAX_MEMORY_CHARS).unwrap_or(false),
                "note": if conv.is_some() { "architect-declared conventions; they are instructions about drawing practice, not measured facts" } else { "no conventions were supplied for this session" },
            }),
        );
        out.insert(
            "project_notes".into(),
            json!({
                "text": notes.map(|t| truncate_text(t, MAX_MEMORY_CHARS)),
                "provided": notes.is_some(),
                "truncated": notes.map(|t| t.len() > MAX_MEMORY_CHARS).unwrap_or(false),
            }),
        );
    }

    if !recent_proposals.is_empty() {
        let skip = recent_proposals.len().saturating_sub(MAX_RECENT_PROPOSALS);
        let recent: Vec<Value> = recent_proposals[skip..]
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "state": p.state,
                    "agent_id": p.agent_id,
                    "created_at": p.created_at,
                    "command_count": p.command_count,
                    "commands": p.commands,
                    "affected_ids": p.affected_ids,
                })
            })
            .collect();
        out.insert("recent_proposals".into(), Value::Array(recent));
    }

    Value::Object(out)
}

/// Serialize the context and shrink known-large pieces until it fits in `max_bytes`.
pub fn render_context_bounded(context: &Value, max_bytes: usize) -> String {
    let mut value = context.clone();
    for _ in 0..256 {
        let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string());
        if text.len() <= max_bytes {
            return text;
        }
        if !shrink_once(&mut value) {
            break;
        }
    }
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string());
    if text.len() <= max_bytes {
        return text;
    }
    // Last resort: a valid bounded JSON envelope naming that the context did not fit. The
    // excerpt is shrunk until the serialized envelope fits, so the result is still parseable.
    let compact = serde_json::to_string(&value).unwrap_or_else(|_| "{}".to_string());
    let mut budget = max_bytes.saturating_sub(192);
    loop {
        let envelope = json!({
            "context_truncated": true,
            "note": "context exceeded the bound and is shown as a truncated compact excerpt",
            "excerpt": truncate_text(&compact, budget),
        });
        let s = envelope.to_string();
        if s.len() <= max_bytes {
            return s;
        }
        if budget == 0 {
            return "{}".to_string();
        }
        budget /= 2;
    }
}

fn shrink_text_in(obj: &mut Map<String, Value>, key: &str, keep_marker: bool) -> bool {
    let Some(v) = obj.get_mut(key) else {
        return false;
    };
    let Some(s) = v.as_str() else {
        return false;
    };
    if s.len() <= 160 {
        return false;
    }
    let target = (s.len() / 2).max(96);
    let cut = truncate_text(s, target);
    if keep_marker || cut != s {
        *v = Value::String(cut);
        true
    } else {
        false
    }
}

fn pop_last_of_array(obj: &mut Map<String, Value>, key: &str) -> bool {
    let Some(arr) = obj.get_mut(key).and_then(Value::as_array_mut) else {
        return false;
    };
    if arr.is_empty() {
        return false;
    }
    arr.pop();
    true
}

/// One deterministic shrinking step. Returns false when nothing else can be trimmed.
fn shrink_once(value: &mut Value) -> bool {
    let Some(root) = value.as_object_mut() else {
        return false;
    };
    root.insert("context_truncated".into(), json!(true));
    // 1. Long free-text fields first.
    for section in ["report", "conventions", "project_notes"] {
        if let Some(obj) = root.get_mut(section).and_then(Value::as_object_mut) {
            if shrink_text_in(obj, "text", false) {
                return true;
            }
        }
    }
    // 2. Nearby entities list.
    if let Some(nearby) = root.get_mut("nearby").and_then(Value::as_object_mut) {
        if pop_last_of_array(nearby, "entities") {
            return true;
        }
    }
    // 3. Recent proposals (drop the oldest).
    if let Some(arr) = root.get_mut("recent_proposals").and_then(Value::as_array_mut) {
        if arr.len() > 1 {
            arr.remove(0);
            return true;
        }
    }
    // 4. Sheet viewports (one from the last sheet that has any).
    if let Some(plan) = root.get_mut("plan").and_then(Value::as_object_mut) {
        if let Some(sheets) = plan.get_mut("sheets").and_then(Value::as_array_mut) {
            for sheet in sheets.iter_mut().rev() {
                let Some(obj) = sheet.as_object_mut() else {
                    continue;
                };
                if pop_last_of_array(obj, "viewports") {
                    let omitted = obj
                        .get("viewports_omitted")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    obj.insert("viewports_omitted".into(), json!(omitted + 1));
                    return true;
                }
            }
        }
    }
    // 5. Selection entities (drop the last one).
    if let Some(sel) = root.get_mut("selection").and_then(Value::as_object_mut) {
        if pop_last_of_array(sel, "entities") {
            return true;
        }
    }
    // 6. Layers (drop the last one, tracking the count).
    if let Some(plan) = root.get_mut("plan").and_then(Value::as_object_mut) {
        if pop_last_of_array(plan, "layers") {
            let omitted = plan.get("layers_omitted").and_then(Value::as_u64).unwrap_or(0);
            plan.insert("layers_omitted".into(), json!(omitted + 1));
            return true;
        }
        // 7. Sheets (drop the last one).
        if pop_last_of_array(plan, "sheets") {
            let omitted = plan.get("sheets_omitted").and_then(Value::as_u64).unwrap_or(0);
            plan.insert("sheets_omitted".into(), json!(omitted + 1));
            return true;
        }
    }
    if pop_last_of_array(root, "recent_proposals") {
        return true;
    }
    shrink_misc(root)
}

/// Trim any remaining long string leaves (selection ids, notes) as a final structured pass.
fn shrink_misc(root: &mut Map<String, Value>) -> bool {
    fn trim_any(v: &mut Value) -> bool {
        match v {
            Value::String(s) if s.len() > 96 => {
                let target = (s.len() / 2).max(48);
                *s = truncate_text(s, target);
                true
            }
            Value::Array(arr) => {
                if arr.len() > 1 {
                    arr.pop();
                    true
                } else {
                    arr.iter_mut().any(trim_any)
                }
            }
            Value::Object(obj) => {
                // Prefer trimming the longest string value first for determinism.
                let mut best: Option<(usize, String)> = None;
                for (k, val) in obj.iter() {
                    if let Some(s) = val.as_str() {
                        if s.len() > 96 && best.as_ref().map(|(n, _)| s.len() > *n).unwrap_or(true) {
                            best = Some((s.len(), k.clone()));
                        }
                    }
                }
                if let Some((_, k)) = best {
                    if let Some(Value::String(s)) = obj.get_mut(&k) {
                        let target = (s.len() / 2).max(48);
                        *s = truncate_text(s, target);
                        return true;
                    }
                }
                obj.values_mut().any(trim_any)
            }
            _ => false,
        }
    }
    root.values_mut().any(trim_any)
}

/// Load session context text from the filesystem (host-side, not from a script):
/// - conventions: explicit `--conventions-file` if given, else `<plan dir>/<plan stem>.conventions.md`
///   if it exists;
/// - notes: the spec's `memory.project_notes` path relative to the workspace, if it exists.
/// Each read is bounded to 64 KiB before the context builder applies its tighter bound.
pub fn load_context_texts(
    workspace: &Path,
    plan: &Path,
    spec: &AgentSpec,
    conventions_file: Option<&Path>,
) -> AgentResult<(Option<String>, Option<String>)> {
    let mut conventions = None;
    // An explicit --conventions-file is a direct human choice and always allowed. The automatic
    // plan-adjacent file is a workspace read, so it requires read=true and must be a plain file
    // (never a symlink/junction).
    let conv_path: Option<std::path::PathBuf> = if let Some(p) = conventions_file {
        Some(p.to_path_buf())
    } else if spec.permissions.read {
        let stem = plan
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let adjacent = plan
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!("{stem}.conventions.md"));
        match fs::symlink_metadata(&adjacent) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                return Err(AgentError::new(
                    codes::IO,
                    format!("cannot inspect plan-adjacent conventions file '{}': {e}", adjacent.display()),
                ))
            }
            Ok(md) => {
                if crate::sensor::is_link_like(&md) || !md.is_file() {
                    return Err(AgentError::new(
                        codes::PATH_OUTSIDE_WORKSPACE,
                        format!(
                            "plan-adjacent conventions file '{}' is a symbolic link/reparse point or not a regular file; refusing to read it automatically (pass --conventions-file explicitly or replace it with a plain file)",
                            adjacent.display()
                        ),
                    ));
                }
                Some(adjacent)
            }
        }
    } else {
        None
    };
    if let Some(path) = conv_path {
        let text = read_bounded_text(&path, 64 * 1024).map_err(|e| {
            AgentError::new(
                codes::IO,
                format!("cannot read conventions file '{}': {e}", path.display()),
            )
        })?;
        conventions = Some(text);
    }
    // Project notes are a workspace read: only with read=true, and only through plain
    // components inside the workspace (junctions/symlinks are refused by confined_input).
    let notes = if !spec.permissions.read {
        None
    } else if let Some(mem) = &spec.memory {
        if let Some(rel) = &mem.project_notes {
            let p = workspace.join(rel);
            match fs::symlink_metadata(&p) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => {
                    return Err(AgentError::new(
                        codes::IO,
                        format!("cannot inspect project notes '{}': {e}", p.display()),
                    ))
                }
                Ok(_) => {
                    let resolved = crate::sensor::confined_input(workspace, rel).map_err(|e| {
                        AgentError::new(
                            e.code.as_str(),
                            format!("project notes '{rel}': {}", e.message),
                        )
                    })?;
                    Some(read_bounded_text(&resolved, 64 * 1024).map_err(|e| {
                        AgentError::new(
                            codes::IO,
                            format!("cannot read project notes '{}': {e}", p.display()),
                        )
                    })?)
                }
            }
        } else {
            None
        }
    } else {
        None
    };
    Ok((conventions, notes))
}

fn read_bounded_text(path: &Path, max: usize) -> std::io::Result<String> {
    let bytes = fs::read(path)?;
    let take = bytes.len().min(max);
    Ok(String::from_utf8_lossy(&bytes[..take]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan_json() -> Value {
        json!({
            "schema": "scarpa.plan/1",
            "name": "house",
            "paper": {"width_um": 420000, "height_um": 297000},
            "next_id": 4,
            "layers": [
                {"name": "0", "color": "#1B222A", "lineweight_mm": 0.25, "linetype": "continuous", "visible": true, "locked": false},
                {"name": "walls", "color": "#1B222A", "lineweight_mm": 0.5, "linetype": "continuous", "visible": true, "locked": false}
            ],
            "entities": [
                {"id": "e1", "kind": "line", "layer": "walls", "state": "confirmed", "a_um": [0,0], "b_um": [1000,0]},
                {"id": "e2", "kind": "circle", "layer": "walls", "state": "proposed", "center_um": [0,0], "radius_um": 500}
            ],
            "sheets": [
                {"id": "A101", "name": "Plan", "paper": {"width_um": 420000, "height_um": 297000},
                 "entities": [{"id": "e3", "kind": "text", "layer": "0", "state": "confirmed", "text": "hello", "position_um": [10,10]}],
                 "viewports": [{"id": "vp1", "center_um": [210000,148500], "width_um": 400000, "height_um": 280000, "model_center_um": [0,0], "scale_denominator": 100, "rotation_mdeg": 0, "locked": false}]}
            ]
        })
    }

    #[test]
    fn plan_summary_counts_spaces_layers_and_viewports() {
        let s = plan_summary(&plan_json());
        assert_eq!(s["entity_counts"]["total"], 3);
        assert_eq!(s["entity_counts"]["confirmed"], 2);
        assert_eq!(s["entity_counts"]["proposed"], 1);
        assert_eq!(s["entity_counts"]["by_kind"]["line"], 1);
        assert_eq!(s["entity_counts"]["by_space"]["model"], 2);
        assert_eq!(s["entity_counts"]["by_space"]["sheet:A101"], 1);
        assert_eq!(s["layers"][1]["name"], "walls");
        assert_eq!(s["layers"][1]["entities"], 2);
        assert_eq!(s["sheets"][0]["viewports"][0]["scale_denominator"], 100);
        assert_eq!(s["sheets"][0]["entities"], 1);
    }

    #[test]
    fn context_respects_spec_flags_and_reports_missing_selection() {
        let mut spec = AgentSpec::from_value(&json!({
            "schema": "scarpa.agent/1", "id": "a", "name": "A", "version": 1,
            "model": {"provider": "mock", "model": "scripted"},
            "instructions": "x",
            "tools": {"commands": []},
            "permissions": {"read": true, "preview": true, "commit": "never"},
            "context": {"selection": true, "active_space": true, "report": true, "nearby": true, "conventions": true}
        }))
        .unwrap();
        spec.source = None;
        let ctx = SessionContext {
            selection: vec!["e1".into(), "e99".into()],
            active_space: Some("A101".into()),
            conventions: Some("Draw walls on layer walls.".into()),
            notes: Some("Remember the north arrow.".into()),
        };
        let report = "plan house\nentities total=3\nregister FACTS 0 / DERIVED 2 / ESTIMATES 0 / PROPOSED 1 / not claimed: x\n";
        let value = build_context(&spec, &plan_json(), Some(report), &ctx, &[]);
        assert_eq!(value["selection"]["entities"][0]["exists"], true);
        assert_eq!(value["selection"]["entities"][0]["kind"], "line");
        assert_eq!(value["selection"]["entities"][1]["exists"], false);
        assert_eq!(value["active_space"]["exists"], true);
        assert_eq!(value["active_space"]["kind"], "sheet");
        assert!(value["report"]["register"].as_str().unwrap().starts_with("register FACTS 0"));
        assert_eq!(value["nearby"]["entities"][0]["a_um"], json!([0, 0]));
        assert_eq!(value["conventions"]["provided"], true);
        assert_eq!(value["project_notes"]["text"], "Remember the north arrow.");

        // context flags off => sections omitted
        let mut spec2 = spec.clone();
        spec2.context = crate::spec::ContextConfig::default();
        let value2 = build_context(&spec2, &plan_json(), Some(report), &ctx, &[]);
        assert!(value2.get("selection").is_none());
        assert!(value2.get("active_space").is_none());
        assert!(value2.get("nearby").is_none());
        assert!(value2.get("conventions").is_none());
        assert!(value2.get("report").is_some());
    }

    #[test]
    fn context_is_bounded_for_huge_inputs() {
        let spec = AgentSpec::from_value(&json!({
            "schema": "scarpa.agent/1", "id": "a", "name": "A", "version": 1,
            "model": {"provider": "mock", "model": "scripted"},
            "instructions": "x",
            "tools": {"commands": []},
            "permissions": {"read": true, "preview": true, "commit": "never"},
            "context": {"selection": true, "active_space": true, "report": true, "nearby": true, "conventions": true}
        }))
        .unwrap();
        // 200 layers, 80 sheets each with 40 viewports, 300 entities, huge report/conventions.
        let layers: Vec<Value> = (0..200).map(|i| json!({"name": format!("layer-{i}"), "visible": true, "locked": false})).collect();
        let sheets: Vec<Value> = (0..80)
            .map(|i| {
                let vps: Vec<Value> = (0..40).map(|j| json!({"id": format!("vp{j}"), "scale_denominator": 100, "center_um": [1,2], "width_um": 3, "height_um": 4, "model_center_um": [5,6], "rotation_mdeg": 0, "locked": false})).collect();
                json!({"id": format!("S{i}"), "name": "Sheet", "paper": {"width_um": 1, "height_um": 1}, "entities": [], "viewports": vps})
            })
            .collect();
        let entities: Vec<Value> = (0..300).map(|i| json!({"id": format!("e{i}"), "kind": "line", "layer": format!("layer-{}", i % 200), "state": "confirmed", "a_um": [0,0], "b_um": [i,0]})).collect();
        let big = json!({"schema": "scarpa.plan/1", "name": "huge", "paper": {"width_um": 1, "height_um": 1}, "next_id": 400, "layers": layers, "entities": entities, "sheets": sheets});
        let sel: Vec<String> = (0..64).map(|i| format!("e{i}")).collect();
        let ctx = SessionContext {
            selection: sel,
            active_space: Some("model".into()),
            conventions: Some("convention ".repeat(20_000)),
            notes: Some("note ".repeat(20_000)),
        };
        let report = format!("plan huge\n{}\nregister FACTS 0 / DERIVED 300\n", "length_um e1 1000.0\n".repeat(2000));
        let recent: Vec<ProposalSummary> = (0..20)
            .map(|i| ProposalSummary { id: format!("p-s-{i}"), agent_id: "a".into(), session: "s".into(), seq: i, state: crate::proposals::ProposalState::Pending, actor: "agent:a".into(), created_at: "ts".into(), command_count: 1, commands: vec!["drawing.line.create".into()], affected_ids: vec![format!("e{i}")], register: "r".into(), base_sha256: "x".into(), source: "tool".into() })
            .collect();
        let value = build_context(&spec, &big, Some(&report), &ctx, &recent);
        let text = render_context_bounded(&value, MAX_CONTEXT_BYTES);
        assert!(text.len() <= MAX_CONTEXT_BYTES, "context was {} bytes", text.len());
        let parsed: Value = serde_json::from_str(&text).unwrap();
        // bounded but still structured and honest about truncation
        assert!(parsed.get("plan").is_some() || parsed["context_truncated"] == true);
        assert_eq!(parsed["context_truncated"], true);
    }
}
