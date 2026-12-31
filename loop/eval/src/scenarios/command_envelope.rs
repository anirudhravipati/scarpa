//! Scenario 7 — `command_envelope_loop`:
//! drives the `scarpa.command/1` typed envelope (`scarpa-loop exec`) and the
//! new document commands on binary `.scarpa` plans: layer.create, drawing
//! line/polyline/arc/circle/text/create, move, erase, accept, trim.
//!
//! Covers preview zero side effects and predicted ids, preview/commit hash
//! equality, human/agent parity (byte-identical plans, actor only difference),
//! base_sha256 stale-revision refusal, strict envelope/arg/geometry errors,
//! CLI usage errors, existing/new command catalog shape, locked-layer blocks
//! (via a minimal SCMB fixture because this slice has no lock command),
//! erase/accept/trim semantics, and deterministic re-runs (identical stdout
//! JSON and byte-identical `.scarpa`).

use super::{
    check_register_for_plan, ensure, expect_intersections, export_plan_json, parse_plan_checked,
    read_scarpa_checked, report_of, run_plan_verb, ExpectIntersection, ScenarioCtx, Tool,
};
use crate::command::{
    is_sha256_hex, locked_layer_fixture_plan, make_envelope, parse_command_catalog_full,
    parse_command_result, result_without_actor, sha256_hex, CommandResultDoc, EXISTING_COMMANDS,
    EXPECTED_CATALOG_COUNT, EXPECTED_NEW_ARGS, NEW_COMMANDS,
};
use crate::geom::PointUm;
use crate::model::{
    check_accept_only, check_import_matches_sensed, check_shift, parse_sensed_str,
    validate_plan_doc, validate_sensed_doc, PlanDoc, PlanEntity, PlanLayer,
};
use crate::report::check_report_matches_plan;
use crate::runner::one_line_preview;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const LENGTH_TOL_UM: f64 = 0.01;
const AREA_TOL_UM2: f64 = 0.05;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn write_envelope(ctx: &mut ScenarioCtx, file: &str, env: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(env)
        .map_err(|e| format!("cannot serialize envelope {}: {}", file, e))?;
    ctx.write_text(file, &format!("{}\n", text))
}

fn write_envelope_with_sha(
    ctx: &mut ScenarioCtx,
    file: &str,
    mut env: Value,
    base_sha256: &str,
) -> Result<(), String> {
    let obj = env
        .as_object_mut()
        .ok_or_else(|| format!("internal: envelope {} is not an object", file))?;
    obj.insert("base_sha256".to_string(), json!(base_sha256));
    write_envelope(ctx, file, &env)
}

fn sha256_of_file(ctx: &ScenarioCtx, file: &str) -> Result<String, String> {
    Ok(sha256_hex(&ctx.read_bytes(file)?))
}

fn dir_file_names(dir: &Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let entries =
        fs::read_dir(dir).map_err(|e| format!("cannot list {}: {}", dir.display(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot read dir entry: {}", e))?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

fn sorted_ids(ids: &[String]) -> Vec<String> {
    let mut v = ids.to_vec();
    v.sort();
    v
}

fn affected_equals(doc: &CommandResultDoc, expected: &[&str]) -> Result<(), String> {
    let want: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
    ensure(
        doc.change.affected_ids == want,
        format!(
            "{} change.affected_ids = {:?}, expected {:?}",
            doc.name, doc.change.affected_ids, want
        ),
    )
}

fn affected_set_equals(doc: &CommandResultDoc, expected: &[&str]) -> Result<(), String> {
    let want: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
    ensure(
        sorted_ids(&doc.change.affected_ids) == sorted_ids(&want),
        format!(
            "{} change.affected_ids = {:?}, expected set {:?}",
            doc.name, doc.change.affected_ids, want
        ),
    )
}

/// Check the common result envelope fields, hashes, register and arg echo.
#[allow(clippy::too_many_arguments)]
fn check_result_matches(
    doc: &CommandResultDoc,
    name: &str,
    version: i64,
    actor_kind: &str,
    actor_id: &str,
    mode: &str,
    args: &Value,
    before_sha: &str,
    after_sha: Option<&str>,
    expected_proposed: i64,
) -> Result<(), String> {
    ensure(
        doc.name == name,
        format!("result name `{}` != expected `{}`", doc.name, name),
    )?;
    ensure(
        doc.version == version,
        format!("result version {} != expected {}", doc.version, version),
    )?;
    ensure(
        doc.actor.kind == actor_kind && doc.actor.id == actor_id,
        format!(
            "result actor {{kind:{}, id:{}}} != expected {{kind:{}, id:{}}}",
            doc.actor.kind, doc.actor.id, actor_kind, actor_id
        ),
    )?;
    ensure(
        doc.mode == mode,
        format!("result mode `{}` != expected `{}`", doc.mode, mode),
    )?;
    ensure(
        doc.change.command == name,
        format!(
            "change.command `{}` != expected `{}`",
            doc.change.command, name
        ),
    )?;
    ensure(
        doc.change.args == *args,
        format!(
            "change.args {} != submitted args {}",
            doc.change.args, args
        ),
    )?;
    ensure(
        doc.change.actor.kind == actor_kind && doc.change.actor.id == actor_id,
        format!(
            "change.actor {{kind:{}, id:{}}} != expected {{kind:{}, id:{}}}",
            doc.change.actor.kind, doc.change.actor.id, actor_kind, actor_id
        ),
    )?;
    ensure(
        doc.change.mode == mode,
        format!(
            "change.mode `{}` != expected `{}`",
            doc.change.mode, mode
        ),
    )?;
    ensure(
        doc.change.before_sha256 == before_sha,
        format!(
            "change.before_sha256 {} != input sha256 {}",
            doc.change.before_sha256, before_sha
        ),
    )?;
    match after_sha {
        Some(expected_after) => {
            ensure(
                doc.change.after_sha256 == expected_after,
                format!(
                    "change.after_sha256 {} != output sha256 {}",
                    doc.change.after_sha256, expected_after
                ),
            )?;
        }
        None => {
            ensure(
                is_sha256_hex(&doc.change.after_sha256),
                format!(
                    "change.after_sha256 `{}` is not a 64-char lowercase hex sha256",
                    doc.change.after_sha256
                ),
            )?;
            ensure(
                doc.change.after_sha256 != doc.change.before_sha256,
                format!(
                    "preview change.after_sha256 equals before_sha256 {} despite creating geometry",
                    doc.change.before_sha256
                ),
            )?;
        }
    }
    crate::command::validate_result_register(&doc.register, expected_proposed)?;
    Ok(())
}

fn check_xy(p: Option<PointUm>, xy: (i64, i64), what: &str) -> Result<(), String> {
    let p = p.ok_or_else(|| format!("{} is missing", what))?;
    ensure(
        (p.x - xy.0 as f64).abs() <= 1e-9 && (p.y - xy.1 as f64).abs() <= 1e-9,
        format!(
            "{} = ({}, {}), expected ({}, {})",
            what, p.x, p.y, xy.0, xy.1
        ),
    )
}

fn check_created_plan_delta(
    before: &PlanDoc,
    after: &PlanDoc,
    id: &str,
    kind: &str,
    layer: &str,
    geom: &dyn Fn(&PlanEntity) -> Result<(), String>,
) -> Result<(), String> {
    ensure(
        before.name == after.name
            && before.paper_width_um == after.paper_width_um
            && before.paper_height_um == after.paper_height_um
            && before.layers == after.layers
            && before.sheets == after.sheets,
        "creating an entity changed plan name/paper/layers/sheets",
    )?;
    ensure(
        after.next_id == before.next_id + 1,
        format!(
            "creating {} should advance next_id from {} to {}, got {}",
            id, before.next_id, before.next_id + 1, after.next_id
        ),
    )?;
    ensure(
        after.entities.len() == before.entities.len() + 1,
        format!(
            "creating {} should add exactly 1 entity ({} -> {}), got {}",
            id,
            before.entities.len(),
            before.entities.len() + 1,
            after.entities.len()
        ),
    )?;
    for b in &before.entities {
        let a = after
            .entity(&b.id)
            .ok_or_else(|| format!("creating {} removed existing entity {}", id, b.id))?;
        ensure(
            a == b,
            format!("creating {} changed existing entity {}", id, b.id),
        )?;
    }
    let new_entities: Vec<&PlanEntity> = after
        .entities
        .iter()
        .filter(|e| before.entity(&e.id).is_none())
        .collect();
    ensure(
        new_entities.len() == 1,
        format!("expected exactly 1 new entity, found {}", new_entities.len()),
    )?;
    let n = new_entities[0];
    ensure(n.id == id, format!("new entity id `{}` != expected `{}`", n.id, id))?;
    ensure(
        n.kind == kind,
        format!("new entity {} kind `{}` != `{}`", id, n.kind, kind),
    )?;
    ensure(
        n.layer == layer,
        format!("new entity {} layer `{}` != `{}`", id, n.layer, layer),
    )?;
    ensure(
        n.state == "confirmed",
        format!("new entity {} state `{}` != confirmed", id, n.state),
    )?;
    ensure(
        n.provenance == "declared",
        format!(
            "new entity {} provenance `{}` != declared",
            id, n.provenance
        ),
    )?;
    ensure(
        n.sensed_id == "",
        format!("new entity {} sensed_id `{}` != empty", id, n.sensed_id),
    )?;
    ensure(
        (n.residual_um - 0.0).abs() <= 1e-9,
        format!("new entity {} residual_um {} != 0.0", id, n.residual_um),
    )?;
    ensure(
        (n.confidence - 1.0).abs() <= 1e-9,
        format!("new entity {} confidence {} != 1.0", id, n.confidence),
    )?;
    geom(n)
}

#[allow(clippy::too_many_arguments)]
fn commit_new_entity(
    ctx: &mut ScenarioCtx,
    in_plan: &str,
    in_json: &str,
    out_plan: &str,
    out_json: &str,
    envelope_file: &str,
    expected_name: &str,
    version: i64,
    actor_kind: &str,
    actor_id: &str,
    args: &Value,
    expected_id: &str,
    kind: &str,
    layer: &str,
    geom: &dyn Fn(&PlanEntity) -> Result<(), String>,
) -> Result<CommandResultDoc, String> {
    let before = parse_plan_checked(ctx, in_json)?;
    let input_bytes = ctx.read_bytes(in_plan)?;
    let input_sha = sha256_hex(&input_bytes);
    let out = ctx.run_cli_ok(Tool::Loop, &["exec", in_plan, envelope_file, "--out", out_plan])?;
    let doc = parse_command_result(&out.stdout)?;
    let out_bytes = ctx.read_bytes(out_plan)?;
    let out_sha = sha256_hex(&out_bytes);
    read_scarpa_checked(ctx, out_plan)?;
    ensure(
        ctx.read_bytes(in_plan)? == input_bytes,
        format!("commit modified its input plan {}", in_plan),
    )?;
    check_result_matches(
        &doc,
        expected_name,
        version,
        actor_kind,
        actor_id,
        "commit",
        args,
        &input_sha,
        Some(&out_sha),
        before.counts().proposed,
    )?;
    ensure(
        doc.result.get("entity_id").and_then(|v| v.as_str()) == Some(expected_id),
        format!(
            "result.entity_id = {:?}, expected `{}`",
            doc.result.get("entity_id"),
            expected_id
        ),
    )?;
    affected_equals(&doc, &[expected_id])?;
    let after = export_plan_json(ctx, out_plan, out_json)?;
    check_created_plan_delta(&before, &after, expected_id, kind, layer, geom)?;
    Ok(doc)
}

#[allow(clippy::too_many_arguments)]
fn commit_layer(
    ctx: &mut ScenarioCtx,
    in_plan: &str,
    in_json: &str,
    out_plan: &str,
    out_json: &str,
    envelope_file: &str,
    actor_kind: &str,
    actor_id: &str,
    args: &Value,
    expected_layer: &PlanLayer,
) -> Result<CommandResultDoc, String> {
    let before = parse_plan_checked(ctx, in_json)?;
    let input_bytes = ctx.read_bytes(in_plan)?;
    let input_sha = sha256_hex(&input_bytes);
    let out = ctx.run_cli_ok(Tool::Loop, &["exec", in_plan, envelope_file, "--out", out_plan])?;
    let doc = parse_command_result(&out.stdout)?;
    let out_bytes = ctx.read_bytes(out_plan)?;
    let out_sha = sha256_hex(&out_bytes);
    read_scarpa_checked(ctx, out_plan)?;
    ensure(
        ctx.read_bytes(in_plan)? == input_bytes,
        format!("layer.create commit modified its input plan {}", in_plan),
    )?;
    check_result_matches(
        &doc,
        "layer.create",
        1,
        actor_kind,
        actor_id,
        "commit",
        args,
        &input_sha,
        Some(&out_sha),
        before.counts().proposed,
    )?;
    let after = export_plan_json(ctx, out_plan, out_json)?;
    ensure(
        after.name == before.name
            && after.paper_width_um == before.paper_width_um
            && after.paper_height_um == before.paper_height_um
            && after.next_id == before.next_id
            && after.entities == before.entities
            && after.sheets == before.sheets,
        "layer.create changed plan header/entities/sheets/next_id",
    )?;
    ensure(
        after.layers.len() == before.layers.len() + 1,
        format!(
            "layer.create should append exactly 1 layer ({} -> {}), got {}",
            before.layers.len(),
            before.layers.len() + 1,
            after.layers.len()
        ),
    )?;
    ensure(
        after.layers[..before.layers.len()] == before.layers[..],
        "layer.create changed existing layers",
    )?;
    let added = after.layers.last().unwrap();
    ensure(
        added == expected_layer,
        format!(
            "layer.create added {:?}, expected {:?}",
            added, expected_layer
        ),
    )?;
    Ok(doc)
}

#[allow(clippy::too_many_arguments)]
fn commit_move(
    ctx: &mut ScenarioCtx,
    in_plan: &str,
    in_json: &str,
    out_plan: &str,
    out_json: &str,
    envelope_file: &str,
    id: &str,
    dx: i64,
    dy: i64,
    actor_kind: &str,
    actor_id: &str,
) -> Result<CommandResultDoc, String> {
    let before = parse_plan_checked(ctx, in_json)?;
    let input_bytes = ctx.read_bytes(in_plan)?;
    let input_sha = sha256_hex(&input_bytes);
    let args = json!({"id": id, "dx_um": dx, "dy_um": dy});
    let out = ctx.run_cli_ok(Tool::Loop, &["exec", in_plan, envelope_file, "--out", out_plan])?;
    let doc = parse_command_result(&out.stdout)?;
    let out_bytes = ctx.read_bytes(out_plan)?;
    let out_sha = sha256_hex(&out_bytes);
    read_scarpa_checked(ctx, out_plan)?;
    ensure(
        ctx.read_bytes(in_plan)? == input_bytes,
        format!("move commit modified its input plan {}", in_plan),
    )?;
    check_result_matches(
        &doc,
        "drawing.move",
        1,
        actor_kind,
        actor_id,
        "commit",
        &args,
        &input_sha,
        Some(&out_sha),
        before.counts().proposed,
    )?;
    affected_equals(&doc, &[id])?;
    let after = export_plan_json(ctx, out_plan, out_json)?;
    check_shift(&before, &after, id, dx as f64, dy as f64)?;
    Ok(doc)
}

#[allow(clippy::too_many_arguments)]
fn commit_erase(
    ctx: &mut ScenarioCtx,
    in_plan: &str,
    in_json: &str,
    out_plan: &str,
    out_json: &str,
    envelope_file: &str,
    id: &str,
    actor_kind: &str,
    actor_id: &str,
) -> Result<PlanDoc, String> {
    let before = parse_plan_checked(ctx, in_json)?;
    let input_bytes = ctx.read_bytes(in_plan)?;
    let input_sha = sha256_hex(&input_bytes);
    let args = json!({"id": id});
    let out = ctx.run_cli_ok(Tool::Loop, &["exec", in_plan, envelope_file, "--out", out_plan])?;
    let doc = parse_command_result(&out.stdout)?;
    let out_bytes = ctx.read_bytes(out_plan)?;
    let out_sha = sha256_hex(&out_bytes);
    read_scarpa_checked(ctx, out_plan)?;
    ensure(
        ctx.read_bytes(in_plan)? == input_bytes,
        format!("erase commit modified its input plan {}", in_plan),
    )?;
    check_result_matches(
        &doc,
        "drawing.erase",
        1,
        actor_kind,
        actor_id,
        "commit",
        &args,
        &input_sha,
        Some(&out_sha),
        before.counts().proposed.saturating_sub(
            before
                .entity(id)
                .map(|e| if e.state == "proposed" { 1 } else { 0 })
                .unwrap_or(0),
        ),
    )?;
    affected_equals(&doc, &[id])?;
    let after = export_plan_json(ctx, out_plan, out_json)?;
    ensure(
        before.name == after.name
            && before.paper_width_um == after.paper_width_um
            && before.paper_height_um == after.paper_height_um
            && before.layers == after.layers
            && before.sheets == after.sheets
            && before.next_id == after.next_id,
        "erase changed plan header/layers/sheets/next_id",
    )?;
    let expected: Vec<&PlanEntity> = before.entities.iter().filter(|e| e.id != id).collect();
    let actual: Vec<&PlanEntity> = after.entities.iter().collect();
    ensure(
        expected == actual,
        format!(
            "erase {} changed/removed other entities: expected outstanding {:?}, got {:?}",
            id,
            expected.iter().map(|e| &e.id).collect::<Vec<_>>(),
            actual.iter().map(|e| &e.id).collect::<Vec<_>>()
        ),
    )?;
    ensure(
        after.entity(id).is_none(),
        format!("erase {} left the entity in the plan", id),
    )?;
    Ok(after)
}

#[allow(clippy::too_many_arguments)]
fn commit_accept(
    ctx: &mut ScenarioCtx,
    in_plan: &str,
    in_json: &str,
    out_plan: &str,
    out_json: &str,
    envelope_file: &str,
    args: &Value,
    actor_kind: &str,
    actor_id: &str,
    exact_affected: Option<&[&str]>,
) -> Result<(CommandResultDoc, PlanDoc), String> {
    let before = parse_plan_checked(ctx, in_json)?;
    let input_bytes = ctx.read_bytes(in_plan)?;
    let input_sha = sha256_hex(&input_bytes);
    let out = ctx.run_cli_ok(Tool::Loop, &["exec", in_plan, envelope_file, "--out", out_plan])?;
    let doc = parse_command_result(&out.stdout)?;
    let out_bytes = ctx.read_bytes(out_plan)?;
    let out_sha = sha256_hex(&out_bytes);
    read_scarpa_checked(ctx, out_plan)?;
    ensure(
        ctx.read_bytes(in_plan)? == input_bytes,
        format!("accept commit modified its input plan {}", in_plan),
    )?;
    check_result_matches(
        &doc,
        "drawing.accept",
        1,
        actor_kind,
        actor_id,
        "commit",
        args,
        &input_sha,
        Some(&out_sha),
        0,
    )?;
    if let Some(expected) = exact_affected {
        affected_set_equals(&doc, expected)?;
    }
    let after = export_plan_json(ctx, out_plan, out_json)?;
    check_accept_only(&before, &after)?;
    ensure(
        after.entities.iter().all(|e| e.state == "confirmed"),
        "accept left a proposed entity in the plan",
    )?;
    Ok((doc, after))
}

fn expect_exec_typed_failure(
    ctx: &mut ScenarioCtx,
    plan: &str,
    cmd_file: &str,
    out_file: &str,
    label: &str,
    reason_any: &[&str],
) -> Result<String, String> {
    let input_before = ctx.read_bytes(plan)?;
    let out_path = ctx.path(out_file);
    ensure(
        !out_path.exists(),
        format!("{}: output path {} unexpectedly pre-exists", label, out_file),
    )?;
    let out = ctx.run_cli(Tool::Loop, &["exec", plan, cmd_file, "--out", out_file])?;
    if out.code != Some(1) {
        return Err(format!(
            "{}: expected exit 1, got {}; stderr: {}; stdout: {}",
            label,
            out.exit_description(),
            one_line_preview(&out.stderr),
            one_line_preview(&out.stdout)
        ));
    }
    ensure(
        !out_path.exists(),
        format!(
            "{}: failed exec still produced output file {} (contract: no output on failure)",
            label, out_file
        ),
    )?;
    ensure(
        out.stdout.trim().is_empty(),
        format!(
            "{}: failed exec printed stdout: {}",
            label,
            one_line_preview(&out.stdout)
        ),
    )?;
    let stderr = out.stderr.replace("\r\n", "\n");
    let line = stderr
        .lines()
        .find(|l| l.contains("scarpa-loop for "))
        .ok_or_else(|| {
            format!(
                "{}: stderr lacks typed diagnostic `scarpa-loop for <path>: <reason>`: {}",
                label,
                one_line_preview(&out.stderr)
            )
        })?;
    let idx = line.find("scarpa-loop for ").unwrap();
    let rest = &line[idx + "scarpa-loop for ".len()..];
    let (path_part, reason_part) = rest.split_once(':').ok_or_else(|| {
        format!(
            "{}: typed diagnostic lacks `: <reason>`: {}",
            label,
            one_line_preview(&out.stderr)
        )
    })?;
    let path_part = path_part.trim();
    ensure(
        path_part == plan || path_part == cmd_file,
        format!(
            "{}: typed diagnostic path `{}` names neither plan {} nor envelope {}",
            label, path_part, plan, cmd_file
        ),
    )?;
    let reason = reason_part.trim();
    ensure(
        !reason.is_empty(),
        format!("{}: typed diagnostic has empty reason: {}", label, line),
    )?;
    let lower = reason.to_ascii_lowercase();
    ensure(
        !reason_any.is_empty()
            && reason_any
                .iter()
                .any(|frag| lower.contains(&frag.to_ascii_lowercase())),
        format!(
            "{}: reason `{}` does not contain any of {:?}",
            label, reason, reason_any
        ),
    )?;
    ensure(
        ctx.read_bytes(plan)? == input_before,
        format!("{}: failed exec modified input plan {}", label, plan),
    )?;
    Ok(reason.to_string())
}

fn expect_usage_failure(
    ctx: &mut ScenarioCtx,
    plan: &str,
    cmd_file: &str,
    extra: &[&str],
    out_file: Option<&str>,
    label: &str,
) -> Result<(), String> {
    let input_before = ctx.read_bytes(plan)?;
    if let Some(out) = out_file {
        ensure(
            !ctx.path(out).exists(),
            format!("{}: output {} unexpectedly pre-exists", label, out),
        )?;
    }
    let mut args: Vec<&str> = vec!["exec", plan, cmd_file];
    args.extend_from_slice(extra);
    let out = ctx.run_cli(Tool::Loop, &args)?;
    ensure(
        out.code == Some(2),
        format!(
            "{}: expected usage exit 2, got {}; stderr: {}; stdout: {}",
            label,
            out.exit_description(),
            one_line_preview(&out.stderr),
            one_line_preview(&out.stdout)
        ),
    )?;
    if let Some(out) = out_file {
        ensure(
            !ctx.path(out).exists(),
            format!("{}: usage failure wrote output {}", label, out),
        )?;
    }
    ensure(
        !out.stderr.trim().is_empty(),
        format!("{}: usage failure (exit 2) printed no stderr diagnostic", label),
    )?;
    ensure(
        ctx.read_bytes(plan)? == input_before,
        format!("{}: usage failure modified input plan {}", label, plan),
    )?;
    Ok(())
}

fn base_sensed_json() -> String {
    let doc = json!({
        "schema": "scarpa.sensed/1",
        "source": { "kind": "synthetic", "name": "command-envelope-fixture", "sha256": "" },
        "paper": {
            "width_um": 420000,
            "height_um": 297000,
            "calibration": "known",
            "note": "harness-declared A3 paper for command envelope scenario"
        },
        "entities": [{
            "sensed_id": "s1",
            "kind": "line",
            "layer": "0",
            "a_um": [10000, 20000],
            "b_um": [110000, 20000],
            "residual_um": 0.0,
            "confidence": 1.0
        }]
    });
    serde_json::to_string_pretty(&doc).expect("serialize base sensed fixture")
}

// ---------------------------------------------------------------------------
// Scenario
// ---------------------------------------------------------------------------

pub fn run(ctx: &mut ScenarioCtx) {
    let mut preview_predicted_id = String::new();
    let mut preview_after_sha = String::new();
    let mut base_sha = String::new();

    // 1. Base plan from a small sensed JSON via the CLI import-sensed verb.
    ctx.run_step("setup.base_plan", |ctx| {
        let text = base_sensed_json();
        ctx.write_text("base.sensed.json", &text)?;
        let sensed = parse_sensed_str(&text)?;
        validate_sensed_doc(&sensed)?;
        run_plan_verb(
            ctx,
            &["import-sensed", "base.sensed.json", "base.scarpa"],
            "base.scarpa",
            "base.rerun.scarpa",
        )?;
        let plan = export_plan_json(ctx, "base.scarpa", "base.json")?;
        read_scarpa_checked(ctx, "base.scarpa")?;
        check_import_matches_sensed(&plan, &sensed)?;
        ensure(
            plan.entities.len() == 1
                && plan.entities[0].id == "e1"
                && plan.entities[0].state == "proposed"
                && plan.next_id == 2,
            format!(
                "base import expected one proposed e1 and next_id 2, got {:?} next_id={}",
                plan.entities.iter().map(|e| &e.id).collect::<Vec<_>>(),
                plan.next_id
            ),
        )?;
        let rep = report_of(ctx, "base.scarpa")?;
        check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 1)?;
        Ok(())
    });

    // 2. layer.create via exec: default style `walls`, then a custom-styled layer.
    ctx.run_step("exec.layer_create", |ctx| {
        let args = json!({"name": "walls"});
        let env = make_envelope("layer.create", 1, "script", "setup-script", "commit", args.clone());
        write_envelope(ctx, "layer-walls.json", &env)?;
        let expected = PlanLayer {
            name: "walls".to_string(),
            color: "#1B222A".to_string(),
            lineweight_mm: 0.25,
            linetype: "continuous".to_string(),
            visible: true,
            locked: false,
        };
        let doc = commit_layer(
            ctx,
            "base.scarpa",
            "base.json",
            "with-walls.scarpa",
            "with-walls.json",
            "layer-walls.json",
            "script",
            "setup-script",
            &args,
            &expected,
        )?;
        ensure(
            doc.result.is_object(),
            "layer.create result must be a JSON object",
        )?;

        let style_args = json!({
            "name": "annotation",
            "color": "#FF3B30",
            "lineweight_mm": 0.5,
            "linetype": "dashed"
        });
        let style_env = make_envelope(
            "layer.create",
            1,
            "human",
            "architect",
            "commit",
            style_args.clone(),
        );
        write_envelope(ctx, "layer-annotation.json", &style_env)?;
        let style_expected = PlanLayer {
            name: "annotation".to_string(),
            color: "#FF3B30".to_string(),
            lineweight_mm: 0.5,
            linetype: "dashed".to_string(),
            visible: true,
            locked: false,
        };
        commit_layer(
            ctx,
            "with-walls.scarpa",
            "with-walls.json",
            "with-layers.scarpa",
            "with-layers.json",
            "layer-annotation.json",
            "human",
            "architect",
            &style_args,
            &style_expected,
        )?;
        Ok(())
    });

    // 3. Preview drawing.line.create: exit 0, typed result, predicted id,
    //    zero side effects (no OUT, input bytes unchanged, no new files).
    ctx.run_step("exec.preview_line_create", |ctx| {
        let args = json!({"layer": "walls", "a_um": [20000, 60000], "b_um": [120000, 60000]});
        let env = make_envelope(
            "drawing.line.create",
            1,
            "human",
            "architect",
            "commit",
            args.clone(),
        );
        write_envelope(ctx, "line-create.json", &env)?;
        let input_bytes = ctx.read_bytes("with-walls.scarpa")?;
        base_sha = sha256_hex(&input_bytes);
        let files_before = dir_file_names(&ctx.dir)?;
        let out = ctx.run_cli_ok(
            Tool::Loop,
            &["exec", "with-walls.scarpa", "line-create.json", "--preview"],
        )?;
        let files_after = dir_file_names(&ctx.dir)?;
        ensure(
            files_before == files_after,
            format!(
                "preview created/removed files: before={:?} after={:?}",
                files_before, files_after
            ),
        )?;
        ensure(
            ctx.read_bytes("with-walls.scarpa")? == input_bytes,
            "preview modified the input .scarpa bytes",
        )?;
        ensure(
            sha256_of_file(ctx, "with-walls.scarpa")? == base_sha,
            "preview changed the input .scarpa sha256",
        )?;
        let doc = parse_command_result(&out.stdout)?;
        check_result_matches(
            &doc,
            "drawing.line.create",
            1,
            "human",
            "architect",
            "preview",
            &args,
            &base_sha,
            None,
            1,
        )?;
        ensure(
            doc.change.after_sha256 != base_sha && is_sha256_hex(&doc.change.after_sha256),
            format!(
                "preview after_sha256 `{}` must be a different 64-hex candidate hash",
                doc.change.after_sha256
            ),
        )?;
        ensure(
            doc.result.get("entity_id").and_then(|v| v.as_str()) == Some("e2"),
            format!(
                "preview predicted entity_id = {:?}, expected `e2`",
                doc.result.get("entity_id")
            ),
        )?;
        affected_equals(&doc, &["e2"])?;
        preview_predicted_id = "e2".to_string();
        preview_after_sha = doc.change.after_sha256.clone();
        ctx.note(format!(
            "preview line.create: predicted {}, before_sha256={} after_sha256={} (input unchanged, no files)",
            preview_predicted_id, base_sha, preview_after_sha
        ));
        Ok(())
    });

    // 4. Commit the same envelope --out: predicted id equals created id, state
    //    changes, actor/hashes/register present, preview hash equals commit hash.
    ctx.run_step("exec.commit_matches_preview", |ctx| {
        let args = json!({"layer": "walls", "a_um": [20000, 60000], "b_um": [120000, 60000]});
        let out = ctx.run_cli_ok(
            Tool::Loop,
            &[
                "exec",
                "with-walls.scarpa",
                "line-create.json",
                "--out",
                "step-line.scarpa",
            ],
        )?;
        let doc = parse_command_result(&out.stdout)?;
        let out_bytes = ctx.read_bytes("step-line.scarpa")?;
        let out_sha = sha256_hex(&out_bytes);
        read_scarpa_checked(ctx, "step-line.scarpa")?;
        check_result_matches(
            &doc,
            "drawing.line.create",
            1,
            "human",
            "architect",
            "commit",
            &args,
            &base_sha,
            Some(&out_sha),
            1,
        )?;
        ensure(
            doc.result.get("entity_id").and_then(|v| v.as_str()) == Some(preview_predicted_id.as_str()),
            format!(
                "commit entity_id {:?} != preview predicted `{}`",
                doc.result.get("entity_id"),
                preview_predicted_id
            ),
        )?;
        affected_equals(&doc, &[preview_predicted_id.as_str()])?;
        ensure(
            preview_after_sha == out_sha,
            format!(
                "preview after_sha256 {} != committed output sha256 {} (candidate bytes differ)",
                preview_after_sha, out_sha
            ),
        )?;
        ensure(
            out_sha != base_sha,
            "commit output bytes identical to input despite new line",
        )?;
        let before = parse_plan_checked(ctx, "with-walls.json")?;
        let after = export_plan_json(ctx, "step-line.scarpa", "step-line.json")?;
        check_created_plan_delta(
            &before,
            &after,
            &preview_predicted_id,
            "line",
            "walls",
            &|e| {
                check_xy(e.a_um, (20000, 60000), "line a_um")?;
                check_xy(e.b_um, (120000, 60000), "line b_um")
            },
        )?;
        let rep = report_of(ctx, "step-line.scarpa")?;
        check_report_matches_plan(&rep, &after)?;
        check_register_for_plan(&rep, 1)?;
        ctx.note(format!(
            "commit line.create: id={} created, preview hash == commit hash == {}",
            preview_predicted_id, out_sha
        ));
        Ok(())
    });

    // 5. Human vs agent parity: same starting plan + same args differ only in
    //    actor; output .scarpa and exported JSON are byte-identical.
    ctx.run_step("exec.human_agent_parity", |ctx| {
        let args = json!({"layer": "walls", "a_um": [50000, 90000], "b_um": [150000, 90000]});
        let human = make_envelope(
            "drawing.line.create",
            1,
            "human",
            "architect",
            "commit",
            args.clone(),
        );
        let agent = make_envelope(
            "drawing.line.create",
            1,
            "agent",
            "agent-42",
            "commit",
            args.clone(),
        );
        write_envelope(ctx, "parity-human.json", &human)?;
        write_envelope(ctx, "parity-agent.json", &agent)?;
        let input_bytes = ctx.read_bytes("with-walls.scarpa")?;
        let input_sha = sha256_hex(&input_bytes);
        let out_h = ctx.run_cli_ok(
            Tool::Loop,
            &[
                "exec",
                "with-walls.scarpa",
                "parity-human.json",
                "--out",
                "parity-human.scarpa",
            ],
        )?;
        let out_a = ctx.run_cli_ok(
            Tool::Loop,
            &[
                "exec",
                "with-walls.scarpa",
                "parity-agent.json",
                "--out",
                "parity-agent.scarpa",
            ],
        )?;
        let doc_h = parse_command_result(&out_h.stdout)?;
        let doc_a = parse_command_result(&out_a.stdout)?;
        let bytes_h = ctx.read_bytes("parity-human.scarpa")?;
        let bytes_a = ctx.read_bytes("parity-agent.scarpa")?;
        read_scarpa_checked(ctx, "parity-human.scarpa")?;
        read_scarpa_checked(ctx, "parity-agent.scarpa")?;
        let sha_h = sha256_hex(&bytes_h);
        let sha_a = sha256_hex(&bytes_a);
        check_result_matches(
            &doc_h,
            "drawing.line.create",
            1,
            "human",
            "architect",
            "commit",
            &args,
            &input_sha,
            Some(&sha_h),
            1,
        )?;
        check_result_matches(
            &doc_a,
            "drawing.line.create",
            1,
            "agent",
            "agent-42",
            "commit",
            &args,
            &input_sha,
            Some(&sha_a),
            1,
        )?;
        ensure(
            doc_h.actor != doc_a.actor && doc_h.change.actor != doc_a.change.actor,
            "human and agent results must record different actors",
        )?;
        ensure(
            bytes_h == bytes_a,
            format!(
                "human and agent outputs differ ({} vs {} bytes) for the same command",
                bytes_h.len(),
                bytes_a.len()
            ),
        )?;
        let masked_h = result_without_actor(&doc_h)?;
        let masked_a = result_without_actor(&doc_a)?;
        ensure(
            masked_h == masked_a,
            format!(
                "human/agent results differ outside actor fields: human={} agent={}",
                masked_h, masked_a
            ),
        )?;
        let _ = export_plan_json(ctx, "parity-human.scarpa", "parity-human.plan.json")?;
        let _ = export_plan_json(ctx, "parity-agent.scarpa", "parity-agent.plan.json")?;
        let json_h = ctx.read_bytes("parity-human.plan.json")?;
        let json_a = ctx.read_bytes("parity-agent.plan.json")?;
        ensure(
            json_h == json_a,
            "human and agent export-json debug views differ",
        )?;
        let before = parse_plan_checked(ctx, "with-walls.json")?;
        let plan = crate::model::parse_plan_str(std::str::from_utf8(&json_h).unwrap())?;
        validate_plan_doc(&plan)?;
        check_created_plan_delta(
            &before,
            &plan,
            "e2",
            "line",
            "walls",
            &|e| {
                check_xy(e.a_um, (50000, 90000), "parity line a_um")?;
                check_xy(e.b_um, (150000, 90000), "parity line b_um")
            },
        )?;
        ctx.note(format!(
            "human/agent parity: both outputs {} bytes, identical .scarpa and export JSON; only actor differs",
            bytes_h.len()
        ));
        Ok(())
    });

    // 6. drawing.polyline.create via exec (default closed=false, agent actor).
    ctx.run_step("exec.create_polyline", |ctx| {
        let args = json!({
            "layer": "walls",
            "points_um": [[10000, 100000], [50000, 100000], [50000, 140000]]
        });
        let env = make_envelope(
            "drawing.polyline.create",
            1,
            "agent",
            "agent-poly-1",
            "commit",
            args.clone(),
        );
        write_envelope(ctx, "poly-create.json", &env)?;
        commit_new_entity(
            ctx,
            "step-line.scarpa",
            "step-line.json",
            "draw-poly.scarpa",
            "draw-poly.json",
            "poly-create.json",
            "drawing.polyline.create",
            1,
            "agent",
            "agent-poly-1",
            &args,
            "e3",
            "polyline",
            "walls",
            &|e| {
                let want = [(10000, 100000), (50000, 100000), (50000, 140000)];
                ensure(
                    e.points_um.len() == want.len(),
                    format!("polyline point count {} != {}", e.points_um.len(), want.len()),
                )?;
                for (i, xy) in want.iter().enumerate() {
                    check_xy(Some(e.points_um[i]), *xy, &format!("polyline point[{}]", i))?;
                }
                ensure(
                    e.closed == Some(false),
                    format!("polyline closed = {:?}, expected default false", e.closed),
                )
            },
        )?;
        Ok(())
    });

    // 7. drawing.arc.create via exec (script actor).
    ctx.run_step("exec.create_arc", |ctx| {
        let args = json!({
            "layer": "walls",
            "center_um": [250000, 100000],
            "radius_um": 20000,
            "start_mdeg": 0,
            "sweep_mdeg": 90000
        });
        let env = make_envelope(
            "drawing.arc.create",
            1,
            "script",
            "script-arc-1",
            "commit",
            args.clone(),
        );
        write_envelope(ctx, "arc-create.json", &env)?;
        commit_new_entity(
            ctx,
            "draw-poly.scarpa",
            "draw-poly.json",
            "draw-arc.scarpa",
            "draw-arc.json",
            "arc-create.json",
            "drawing.arc.create",
            1,
            "script",
            "script-arc-1",
            &args,
            "e4",
            "arc",
            "walls",
            &|e| {
                check_xy(e.center_um, (250000, 100000), "arc center_um")?;
                ensure(
                    e.radius_um == Some(20000.0),
                    format!("arc radius_um = {:?}, expected 20000", e.radius_um),
                )?;
                ensure(
                    e.start_mdeg == Some(0.0),
                    format!("arc start_mdeg = {:?}, expected 0", e.start_mdeg),
                )?;
                ensure(
                    e.sweep_mdeg == Some(90000.0),
                    format!("arc sweep_mdeg = {:?}, expected 90000", e.sweep_mdeg),
                )
            },
        )?;
        Ok(())
    });

    // 8. drawing.circle.create via exec (human actor).
    ctx.run_step("exec.create_circle", |ctx| {
        let args = json!({
            "layer": "walls",
            "center_um": [300000, 100000],
            "radius_um": 15000
        });
        let env = make_envelope(
            "drawing.circle.create",
            1,
            "human",
            "surveyor",
            "commit",
            args.clone(),
        );
        write_envelope(ctx, "circle-create.json", &env)?;
        commit_new_entity(
            ctx,
            "draw-arc.scarpa",
            "draw-arc.json",
            "draw-circle.scarpa",
            "draw-circle.json",
            "circle-create.json",
            "drawing.circle.create",
            1,
            "human",
            "surveyor",
            &args,
            "e5",
            "circle",
            "walls",
            &|e| {
                check_xy(e.center_um, (300000, 100000), "circle center_um")?;
                ensure(
                    e.radius_um == Some(15000.0),
                    format!("circle radius_um = {:?}, expected 15000", e.radius_um),
                )
            },
        )?;
        Ok(())
    });

    // 9. drawing.text.create via exec (agent actor, default rotation 0).
    ctx.run_step("exec.create_text", |ctx| {
        let args = json!({
            "layer": "walls",
            "position_um": [10000, 200000],
            "height_um": 3500,
            "text": "KITCHEN"
        });
        let env = make_envelope(
            "drawing.text.create",
            1,
            "agent",
            "agent-text-1",
            "commit",
            args.clone(),
        );
        write_envelope(ctx, "text-create.json", &env)?;
        commit_new_entity(
            ctx,
            "draw-circle.scarpa",
            "draw-circle.json",
            "draw-text.scarpa",
            "draw-text.json",
            "text-create.json",
            "drawing.text.create",
            1,
            "agent",
            "agent-text-1",
            &args,
            "e6",
            "text",
            "walls",
            &|e| {
                check_xy(e.position_um, (10000, 200000), "text position_um")?;
                ensure(
                    e.height_um == Some(3500.0),
                    format!("text height_um = {:?}, expected 3500", e.height_um),
                )?;
                ensure(
                    e.rotation_mdeg == Some(0.0),
                    format!("text rotation_mdeg = {:?}, expected default 0", e.rotation_mdeg),
                )?;
                ensure(
                    e.text.as_deref() == Some("KITCHEN"),
                    format!("text = {:?}, expected KITCHEN", e.text),
                )
            },
        )?;
        Ok(())
    });

    // 10. Verify the full plan through report + export-json: all created kinds,
    //     layer counts, metadata, lengths/areas, register honesty.
    ctx.run_step("verify.report_and_export", |ctx| {
        let plan = export_plan_json(ctx, "draw-text.scarpa", "draw-text.json")?;
        read_scarpa_checked(ctx, "draw-text.scarpa")?;
        let c = plan.counts();
        ensure(
            c.total == 6
                && c.confirmed == 5
                && c.proposed == 1
                && c.lines == 2
                && c.polylines == 1
                && c.arcs == 1
                && c.circles == 1
                && c.texts == 1,
            format!(
                "draw-text plan counts {:?}, expected total=6 confirmed=5 proposed=1 lines=2 polylines=1 arcs=1 circles=1 texts=1",
                c
            ),
        )?;
        ensure(
            plan.next_id == 7,
            format!("draw-text next_id = {}, expected 7", plan.next_id),
        )?;
        ensure(
            plan.layers.iter().any(|l| l.name == "walls" && !l.locked),
            "draw-text plan lacks unlocked layer `walls`",
        )?;
        let e1 = plan.entity("e1").ok_or("draw-text plan lacks imported proposed e1")?;
        ensure(
            e1.state == "proposed" && e1.provenance == "sensed" && e1.layer == "0",
            "imported e1 changed state/provenance/layer",
        )?;
        for (id, kind) in [
            ("e2", "line"),
            ("e3", "polyline"),
            ("e4", "arc"),
            ("e5", "circle"),
            ("e6", "text"),
        ] {
            let e = plan
                .entity(id)
                .ok_or_else(|| format!("draw-text plan lacks {} {}", kind, id))?;
            ensure(
                e.kind == kind
                    && e.layer == "walls"
                    && e.state == "confirmed"
                    && e.provenance == "declared"
                    && e.sensed_id == ""
                    && (e.residual_um - 0.0).abs() <= 1e-9
                    && (e.confidence - 1.0).abs() <= 1e-9,
                format!(
                    "entity {} metadata/kind/layer drift: kind={} layer={} state={} provenance={} sensed_id={} residual={} confidence={}",
                    id, e.kind, e.layer, e.state, e.provenance, e.sensed_id, e.residual_um, e.confidence
                ),
            )?;
        }
        let rep = report_of(ctx, "draw-text.scarpa")?;
        check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 1)?;
        let e = &rep.entities;
        ensure(
            e.total == 6
                && e.confirmed == 5
                && e.proposed == 1
                && e.lines == 2
                && e.polylines == 1
                && e.arcs == 1
                && e.circles == 1
                && e.texts == 1,
            format!(
                "report counts total={} confirmed={} proposed={} lines={} polylines={} arcs={} circles={} texts={}",
                e.total, e.confirmed, e.proposed, e.lines, e.polylines, e.arcs, e.circles, e.texts
            ),
        )?;
        let walls = rep
            .layers
            .iter()
            .find(|l| l.name == "walls")
            .ok_or("report lacks layer walls")?;
        ensure(
            walls.entities == 5 && walls.visible && !walls.locked,
            format!(
                "report layer walls entities={} visible={} locked={}, expected 5/true/false",
                walls.entities, walls.visible, walls.locked
            ),
        )?;
        let layer0 = rep
            .layers
            .iter()
            .find(|l| l.name == "0")
            .ok_or("report lacks layer 0")?;
        ensure(
            layer0.entities == 1,
            format!("report layer 0 entities={}, expected 1", layer0.entities),
        )?;
        let arc_len = 20000.0 * std::f64::consts::FRAC_PI_2;
        let circle_len = 2.0 * std::f64::consts::PI * 15000.0;
        let circle_area = std::f64::consts::PI * 15000.0 * 15000.0;
        for (id, want, label) in [
            ("e2", 100000.0, "line length"),
            ("e3", 80000.0, "polyline length"),
            ("e4", arc_len, "arc length"),
            ("e5", circle_len, "circle circumference"),
        ] {
            let got = rep
                .length_of(id)
                .ok_or_else(|| format!("report lacks length_um {} ({})", id, label))?;
            ensure(
                (got - want).abs() <= LENGTH_TOL_UM,
                format!(
                    "length_um {} ({}) = {:.3}, expected {:.3} ± {:.2}",
                    id, label, got, want, LENGTH_TOL_UM
                ),
            )?;
        }
        ensure(
            rep.length_of("e6").is_none(),
            format!(
                "text e6 should have no length_um, got {:?}",
                rep.length_of("e6")
            ),
        )?;
        let got_area = rep
            .area_of("e5")
            .ok_or("report lacks area_um2 e5 (circle area)")?;
        ensure(
            (got_area - circle_area).abs() <= AREA_TOL_UM2,
            format!(
                "area_um2 e5 (circle) = {:.3}, expected {:.3} ± {:.2}",
                got_area, circle_area, AREA_TOL_UM2
            ),
        )?;
        ensure(
            rep.intersections_count == 0,
            format!(
                "draw-text plan should have 0 intersections, got {}",
                rep.intersections_count
            ),
        )?;
        ctx.note(format!(
            "draw-text export/report: 6 entities (5 confirmed on walls + 1 proposed sensed on 0); lengths line=100000 polyline=80000 arc={:.3} circle={:.3} area={:.3}",
            arc_len, circle_len, circle_area
        ));
        Ok(())
    });

    // 11. drawing.move all five kinds via exec; exact shifts, unaffected siblings.
    ctx.run_step("exec.move_all_kinds", |ctx| {
        // line
        let args = json!({"id": "e2", "dx_um": 1000, "dy_um": -2000});
        write_envelope(
            ctx,
            "move-line.json",
            &make_envelope("drawing.move", 1, "human", "architect", "commit", args),
        )?;
        commit_move(
            ctx,
            "draw-text.scarpa",
            "draw-text.json",
            "move-line.scarpa",
            "move-line.out.json",
            "move-line.json",
            "e2",
            1000,
            -2000,
            "human",
            "architect",
        )?;
        // polyline
        let args = json!({"id": "e3", "dx_um": -500, "dy_um": 1000});
        write_envelope(
            ctx,
            "move-poly.json",
            &make_envelope("drawing.move", 1, "agent", "agent-move-1", "commit", args),
        )?;
        commit_move(
            ctx,
            "move-line.scarpa",
            "move-line.out.json",
            "move-poly.scarpa",
            "move-poly.out.json",
            "move-poly.json",
            "e3",
            -500,
            1000,
            "agent",
            "agent-move-1",
        )?;
        // arc
        let args = json!({"id": "e4", "dx_um": 2000, "dy_um": -1000});
        write_envelope(
            ctx,
            "move-arc.json",
            &make_envelope("drawing.move", 1, "script", "script-move-1", "commit", args),
        )?;
        commit_move(
            ctx,
            "move-poly.scarpa",
            "move-poly.out.json",
            "move-arc.scarpa",
            "move-arc.out.json",
            "move-arc.json",
            "e4",
            2000,
            -1000,
            "script",
            "script-move-1",
        )?;
        // circle
        let args = json!({"id": "e5", "dx_um": 1000, "dy_um": 2000});
        write_envelope(
            ctx,
            "move-circle.json",
            &make_envelope("drawing.move", 1, "human", "surveyor", "commit", args),
        )?;
        commit_move(
            ctx,
            "move-arc.scarpa",
            "move-arc.out.json",
            "move-circle.scarpa",
            "move-circle.out.json",
            "move-circle.json",
            "e5",
            1000,
            2000,
            "human",
            "surveyor",
        )?;
        // text
        let args = json!({"id": "e6", "dx_um": 500, "dy_um": 500});
        write_envelope(
            ctx,
            "move-text.json",
            &make_envelope("drawing.move", 1, "agent", "agent-move-2", "commit", args),
        )?;
        commit_move(
            ctx,
            "move-circle.scarpa",
            "move-circle.out.json",
            "move-text.scarpa",
            "move-text.out.json",
            "move-text.json",
            "e6",
            500,
            500,
            "agent",
            "agent-move-2",
        )?;
        let plan = parse_plan_checked(ctx, "move-text.out.json")?;
        ensure(
            plan.entities.len() == 6 && plan.counts().confirmed == 5,
            "move-all-kinds plan lost entities/state",
        )?;
        ctx.note("move all 5 kinds: line/polyline/arc/circle/text shifted exactly, all other entities unchanged");
        Ok(())
    });

    // 12. drawing.accept: ids, idempotent re-accept (byte-identical no-op),
    //     and all:true.
    ctx.run_step("exec.accept_idempotent", |ctx| {
        let args = json!({"ids": ["e1"]});
        write_envelope(
            ctx,
            "accept-id.json",
            &make_envelope("drawing.accept", 1, "human", "architect", "commit", args.clone()),
        )?;
        let (doc, after) = commit_accept(
            ctx,
            "base.scarpa",
            "base.json",
            "accept-id.scarpa",
            "accept-id.out.json",
            "accept-id.json",
            &args,
            "human",
            "architect",
            Some(&["e1"]),
        )?;
        ensure(
            doc.mode == "commit" && after.entity("e1").map(|e| e.state.as_str()) == Some("confirmed"),
            "accept ids e1 did not confirm e1",
        )?;
        // Second identical accept is idempotent: exit 0, input bytes unchanged.
        let input_bytes = ctx.read_bytes("accept-id.scarpa")?;
        let out = ctx.run_cli_ok(
            Tool::Loop,
            &[
                "exec",
                "accept-id.scarpa",
                "accept-id.json",
                "--out",
                "accept-id-again.scarpa",
            ],
        )?;
        let doc2 = parse_command_result(&out.stdout)?;
        let out_bytes = ctx.read_bytes("accept-id-again.scarpa")?;
        let input_sha = sha256_hex(&input_bytes);
        let out_sha = sha256_hex(&out_bytes);
        read_scarpa_checked(ctx, "accept-id-again.scarpa")?;
        check_result_matches(
            &doc2,
            "drawing.accept",
            1,
            "human",
            "architect",
            "commit",
            &args,
            &input_sha,
            Some(&out_sha),
            0,
        )?;
        ensure(
            input_bytes == out_bytes,
            "idempotent accept changed the plan bytes (no state change expected)",
        )?;
        let again = export_plan_json(ctx, "accept-id-again.scarpa", "accept-id-again.out.json")?;
        ensure(
            again.entities.iter().all(|e| e.state == "confirmed"),
            "idempotent accept left a proposed entity",
        )?;
        // accept all:true on the fresh base (e1 proposed -> confirmed).
        let all_args = json!({"all": true});
        write_envelope(
            ctx,
            "accept-all.json",
            &make_envelope("drawing.accept", 1, "agent", "agent-accept-1", "commit", all_args.clone()),
        )?;
        let (doc_all, after_all) = commit_accept(
            ctx,
            "base.scarpa",
            "base.json",
            "accept-all.scarpa",
            "accept-all.out.json",
            "accept-all.json",
            &all_args,
            "agent",
            "agent-accept-1",
            Some(&["e1"]),
        )?;
        ensure(
            doc_all.mode == "commit"
                && after_all.entities.iter().all(|e| e.state == "confirmed"),
            "accept all:true did not confirm every proposed entity",
        )?;
        ctx.note("accept: ids e1 confirmed; repeated accept byte-identical; all:true confirmed e1");
        Ok(())
    });

    // 13. drawing.erase: a proposed entity and a confirmed entity (keeping the
    //     max id so the plan header stays canonical), others untouched.
    ctx.run_step("exec.erase_known", |ctx| {
        let args = json!({"id": "e1"});
        write_envelope(
            ctx,
            "erase-proposed.json",
            &make_envelope("drawing.erase", 1, "script", "script-erase-1", "commit", args),
        )?;
        let after = commit_erase(
            ctx,
            "draw-text.scarpa",
            "draw-text.json",
            "erase-proposed.scarpa",
            "erase-proposed.out.json",
            "erase-proposed.json",
            "e1",
            "script",
            "script-erase-1",
        )?;
        ensure(
            after.entities.len() == 5 && after.next_id == 7,
            format!(
                "erase proposed e1 should leave 5 entities/next_id 7, got {}/{}",
                after.entities.len(),
                after.next_id
            ),
        )?;
        let rep = report_of(ctx, "erase-proposed.scarpa")?;
        check_report_matches_plan(&rep, &after)?;
        check_register_for_plan(&rep, 0)?;
        ensure(
            rep.entities.total == 5 && rep.entities.confirmed == 5 && rep.entities.proposed == 0,
            format!(
                "erase proposed e1 report counts total={} confirmed={} proposed={}",
                rep.entities.total, rep.entities.confirmed, rep.entities.proposed
            ),
        )?;

        let args = json!({"id": "e2"});
        write_envelope(
            ctx,
            "erase-confirmed.json",
            &make_envelope("drawing.erase", 1, "human", "architect", "commit", args),
        )?;
        let after2 = commit_erase(
            ctx,
            "draw-text.scarpa",
            "draw-text.json",
            "erase-confirmed.scarpa",
            "erase-confirmed.out.json",
            "erase-confirmed.json",
            "e2",
            "human",
            "architect",
        )?;
        ensure(
            after2.entities.len() == 5
                && after2.entity("e1").map(|e| e.state.as_str()) == Some("proposed")
                && after2.entity("e3").is_some()
                && after2.entity("e6").is_some()
                && after2.next_id == 7,
            "erase confirmed e2 left unexpected plan state",
        )?;
        let rep2 = report_of(ctx, "erase-confirmed.scarpa")?;
        check_report_matches_plan(&rep2, &after2)?;
        check_register_for_plan(&rep2, 1)?;
        ensure(
            rep2.entities.total == 5 && rep2.entities.confirmed == 4 && rep2.entities.proposed == 1,
            format!(
                "erase confirmed e2 report counts total={} confirmed={} proposed={}",
                rep2.entities.total, rep2.entities.confirmed, rep2.entities.proposed
            ),
        )?;
        ctx.note("erase: proposed e1 and confirmed e2 removed; siblings/next_id untouched");
        Ok(())
    });

    // 14. drawing.trim: exact trim on an intersecting line pair; then move the
    //     trimmed target to prove intersections recompute after move.
    ctx.run_step("exec.trim_and_move_intersections", |ctx| {
        let target_args =
            json!({"layer": "0", "a_um": [10000, 120000], "b_um": [110000, 120000]});
        write_envelope(
            ctx,
            "trim-target.json",
            &make_envelope(
                "drawing.line.create",
                1,
                "script",
                "script-trim-setup",
                "commit",
                target_args.clone(),
            ),
        )?;
        commit_new_entity(
            ctx,
            "base.scarpa",
            "base.json",
            "trim-lines1.scarpa",
            "trim-lines1.json",
            "trim-target.json",
            "drawing.line.create",
            1,
            "script",
            "script-trim-setup",
            &target_args,
            "e2",
            "line",
            "0",
            &|e| {
                check_xy(e.a_um, (10000, 120000), "trim target a_um")?;
                check_xy(e.b_um, (110000, 120000), "trim target b_um")
            },
        )?;
        let cutter_args =
            json!({"layer": "0", "a_um": [60000, 110000], "b_um": [60000, 160000]});
        write_envelope(
            ctx,
            "trim-cutter.json",
            &make_envelope(
                "drawing.line.create",
                1,
                "script",
                "script-trim-setup",
                "commit",
                cutter_args.clone(),
            ),
        )?;
        commit_new_entity(
            ctx,
            "trim-lines1.scarpa",
            "trim-lines1.json",
            "trim-lines2.scarpa",
            "trim-lines2.json",
            "trim-cutter.json",
            "drawing.line.create",
            1,
            "script",
            "script-trim-setup",
            &cutter_args,
            "e3",
            "line",
            "0",
            &|e| {
                check_xy(e.a_um, (60000, 110000), "trim cutter a_um")?;
                check_xy(e.b_um, (60000, 160000), "trim cutter b_um")
            },
        )?;

        let before = parse_plan_checked(ctx, "trim-lines2.json")?;
        let input_bytes = ctx.read_bytes("trim-lines2.scarpa")?;
        let input_sha = sha256_hex(&input_bytes);
        let trim_args = json!({
            "target_id": "e2",
            "cutter_id": "e3",
            "pick_um": [10000, 120000]
        });
        write_envelope(
            ctx,
            "trim.json",
            &make_envelope("drawing.trim", 1, "agent", "agent-trim-1", "commit", trim_args.clone()),
        )?;
        let out = ctx.run_cli_ok(
            Tool::Loop,
            &[
                "exec",
                "trim-lines2.scarpa",
                "trim.json",
                "--out",
                "trimmed.scarpa",
            ],
        )?;
        let doc = parse_command_result(&out.stdout)?;
        let out_bytes = ctx.read_bytes("trimmed.scarpa")?;
        let out_sha = sha256_hex(&out_bytes);
        read_scarpa_checked(ctx, "trimmed.scarpa")?;
        ensure(
            ctx.read_bytes("trim-lines2.scarpa")? == input_bytes,
            "trim commit modified its input",
        )?;
        check_result_matches(
            &doc,
            "drawing.trim",
            1,
            "agent",
            "agent-trim-1",
            "commit",
            &trim_args,
            &input_sha,
            Some(&out_sha),
            before.counts().proposed,
        )?;
        affected_equals(&doc, &["e2"])?;
        let after = export_plan_json(ctx, "trimmed.scarpa", "trimmed.json")?;
        ensure(
            after.name == before.name
                && after.paper_width_um == before.paper_width_um
                && after.paper_height_um == before.paper_height_um
                && after.layers == before.layers
                && after.next_id == before.next_id,
            "trim changed plan header/layers/next_id",
        )?;
        for id in ["e1", "e3"] {
            ensure(
                after.entity(id) == before.entity(id),
                format!("trim changed non-target entity {}", id),
            )?;
        }
        let target = after.entity("e2").ok_or("trim removed target e2")?;
        let seg = target.line_seg().ok_or("trimmed target e2 has no line endpoints")?;
        ensure(
            seg.endpoints_match(
                PointUm::new(10000.0, 120000.0),
                PointUm::new(60000.0, 120000.0),
                1e-6,
            ),
            format!(
                "trimmed e2 endpoints ({:?}, {:?}) != (10000,120000)-(60000,120000)",
                seg.a, seg.b
            ),
        )?;
        ensure(
            target.state == "confirmed" && target.provenance == "declared",
            "trim changed target state/provenance",
        )?;
        let rep = report_of(ctx, "trimmed.scarpa")?;
        check_report_matches_plan(&rep, &after)?;
        check_register_for_plan(&rep, before.counts().proposed)?;
        let len = rep.length_of("e2").ok_or("report lacks length_um e2 after trim")?;
        ensure(
            (len - 50000.0).abs() <= LENGTH_TOL_UM,
            format!("trimmed e2 length {:.3} != 50000 ± {:.2}", len, LENGTH_TOL_UM),
        )?;
        expect_intersections(
            &rep,
            &[ExpectIntersection {
                a: "e2",
                b: "e3",
                kind: "endpoint",
                at: Some((60000.0, 120000.0)),
            }],
        )?;

        // Move the trimmed target up by 10000: intersection moves to (60000,130000).
        let move_args = json!({"id": "e2", "dx_um": 0, "dy_um": 10000});
        write_envelope(
            ctx,
            "trim-move.json",
            &make_envelope(
                "drawing.move",
                1,
                "agent",
                "agent-move-trim-1",
                "commit",
                move_args,
            ),
        )?;
        commit_move(
            ctx,
            "trimmed.scarpa",
            "trimmed.json",
            "trimmed-moved.scarpa",
            "trimmed-moved.json",
            "trim-move.json",
            "e2",
            0,
            10000,
            "agent",
            "agent-move-trim-1",
        )?;
        let moved = parse_plan_checked(ctx, "trimmed-moved.json")?;
        let rep_moved = report_of(ctx, "trimmed-moved.scarpa")?;
        check_report_matches_plan(&rep_moved, &moved)?;
        expect_intersections(
            &rep_moved,
            &[ExpectIntersection {
                a: "e2",
                b: "e3",
                kind: "endpoint",
                at: Some((60000.0, 130000.0)),
            }],
        )?;
        let len_moved = rep_moved
            .length_of("e2")
            .ok_or("report lacks length_um e2 after move")?;
        ensure(
            (len_moved - 50000.0).abs() <= LENGTH_TOL_UM,
            format!("moved trimmed e2 length {:.3} != 50000", len_moved),
        )?;
        ctx.note("trim e2 at e3 keeping pick side -> length 50000; move e2 +10000 -> intersection at (60000,130000)");
        Ok(())
    });

    // 15. base_sha256: valid hash commits; wrong hash exits 1 with
    //     `stale base revision`, no output, input untouched.
    ctx.run_step("exec.base_sha256", |ctx| {
        let args = json!({"layer": "walls", "a_um": [150000, 60000], "b_um": [250000, 60000]});
        let env = make_envelope(
            "drawing.line.create",
            1,
            "script",
            "hash-script",
            "commit",
            args.clone(),
        );
        let valid_sha = sha256_of_file(ctx, "with-walls.scarpa")?;
        write_envelope_with_sha(ctx, "hash-valid.json", env.clone(), &valid_sha)?;
        commit_new_entity(
            ctx,
            "with-walls.scarpa",
            "with-walls.json",
            "hash-valid.scarpa",
            "hash-valid.out.json",
            "hash-valid.json",
            "drawing.line.create",
            1,
            "script",
            "hash-script",
            &args,
            "e2",
            "line",
            "walls",
            &|e| {
                check_xy(e.a_um, (150000, 60000), "hash valid line a_um")?;
                check_xy(e.b_um, (250000, 60000), "hash valid line b_um")
            },
        )?;
        let wrong_sha = if valid_sha.starts_with('0') {
            format!("1{}", &valid_sha[1..])
        } else {
            format!("0{}", &valid_sha[1..])
        };
        write_envelope_with_sha(ctx, "hash-wrong.json", env, &wrong_sha)?;
        let reason = expect_exec_typed_failure(
            ctx,
            "with-walls.scarpa",
            "hash-wrong.json",
            "hash-wrong.scarpa",
            "stale base_sha256",
            &["stale base revision"],
        )?;
        ctx.note(format!(
            "base_sha256: valid {} committed; wrong hash refused: {}",
            valid_sha, reason
        ));
        Ok(())
    });

    // 16. Envelope/command validation errors: exit 1 typed, no output, input
    //     unchanged, reason names the field.
    ctx.run_step("exec.envelope_errors", |ctx| {
        let base = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.line.create",
            "version": 1,
            "args": {"layer": "walls", "a_um": [20000, 60000], "b_um": [120000, 60000]}
        });
        let mut case_no = 0usize;
        let mut check = |ctx: &mut ScenarioCtx,
                         label: &str,
                         env: Value,
                         fragments: &[&str]|
         -> Result<(), String> {
            case_no += 1;
            let file = format!("err-{:02}-{}.json", case_no, label);
            let out = format!("err-{:02}-{}.scarpa", case_no, label);
            write_envelope(ctx, &file, &env)?;
            expect_exec_typed_failure(ctx, "with-walls.scarpa", &file, &out, label, fragments)?;
            Ok(())
        };

        // unknown command
        let mut e = base.clone();
        e["name"] = json!("drawing.unknown");
        check(ctx, "unknown-command", e, &["unknown command"])?;

        // wrong version
        let mut e = base.clone();
        e["version"] = json!(2);
        check(ctx, "wrong-version", e, &["version"])?;

        // unknown arg
        let mut e = base.clone();
        e["args"]["bogus"] = json!(1);
        check(ctx, "unknown-arg", e, &["unknown arg"])?;

        // missing required arg
        let mut e = base.clone();
        e["args"].as_object_mut().unwrap().remove("b_um");
        check(ctx, "missing-arg", e, &["missing"])?;

        // wrong schema
        let mut e = base.clone();
        e["schema"] = json!("scarpa.command/2");
        check(ctx, "wrong-schema", e, &["schema"])?;

        // bad actor kind
        let mut e = base.clone();
        e["actor"] = json!({"kind": "robot", "id": "r2"});
        check(ctx, "bad-actor-kind", e, &["actor"])?;

        // bad actor id token
        let mut e = base.clone();
        e["actor"] = json!({"kind": "human", "id": "bad id!"});
        check(ctx, "bad-actor-id", e, &["actor"])?;

        // bad mode
        let mut e = base.clone();
        e["mode"] = json!("apply");
        check(ctx, "bad-mode", e, &["mode"])?;

        // unknown top-level key
        let mut e = base.clone();
        e["extra"] = json!(true);
        check(ctx, "unknown-key", e, &["unknown"])?;

        // unknown id erase
        let mut e = base.clone();
        e["name"] = json!("drawing.erase");
        e["args"] = json!({"id": "e999"});
        check(ctx, "erase-unknown", e, &["unknown"])?;

        // duplicate layer
        let mut e = base.clone();
        e["name"] = json!("layer.create");
        e["args"] = json!({"name": "walls"});
        check(ctx, "duplicate-layer", e, &["duplicate", "exists"])?;

        // unknown layer for entity creation
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.line.create",
            "version": 1,
            "args": {"layer": "nope", "a_um": [0, 0], "b_um": [1000, 0]}
        });
        check(ctx, "unknown-layer", e, &["layer"])?;

        // degenerate line
        let mut e = base.clone();
        e["args"] = json!({"layer": "walls", "a_um": [1000, 1000], "b_um": [1000, 1000]});
        check(
            ctx,
            "degenerate-line",
            e,
            &["degenerate", "coincident", "differ", "non-degenerate", "same"],
        )?;

        // bad circle radius
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.circle.create",
            "version": 1,
            "args": {"layer": "walls", "center_um": [1000, 1000], "radius_um": 0}
        });
        check(ctx, "bad-circle-radius", e, &["radius"])?;

        // bad arc radius
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.arc.create",
            "version": 1,
            "args": {
                "layer": "walls", "center_um": [1000, 1000], "radius_um": -5,
                "start_mdeg": 0, "sweep_mdeg": 90000
            }
        });
        check(ctx, "bad-arc-radius", e, &["radius"])?;

        // bad arc sweeps: zero, +full turn, -full turn
        for (label, sweep) in [
            ("zero-sweep", 0),
            ("full-turn-sweep", 360000),
            ("neg-full-turn-sweep", -360000),
        ] {
            let e = json!({
                "schema": "scarpa.command/1",
                "actor": {"kind": "human", "id": "architect"},
                "mode": "commit",
                "name": "drawing.arc.create",
                "version": 1,
                "args": {
                    "layer": "walls", "center_um": [1000, 1000], "radius_um": 1000,
                    "start_mdeg": 0, "sweep_mdeg": sweep
                }
            });
            check(ctx, label, e, &["sweep"])?;
        }

        // polyline with fewer than 2 points
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.polyline.create",
            "version": 1,
            "args": {"layer": "walls", "points_um": [[0, 0]]}
        });
        check(ctx, "polyline-too-few-points", e, &["point"])?;

        // closed polyline with only 2 points
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.polyline.create",
            "version": 1,
            "args": {"layer": "walls", "points_um": [[0, 0], [1000, 0]], "closed": true}
        });
        check(ctx, "polyline-closed-two-points", e, &["closed", "3"])?;

        // empty text
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.text.create",
            "version": 1,
            "args": {"layer": "walls", "position_um": [10000, 10000], "height_um": 3500, "text": ""}
        });
        check(ctx, "empty-text", e, &["text"])?;

        // text with a control character
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.text.create",
            "version": 1,
            "args": {"layer": "walls", "position_um": [10000, 10000], "height_um": 3500, "text": "A\u{0001}B"}
        });
        check(ctx, "control-text", e, &["control"])?;

        // non-positive text height
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.text.create",
            "version": 1,
            "args": {"layer": "walls", "position_um": [10000, 10000], "height_um": 0, "text": "A"}
        });
        check(ctx, "zero-text-height", e, &["height"])?;

        // accept with neither ids nor all:true
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.accept",
            "version": 1,
            "args": {"all": false}
        });
        check(ctx, "accept-no-selection", e, &["ids", "all"])?;

        // accept unknown id
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.accept",
            "version": 1,
            "args": {"ids": ["e999"]}
        });
        check(ctx, "accept-unknown-id", e, &["unknown"])?;

        // move unknown id
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.move",
            "version": 1,
            "args": {"id": "e999", "dx_um": 1, "dy_um": 1}
        });
        check(ctx, "move-unknown-id", e, &["unknown"])?;

        // move out of the bounded coordinate domain
        let e = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.move",
            "version": 1,
            "args": {"id": "e1", "dx_um": 2000000000000000i64, "dy_um": 0}
        });
        check(
            ctx,
            "move-bounded",
            e,
            &["bound", "coordinate", "domain", "limit", "range"],
        )?;

        ctx.note(format!(
            "envelope/command validation: {} negative cases each exit 1 typed, no output, input untouched",
            case_no
        ));
        Ok(())
    });

    // 17. CLI usage errors: preview envelope + --out without --preview exits 2;
    //     --preview with --out exits 2; preview envelope + --preview succeeds.
    ctx.run_step("exec.usage_errors", |ctx| {
        let args = json!({"layer": "walls", "a_um": [20000, 60000], "b_um": [120000, 60000]});
        let preview_env = make_envelope(
            "drawing.line.create",
            1,
            "agent",
            "preview-agent",
            "preview",
            args.clone(),
        );
        write_envelope(ctx, "preview-mode.json", &preview_env)?;
        expect_usage_failure(
            ctx,
            "with-walls.scarpa",
            "preview-mode.json",
            &["--out", "preview-illegal-out.scarpa"],
            Some("preview-illegal-out.scarpa"),
            "preview-envelope-with-out-no-preview",
        )?;
        expect_usage_failure(
            ctx,
            "with-walls.scarpa",
            "line-create.json",
            &["--preview", "--out", "preview-conflict-out.scarpa"],
            Some("preview-conflict-out.scarpa"),
            "preview-and-out-conflict",
        )?;

        // preview envelope + --preview is valid: exit 0, mode preview, predicted id, no files.
        let files_before = dir_file_names(&ctx.dir)?;
        let input_bytes = ctx.read_bytes("with-walls.scarpa")?;
        let input_sha = sha256_hex(&input_bytes);
        let out = ctx.run_cli_ok(
            Tool::Loop,
            &["exec", "with-walls.scarpa", "preview-mode.json", "--preview"],
        )?;
        let files_after = dir_file_names(&ctx.dir)?;
        ensure(
            files_before == files_after,
            "preview-mode envelope --preview created/removed files",
        )?;
        ensure(
            ctx.read_bytes("with-walls.scarpa")? == input_bytes,
            "preview-mode envelope --preview modified input",
        )?;
        let doc = parse_command_result(&out.stdout)?;
        check_result_matches(
            &doc,
            "drawing.line.create",
            1,
            "agent",
            "preview-agent",
            "preview",
            &args,
            &input_sha,
            None,
            1,
        )?;
        ensure(
            doc.result.get("entity_id").and_then(|v| v.as_str()) == Some("e2"),
            format!(
                "preview-mode predicted entity_id {:?} != e2",
                doc.result.get("entity_id")
            ),
        )?;
        affected_equals(&doc, &["e2"])?;
        ctx.note("usage errors: preview envelope + --out (no --preview) exit 2; --preview + --out exit 2; preview envelope + --preview exit 0");
        Ok(())
    });

    // 18. commands --json catalog: all existing + new commands, typed arg
    //     objects, version/requires_confirm/aliases, deterministic.
    ctx.run_step("catalog.new_commands", |ctx| {
        let first = ctx.run_cli_ok(Tool::Loop, &["commands", "--json"])?;
        let second = ctx.run_cli_ok(Tool::Loop, &["commands", "--json"])?;
        ensure(
            first.stdout == second.stdout,
            format!(
                "commands --json not deterministic: {} vs {} bytes",
                first.stdout.len(),
                second.stdout.len()
            ),
        )?;
        let entries = parse_command_catalog_full(&first.stdout)?;
        ensure(
            entries.len() == EXPECTED_CATALOG_COUNT,
            format!(
                "catalog has {} commands, expected {} (schema 10: 9 v0 + drawing/layer + sheet/viewport)",
                entries.len(),
                EXPECTED_CATALOG_COUNT
            ),
        )?;
        for name in EXISTING_COMMANDS {
            ensure(
                entries.iter().any(|e| e.name == name),
                format!("catalog lacks existing v0 command `{}`", name),
            )?;
        }
        for (name, expected_args) in EXPECTED_NEW_ARGS {
            let entry = entries
                .iter()
                .find(|e| e.name == name)
                .ok_or_else(|| format!("catalog lacks new command `{}`", name))?;
            ensure(
                entry.version == 1,
                format!("catalog command `{}` version {} != 1", name, entry.version),
            )?;
            ensure(
                entry.mutates == "document" && !entry.undoable,
                format!(
                    "catalog command `{}` mutates={} undoable={}, expected document/false",
                    name, entry.mutates, entry.undoable
                ),
            )?;
            let _ = entry.requires_confirm;
            let mut got_names: Vec<String> = entry.args.iter().map(|a| a.name.clone()).collect();
            got_names.sort();
            let mut want_names: Vec<String> =
                expected_args.iter().map(|(n, _)| n.to_string()).collect();
            want_names.sort();
            ensure(
                got_names == want_names,
                format!(
                    "catalog command `{}` args {:?}, expected {:?}",
                    name, got_names, want_names
                ),
            )?;
            for &(arg_name, required) in expected_args {
                let arg = entry
                    .args
                    .iter()
                    .find(|a| a.name == *arg_name)
                    .ok_or_else(|| format!("catalog `{}` lacks arg `{}`", name, arg_name))?;
                ensure(
                    arg.required == required,
                    format!(
                        "catalog `{}` arg `{}` required={}, expected {}",
                        name, arg_name, arg.required, required
                    ),
                )?;
                ensure(
                    !arg.ty.trim().is_empty(),
                    format!("catalog `{}` arg `{}` has empty type", name, arg_name),
                )?;
            }
            for alias in &entry.aliases {
                ensure(
                    !alias.trim().is_empty(),
                    format!("catalog `{}` has empty alias", name),
                )?;
            }
            ctx.note(format!(
                "catalog {} v{} args={} requires_confirm={} aliases={:?}",
                entry.name,
                entry.version,
                entry.args.len(),
                entry.requires_confirm,
                entry.aliases
            ));
        }
        for name in NEW_COMMANDS {
            ensure(
                entries.iter().any(|e| e.name == name),
                format!("catalog lacks new command `{}`", name),
            )?;
        }
        for name in [
            "drawing.line.create",
            "drawing.polyline.create",
            "drawing.arc.create",
            "drawing.circle.create",
            "drawing.ellipse.create",
            "drawing.spline.create",
            "drawing.text.create",
        ] {
            let entry = entries.iter().find(|e| e.name == name).unwrap();
            let sheet_id = entry
                .args
                .iter()
                .find(|a| a.name == "sheet_id")
                .ok_or_else(|| format!("catalog `{}` lacks optional sheet_id arg", name))?;
            ensure(
                !sheet_id.required,
                format!("catalog `{}` arg sheet_id must be optional (required=false)", name),
            )?;
        }
        ctx.note(format!(
            "catalog: {} commands deterministic (expected {}), all {} existing + {} new present with typed args incl. optional sheet_id on drawing.*.create and 4 sheet/viewport commands",
            entries.len(),
            EXPECTED_CATALOG_COUNT,
            EXISTING_COMMANDS.len(),
            NEW_COMMANDS.len()
        ));
        Ok(())
    });

    // 19. Locked layer blocks create/move/erase (fixture built with the
    //     normative SCMB v1 encoder; this slice has no command to set locked).
    ctx.run_step("exec.locked_layer_blocked", |ctx| {
        let fixture = locked_layer_fixture_plan();
        ctx.write_bytes("locked.scarpa", &fixture)?;
        read_scarpa_checked(ctx, "locked.scarpa")?;
        let plan = export_plan_json(ctx, "locked.scarpa", "locked.json")?;
        let locked_layer = plan
            .layers
            .iter()
            .find(|l| l.name == "locked")
            .ok_or("locked fixture lacks layer `locked`")?;
        ensure(
            locked_layer.locked && locked_layer.visible,
            "locked fixture layer `locked` must be locked=true visible=true",
        )?;
        let layer0 = plan
            .layers
            .iter()
            .find(|l| l.name == "0")
            .ok_or("locked fixture lacks layer `0`")?;
        ensure(!layer0.locked, "locked fixture layer `0` must be unlocked")?;
        ensure(
            plan.entities.len() == 3 && plan.next_id == 4,
            format!(
                "locked fixture expected 3 entities/next_id 4, got {}/{}",
                plan.entities.len(),
                plan.next_id
            ),
        )?;
        let rep = report_of(ctx, "locked.scarpa")?;
        check_report_matches_plan(&rep, &plan)?;
        ensure(
            rep.layers
                .iter()
                .any(|l| l.name == "locked" && l.locked && l.visible),
            "report locked fixture lacks layer locked=true visible=true",
        )?;

        // create on locked layer fails with typed layer locked error
        let create = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "human", "id": "architect"},
            "mode": "commit",
            "name": "drawing.line.create",
            "version": 1,
            "args": {"layer": "locked", "a_um": [10000, 70000], "b_um": [20000, 70000]}
        });
        write_envelope(ctx, "locked-create.json", &create)?;
        let reason = expect_exec_typed_failure(
            ctx,
            "locked.scarpa",
            "locked-create.json",
            "locked-create-out.scarpa",
            "create-on-locked-layer",
            &["locked"],
        )?;
        ensure(
            reason.to_ascii_lowercase().contains("layer"),
            format!("locked create reason lacks `layer`: {}", reason),
        )?;

        // move on locked layer fails
        let mv = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "agent", "id": "agent-locked"},
            "mode": "commit",
            "name": "drawing.move",
            "version": 1,
            "args": {"id": "e1", "dx_um": 100, "dy_um": 0}
        });
        write_envelope(ctx, "locked-move.json", &mv)?;
        let reason = expect_exec_typed_failure(
            ctx,
            "locked.scarpa",
            "locked-move.json",
            "locked-move-out.scarpa",
            "move-on-locked-layer",
            &["locked"],
        )?;
        ensure(
            reason.to_ascii_lowercase().contains("layer"),
            format!("locked move reason lacks `layer`: {}", reason),
        )?;

        // erase confirmed on locked layer fails
        let erase = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "agent", "id": "agent-locked"},
            "mode": "commit",
            "name": "drawing.erase",
            "version": 1,
            "args": {"id": "e1"}
        });
        write_envelope(ctx, "locked-erase.json", &erase)?;
        let reason = expect_exec_typed_failure(
            ctx,
            "locked.scarpa",
            "locked-erase.json",
            "locked-erase-out.scarpa",
            "erase-confirmed-on-locked-layer",
            &["locked"],
        )?;
        ensure(
            reason.to_ascii_lowercase().contains("layer"),
            format!("locked erase reason lacks `layer`: {}", reason),
        )?;

        // erase proposed on locked layer fails
        let erase_prop = json!({
            "schema": "scarpa.command/1",
            "actor": {"kind": "agent", "id": "agent-locked"},
            "mode": "commit",
            "name": "drawing.erase",
            "version": 1,
            "args": {"id": "e3"}
        });
        write_envelope(ctx, "locked-erase-proposed.json", &erase_prop)?;
        expect_exec_typed_failure(
            ctx,
            "locked.scarpa",
            "locked-erase-proposed.json",
            "locked-erase-proposed-out.scarpa",
            "erase-proposed-on-locked-layer",
            &["locked"],
        )?;
        ctx.note("locked layer: create/move/erase (confirmed and proposed) refused typed with layer locked; fixture decoded/validated via export-json + report");
        Ok(())
    });

    // 20. Determinism: re-running the same commit produces byte-identical
    //     .scarpa and identical stdout JSON.
    ctx.run_step("determinism.rerun_commit", |ctx| {
        let input_bytes = ctx.read_bytes("with-walls.scarpa")?;
        let input_sha = sha256_hex(&input_bytes);
        let a = ctx.run_cli_ok(
            Tool::Loop,
            &[
                "exec",
                "with-walls.scarpa",
                "line-create.json",
                "--out",
                "det-a.scarpa",
            ],
        )?;
        let b = ctx.run_cli_ok(
            Tool::Loop,
            &[
                "exec",
                "with-walls.scarpa",
                "line-create.json",
                "--out",
                "det-b.scarpa",
            ],
        )?;
        ensure(
            a.stdout == b.stdout,
            format!(
                "re-running the same commit produced different stdout JSON:\n--- a ---\n{}\n--- b ---\n{}",
                a.stdout.trim(),
                b.stdout.trim()
            ),
        )?;
        let doc = parse_command_result(&a.stdout)?;
        let bytes_a = ctx.read_bytes("det-a.scarpa")?;
        let bytes_b = ctx.read_bytes("det-b.scarpa")?;
        read_scarpa_checked(ctx, "det-a.scarpa")?;
        read_scarpa_checked(ctx, "det-b.scarpa")?;
        let sha_a = sha256_hex(&bytes_a);
        let sha_b = sha256_hex(&bytes_b);
        ensure(
            bytes_a == bytes_b,
            format!(
                "re-running the same commit produced different .scarpa bytes ({} vs {} bytes)",
                bytes_a.len(),
                bytes_b.len()
            ),
        )?;
        let args = json!({"layer": "walls", "a_um": [20000, 60000], "b_um": [120000, 60000]});
        check_result_matches(
            &doc,
            "drawing.line.create",
            1,
            "human",
            "architect",
            "commit",
            &args,
            &input_sha,
            Some(&sha_a),
            1,
        )?;
        ensure(sha_a == sha_b, "det outputs hash mismatch")?;
        ensure(
            ctx.read_bytes("with-walls.scarpa")? == input_bytes,
            "determinism re-run modified input plan",
        )?;
        ctx.note(format!(
            "determinism: two commits identical stdout ({} bytes JSON) and identical .scarpa ({} bytes, sha256 {})",
            a.stdout.len(),
            bytes_a.len(),
            sha_a
        ));
        Ok(())
    });
}
