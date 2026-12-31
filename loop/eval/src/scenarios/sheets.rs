//! Scenario 9 — `sheets_loop`:
//! schema-10 true-size model space + scaled sheets/viewports end to end on
//! binary `.scarpa` plans. Blank plan import creates default `layout1`/`vp1`
//! 1:1; `sheet.create` adds an A4 sheet; `sheet.viewport.delete/create/set`
//! places a 1:100 viewport on layout1; model entities are created at true
//! building size (12 m wall line, 10×8 m room rectangle, circle, ellipse,
//! cubic spline, crossing line) and paper entities via `drawing.*.create`
//! with optional `sheet_id` (titleblock-ish text/polyline/lines, including a
//! paper line that visually crosses the rendered model wall — never counted
//! as a cross-space intersection). Verifies preview/commit predicted id with
//! `sheet_id`, export-json sheets/viewports/paper entities, report `sheets`
//! and `sheet` lines/counts/lengths/areas/space-separated intersections and
//! DERIVED consistency, `render --sheet` clipPath/transformed geometry/paper
//! text/viewport frame not plotted + deterministic re-render, viewport scale
//! change changing the SVG, catalog (31 commands incl. sheet commands and
//! optional `sheet_id` on drawing.*.create), committed schema-9 fixture
//! migration smoke (report/export/render exit 0, accept --all re-encodes
//! schema 10), and typed invalid sheet/viewport/render failures with no output.

use super::{
    check_intersection_kinds, check_register_for_plan, ensure, expect_intersections,
    export_plan_json, parse_plan_checked, read_scarpa_checked, report_of, run_plan_verb,
    scmb_schema_version, ExpectIntersection, ScenarioCtx, Tool,
};
use crate::command::{
    make_envelope, parse_command_catalog_full, parse_command_result, sha256_hex,
    validate_result_register, CommandResultDoc, EXPECTED_CATALOG_COUNT, EXPECTED_NEW_ARGS,
};
use crate::geom::PointUm;
use crate::model::{
    check_accept_only, parse_sensed_str, validate_plan_doc, validate_sensed_doc, PlanEntity,
    PlanSheet, PlanViewport,
};
use crate::report::{check_report_matches_plan, PlanReport};
use crate::runner::one_line_preview;
use crate::svg::{
    clip_path_rects, element_transform, elements_with_entity, entity_clipped_by,
    entity_line_endpoints_px, scan_svg_elements, svg_plain_text, xml_unescape_basic,
    check_svg, visible_frame_lines_on_rect, visible_rects_matching, SvgExpectations, SvgRect,
    attrs_f64,
};
use serde_json::{json, Value};
use std::fs;

const PLAN_NAME: &str = "sheets-loop";
const LAYER: &str = "0";
const PX_PER_MM: f64 = 3.7795;

const A3_W: i64 = 420_000;
const A3_H: i64 = 297_000;
const A4_ID: &str = "a4";
const A4_NAME: &str = "A4";
const A4_W: i64 = 297_000;
const A4_H: i64 = 210_000;

// True-size model coordinates (µm): 1 m = 1_000_000 µm.
const MODEL_CENTER: [i64; 2] = [6_000_000, 4_000_000];
const VIEWPORT_CENTER: [i64; 2] = [210_000, 150_000];
const VIEWPORT_W: i64 = 300_000;
const VIEWPORT_H: i64 = 200_000;

const LENGTH_TOL_UM: f64 = 0.01;
const AREA_TOL_UM2: f64 = 0.05;

fn blank_sensed_json() -> String {
    let doc = json!({
        "schema": "scarpa.sensed/1",
        "source": { "kind": "synthetic", "name": PLAN_NAME, "sha256": "" },
        "paper": {
            "width_um": A3_W,
            "height_um": A3_H,
            "calibration": "known",
            "note": "harness-declared A3 paper for sheets scenario"
        },
        "entities": []
    });
    serde_json::to_string_pretty(&doc).expect("serialize blank sensed fixture")
}

fn write_envelope(ctx: &mut ScenarioCtx, file: &str, env: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(env)
        .map_err(|e| format!("cannot serialize envelope {}: {}", file, e))?;
    ctx.write_text(file, &format!("{}\n", text))
}

fn dir_file_names(dir: &std::path::Path) -> Result<Vec<String>, String> {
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

#[allow(clippy::too_many_arguments)]
fn check_result_common(
    doc: &CommandResultDoc,
    name: &str,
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
        doc.version == 1,
        format!("result version {} != 1", doc.version),
    )?;
    ensure(
        doc.actor.kind == actor_kind && doc.actor.id == actor_id,
        format!(
            "result actor {}/{} != {}/{}",
            doc.actor.kind, doc.actor.id, actor_kind, actor_id
        ),
    )?;
    ensure(
        doc.mode == mode,
        format!("result mode `{}` != `{}`", doc.mode, mode),
    )?;
    ensure(
        doc.change.command == name,
        format!("change.command `{}` != `{}`", doc.change.command, name),
    )?;
    ensure(
        doc.change.args == *args,
        format!("change.args {} != submitted {}", doc.change.args, args),
    )?;
    ensure(
        doc.change.actor.kind == actor_kind
            && doc.change.actor.id == actor_id
            && doc.change.mode == mode,
        "change actor/mode drift",
    )?;
    ensure(
        doc.change.before_sha256 == before_sha,
        format!(
            "change.before_sha256 {} != input {}",
            doc.change.before_sha256, before_sha
        ),
    )?;
    match after_sha {
        Some(sha) => ensure(
            doc.change.after_sha256 == sha,
            format!(
                "change.after_sha256 {} != output {}",
                doc.change.after_sha256, sha
            ),
        )?,
        None => ensure(
            doc.change.after_sha256 != before_sha,
            "preview after_sha256 equals input hash",
        )?,
    }
    validate_result_register(&doc.register, expected_proposed)
}

/// Run one commit `exec` envelope, check hashes/header/result and optional
/// predicted entity id/affected ids. Returns the output plan path given.
#[allow(clippy::too_many_arguments)]
fn commit_exec(
    ctx: &mut ScenarioCtx,
    in_plan: &str,
    envelope_file: &str,
    out_plan: &str,
    expected_name: &str,
    actor_kind: &str,
    actor_id: &str,
    args: &Value,
    expected_entity_id: Option<&str>,
    expected_proposed: i64,
) -> Result<CommandResultDoc, String> {
    let input_bytes = ctx.read_bytes(in_plan)?;
    let input_sha = sha256_hex(&input_bytes);
    let out = ctx.run_cli_ok(
        Tool::Loop,
        &["exec", in_plan, envelope_file, "--out", out_plan],
    )?;
    let doc = parse_command_result(&out.stdout)?;
    let out_bytes = ctx.read_bytes(out_plan)?;
    let out_sha = sha256_hex(&out_bytes);
    read_scarpa_checked(ctx, out_plan)?;
    ensure(
        ctx.read_bytes(in_plan)? == input_bytes,
        format!("commit {} modified input plan {}", out_plan, in_plan),
    )?;
    check_result_common(
        &doc,
        expected_name,
        actor_kind,
        actor_id,
        "commit",
        args,
        &input_sha,
        Some(&out_sha),
        expected_proposed,
    )?;
    if let Some(eid) = expected_entity_id {
        ensure(
            doc.result.get("entity_id").and_then(|v| v.as_str()) == Some(eid),
            format!(
                "{} result.entity_id {:?} != `{}`",
                expected_name,
                doc.result.get("entity_id"),
                eid
            ),
        )?;
        ensure(
            doc.change.affected_ids == vec![eid.to_string()],
            format!(
                "{} affected_ids {:?} != [{}]",
                expected_name, doc.change.affected_ids, eid
            ),
        )?;
    }
    Ok(doc)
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
        format!("{}: output {} unexpectedly pre-exists", label, out_file),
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
        format!("{}: failed exec still wrote {}", label, out_file),
    )?;
    ensure(
        out.stdout.trim().is_empty(),
        format!("{}: failed exec printed stdout: {}", label, one_line_preview(&out.stdout)),
    )?;
    let stderr = out.stderr.replace("\r\n", "\n");
    let line = stderr
        .lines()
        .find(|l| l.contains("scarpa-loop for "))
        .ok_or_else(|| {
            format!(
                "{}: stderr lacks typed `scarpa-loop for <path>: <reason>`: {}",
                label,
                one_line_preview(&out.stderr)
            )
        })?;
    let idx = line.find("scarpa-loop for ").unwrap();
    let rest = &line[idx + "scarpa-loop for ".len()..];
    let (_path_part, reason_part) = rest.split_once(':').ok_or_else(|| {
        format!(
            "{}: typed diagnostic lacks `: <reason>`: {}",
            label,
            one_line_preview(&out.stderr)
        )
    })?;
    let reason = reason_part.trim();
    ensure(!reason.is_empty(), format!("{}: empty typed reason: {}", label, line))?;
    let lower = reason.to_ascii_lowercase();
    ensure(
        reason_any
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

fn expect_render_typed_failure(
    ctx: &mut ScenarioCtx,
    args: &[&str],
    out_file: &str,
    label: &str,
    reason_any: &[&str],
) -> Result<String, String> {
    let out_path = ctx.path(out_file);
    ensure(
        !out_path.exists(),
        format!("{}: output {} unexpectedly pre-exists", label, out_file),
    )?;
    let out = ctx.run_cli(Tool::Loop, args)?;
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
        format!("{}: failed render still wrote {}", label, out_file),
    )?;
    ensure(
        out.stdout.trim().is_empty(),
        format!("{}: failed render printed stdout: {}", label, one_line_preview(&out.stdout)),
    )?;
    let stderr = out.stderr.replace("\r\n", "\n");
    let line = stderr
        .lines()
        .find(|l| l.contains("scarpa-loop for "))
        .ok_or_else(|| {
            format!(
                "{}: stderr lacks typed `scarpa-loop for <path>: <reason>`: {}",
                label,
                one_line_preview(&out.stderr)
            )
        })?;
    let idx = line.find("scarpa-loop for ").unwrap();
    let rest = &line[idx + "scarpa-loop for ".len()..];
    let (_path_part, reason_part) = rest.split_once(':').ok_or_else(|| {
        format!(
            "{}: typed diagnostic lacks `: <reason>`: {}",
            label,
            one_line_preview(&out.stderr)
        )
    })?;
    let reason = reason_part.trim();
    ensure(!reason.is_empty(), format!("{}: empty typed reason: {}", label, line))?;
    let lower = reason.to_ascii_lowercase();
    ensure(
        reason_any
            .iter()
            .any(|frag| lower.contains(&frag.to_ascii_lowercase())),
        format!(
            "{}: reason `{}` does not contain any of {:?}",
            label, reason, reason_any
        ),
    )?;
    Ok(reason.to_string())
}

fn check_length(rep: &PlanReport, id: &str, expected: f64, label: &str) -> Result<(), String> {
    let got = rep
        .length_of(id)
        .ok_or_else(|| format!("report lacks length_um {} ({})", id, label))?;
    ensure(
        (got - expected).abs() <= LENGTH_TOL_UM,
        format!(
            "length_um {} ({}) = {:.3}, expected {:.3} ± {:.2}",
            id, label, got, expected, LENGTH_TOL_UM
        ),
    )
}

fn check_positive_length(rep: &PlanReport, id: &str, label: &str) -> Result<f64, String> {
    let got = rep
        .length_of(id)
        .ok_or_else(|| format!("report lacks length_um {} ({})", id, label))?;
    ensure(
        got.is_finite() && got > 0.0,
        format!("length_um {} ({}) = {} is not positive/finite", id, label, got),
    )?;
    Ok(got)
}

fn check_area(rep: &PlanReport, id: &str, expected: f64, label: &str) -> Result<(), String> {
    let got = rep
        .area_of(id)
        .ok_or_else(|| format!("report lacks area_um2 {} ({})", id, label))?;
    ensure(
        (got - expected).abs() <= AREA_TOL_UM2,
        format!(
            "area_um2 {} ({}) = {:.3}, expected {:.3} ± {:.2}",
            id, label, got, expected, AREA_TOL_UM2
        ),
    )
}

fn svg_px_x(um: f64) -> f64 {
    um * 0.001 * PX_PER_MM
}

fn svg_px_y(um_y: f64, page_h_um: f64) -> f64 {
    (page_h_um - um_y) * 0.001 * PX_PER_MM
}

fn expect_entity_endpoints_px(
    els: &[crate::svg::SvgElement],
    id: &str,
    expected_paper_um: [(f64, f64); 2],
    page_h_um: f64,
    tol_px: f64,
    label: &str,
) -> Result<(), String> {
    let got = entity_line_endpoints_px(els, id)?;
    ensure(
        !got.is_empty(),
        format!("{}: render lacks geometry for entity {}", label, id),
    )?;
    let want = [
        (
            svg_px_x(expected_paper_um[0].0),
            svg_px_y(expected_paper_um[0].1, page_h_um),
        ),
        (
            svg_px_x(expected_paper_um[1].0),
            svg_px_y(expected_paper_um[1].1, page_h_um),
        ),
    ];
    let near = |a: (f64, f64), b: (f64, f64)| {
        (a.0 - b.0).abs() <= tol_px && (a.1 - b.1).abs() <= tol_px
    };
    for pair in &got {
        let forward = near(pair.0, want[0]) && near(pair.1, want[1]);
        let reverse = near(pair.0, want[1]) && near(pair.1, want[0]);
        if forward || reverse {
            return Ok(());
        }
    }
    Err(format!(
        "{}: entity {} rendered endpoints {:?} do not match expected paper points ({:.3},{:.3})-({:.3},{:.3}) (px)",
        label, id, got, want[0].0, want[0].1, want[1].0, want[1].1
    ))
}

fn check_plan_shape_after_create(plan: &crate::model::PlanDoc) -> Result<(), String> {
    let layout = plan.sheet("layout1").ok_or("plan lacks sheet layout1")?;
    ensure(
        layout.id == "layout1"
            && layout.name == "Layout1"
            && (layout.paper_width_um - A3_W as f64).abs() < 1e-6
            && (layout.paper_height_um - A3_H as f64).abs() < 1e-6
            && layout.entities.is_empty()
            && layout.viewports.len() == 1,
        format!(
            "layout1 after import expected Layout1 A3 empty with 1 viewport, got {:?} {}x{} entities={} viewports={}",
            layout.name,
            layout.paper_width_um,
            layout.paper_height_um,
            layout.entities.len(),
            layout.viewports.len()
        ),
    )?;
    let vp = &layout.viewports[0];
    ensure(
        vp.id == "vp1"
            && (vp.center_um.x - 210_000.0).abs() < 1e-6
            && (vp.center_um.y - 148_500.0).abs() < 1e-6
            && (vp.width_um - A3_W as f64).abs() < 1e-6
            && (vp.height_um - A3_H as f64).abs() < 1e-6
            && (vp.model_center_um.x - 210_000.0).abs() < 1e-6
            && (vp.model_center_um.y - 148_500.0).abs() < 1e-6
            && vp.scale_denominator == 1
            && vp.rotation_mdeg == 0
            && !vp.locked,
        format!("default vp1 not full-page 1:1: {:?}", vp),
    )?;
    Ok(())
}

fn check_viewport_100(vp: &PlanViewport) -> Result<(), String> {
    ensure(
        vp.id == "vp1"
            && (vp.center_um.x - VIEWPORT_CENTER[0] as f64).abs() < 1e-6
            && (vp.center_um.y - VIEWPORT_CENTER[1] as f64).abs() < 1e-6
            && (vp.width_um - VIEWPORT_W as f64).abs() < 1e-6
            && (vp.height_um - VIEWPORT_H as f64).abs() < 1e-6
            && (vp.model_center_um.x - MODEL_CENTER[0] as f64).abs() < 1e-6
            && (vp.model_center_um.y - MODEL_CENTER[1] as f64).abs() < 1e-6
            && vp.scale_denominator == 100
            && vp.rotation_mdeg == 0
            && !vp.locked,
        format!("layout1 vp1 not 1:100 centred with model_center: {:?}", vp),
    )
}

fn check_a4_sheet(sheet: &PlanSheet, entities: usize) -> Result<(), String> {
    ensure(
        sheet.id == A4_ID
            && sheet.name == A4_NAME
            && (sheet.paper_width_um - A4_W as f64).abs() < 1e-6
            && (sheet.paper_height_um - A4_H as f64).abs() < 1e-6
            && sheet.entities.len() == entities
            && sheet.viewports.is_empty(),
        format!(
            "sheet a4 drift: id={} name={} paper={}x{} entities={} viewports={}",
            sheet.id,
            sheet.name,
            sheet.paper_width_um,
            sheet.paper_height_um,
            sheet.entities.len(),
            sheet.viewports.len()
        ),
    )
}

fn check_entity_metadata(e: &PlanEntity, kind: &str) -> Result<(), String> {
    ensure(
        e.kind == kind
            && e.layer == LAYER
            && e.state == "confirmed"
            && e.provenance == "declared"
            && e.sensed_id == ""
            && (e.residual_um - 0.0).abs() <= 1e-9
            && (e.confidence - 1.0).abs() <= 1e-9,
        format!(
            "entity {} metadata drift: kind={} layer={} state={} provenance={}",
            e.id, e.kind, e.layer, e.state, e.provenance
        ),
    )
}



// ---------------------------------------------------------------------------
// Scenario
// ---------------------------------------------------------------------------

pub fn run(ctx: &mut ScenarioCtx) {
    let mut preview_after_sha = String::new();
    let mut svg_scale100 = String::new();

    // 1. Blank schema-10 plan via import-sensed; default layout1/vp1 1:1.
    ctx.run_step("setup.blank_plan", |ctx| {
        let text = blank_sensed_json();
        ctx.write_text("blank.sensed.json", &text)?;
        let sensed = parse_sensed_str(&text)?;
        validate_sensed_doc(&sensed)?;
        ensure(sensed.entities.is_empty(), "blank sensed fixture must have no entities")?;
        run_plan_verb(
            ctx,
            &["import-sensed", "blank.sensed.json", "blank.scarpa"],
            "blank.scarpa",
            "blank.rerun.scarpa",
        )?;
        read_scarpa_checked(ctx, "blank.scarpa")?;
        let plan = export_plan_json(ctx, "blank.scarpa", "blank.json")?;
        ensure(
            plan.name == PLAN_NAME
                && plan.entities.is_empty()
                && plan.next_id == 1
                && plan.layers.len() == 1
                && plan.layers[0].name == "0"
                && plan.sheets.len() == 1,
            format!(
                "blank plan expected name={} entities=0 sheets=1 next_id=1 layers=[0], got name={} entities={} sheets={} next_id={}",
                PLAN_NAME,
                plan.name,
                plan.entities.len(),
                plan.sheets.len(),
                plan.next_id
            ),
        )?;
        check_plan_shape_after_create(&plan)?;
        validate_plan_doc(&plan)?;
        let rep = report_of(ctx, "blank.scarpa")?;
        check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 0)?;
        ensure(
            rep.sheets_count == 1
                && rep.sheets.len() == 1
                && rep.sheets[0].id == "layout1"
                && rep.sheets[0].entities == 0
                && rep.sheets[0].viewports == 1
                && (rep.sheets[0].paper_width_um - A3_W as f64).abs() < 1e-6
                && (rep.sheets[0].paper_height_um - A3_H as f64).abs() < 1e-6
                && rep.entities.total == 0
                && rep.register.derived == 0,
            format!(
                "blank schema-10 report drift: sheets={} sheets_count={} entities={} derived={}",
                rep.sheets.len(),
                rep.sheets_count,
                rep.entities.total,
                rep.register.derived
            ),
        )?;
        ctx.note("blank schema-10 plan: default sheet layout1/vp1 full-page 1:1, 0 entities, DERIVED 0");
        Ok(())
    });

    // 2. sheet.create A4 via exec.
    ctx.run_step("exec.sheet_create", |ctx| {
        let args = json!({
            "id": A4_ID,
            "name": A4_NAME,
            "width_um": A4_W,
            "height_um": A4_H
        });
        let env = make_envelope(
            "sheet.create",
            1,
            "agent",
            "sheets-agent",
            "commit",
            args.clone(),
        );
        write_envelope(ctx, "sheet-a4.json", &env)?;
        let doc = commit_exec(
            ctx,
            "blank.scarpa",
            "sheet-a4.json",
            "s1.scarpa",
            "sheet.create",
            "agent",
            "sheets-agent",
            &args,
            None,
            0,
        )?;
        let _ = doc;
        let plan = export_plan_json(ctx, "s1.scarpa", "s1.json")?;
        validate_plan_doc(&plan)?;
        ensure(
            plan.sheets.len() == 2 && plan.sheets[0].id == "layout1" && plan.sheets[1].id == A4_ID,
            format!(
                "sheet.create expected sheets [layout1, a4], got {:?}",
                plan.sheets.iter().map(|s| &s.id).collect::<Vec<_>>()
            ),
        )?;
        check_plan_shape_after_create(&plan)?;
        check_a4_sheet(&plan.sheets[1], 0)?;
        ensure(
            plan.entities.is_empty() && plan.next_id == 1,
            "sheet.create changed model entities/next_id",
        )?;
        let rep = report_of(ctx, "s1.scarpa")?;
        check_report_matches_plan(&rep, &plan)?;
        ensure(
            rep.sheets_count == 2
                && rep.sheets[1].id == A4_ID
                && rep.sheets[1].entities == 0
                && rep.sheets[1].viewports == 0
                && (rep.sheets[1].paper_width_um - A4_W as f64).abs() < 1e-6
                && (rep.sheets[1].paper_height_um - A4_H as f64).abs() < 1e-6,
            format!("report after sheet.create drift: {:?}", rep.sheets)
        )?;
        ctx.note("exec sheet.create: a4 sheet added (A4 paper, 0 entities, 0 viewports); report sheets=2");
        Ok(())
    });

    // 3. sheet.viewport.delete vp1 then sheet.viewport.create 1:100 on layout1.
    ctx.run_step("exec.viewport_delete_create", |ctx| {
        let del_args = json!({"sheet_id": "layout1", "viewport_id": "vp1"});
        let env = make_envelope(
            "sheet.viewport.delete",
            1,
            "agent",
            "sheets-agent",
            "commit",
            del_args.clone(),
        );
        write_envelope(ctx, "vp-delete.json", &env)?;
        commit_exec(
            ctx,
            "s1.scarpa",
            "vp-delete.json",
            "s2.scarpa",
            "sheet.viewport.delete",
            "agent",
            "sheets-agent",
            &del_args,
            None,
            0,
        )?;
        let plan = export_plan_json(ctx, "s2.scarpa", "s2.json")?;
        validate_plan_doc(&plan)?;
        ensure(
            plan.sheets[0].viewports.is_empty(),
            "sheet.viewport.delete left a viewport on layout1",
        )?;

        let create_args = json!({
            "sheet_id": "layout1",
            "id": "vp1",
            "center_um": VIEWPORT_CENTER,
            "width_um": VIEWPORT_W,
            "height_um": VIEWPORT_H,
            "model_center_um": MODEL_CENTER,
            "scale_denominator": 100,
            "rotation_mdeg": 0,
            "locked": false
        });
        let env = make_envelope(
            "sheet.viewport.create",
            1,
            "agent",
            "sheets-agent",
            "commit",
            create_args.clone(),
        );
        write_envelope(ctx, "vp-create.json", &env)?;
        let doc = commit_exec(
            ctx,
            "s2.scarpa",
            "vp-create.json",
            "s3.scarpa",
            "sheet.viewport.create",
            "agent",
            "sheets-agent",
            &create_args,
            None,
            0,
        )?;
        // Contract: sheet.viewport.create returns the viewport id (either in
        // result or affected_ids).
        ensure(
            doc.change.affected_ids.iter().any(|x| x == "vp1")
                || doc.result.to_string().contains("\"vp1\""),
            format!(
                "sheet.viewport.create did not return viewport id vp1: result={} affected={:?}",
                doc.result, doc.change.affected_ids
            ),
        )?;
        let plan = export_plan_json(ctx, "s3.scarpa", "s3.json")?;
        validate_plan_doc(&plan)?;
        ensure(
            plan.sheets[0].viewports.len() == 1,
            "sheet.viewport.create did not add exactly 1 viewport",
        )?;
        check_viewport_100(&plan.sheets[0].viewports[0])?;
        check_a4_sheet(&plan.sheets[1], 0)?;
        ensure(
            plan.entities.is_empty() && plan.next_id == 1,
            "viewport commands changed model entities/next_id",
        )?;
        let rep = report_of(ctx, "s3.scarpa")?;
        check_report_matches_plan(&rep, &plan)?;
        ensure(
            rep.sheets[0].viewports == 1 && rep.sheets[1].viewports == 0,
            format!("report viewport counts after create drift: {:?}", rep.sheets)
        )?;
        ctx.note("sheet.viewport.delete vp1 + create vp1 1:100 centred (300x200 mm window on A3, model_center 6m,4m)");
        Ok(())
    });

    // 4. Create true-size model entities e1..e6 via exec (no sheet_id).
    ctx.run_step("exec.model_entities", |ctx| {
        let entities: [(&str, &str, &str, Value); 6] = [
            (
                "e1",
                "drawing.line.create",
                "model-wall.json",
                json!({"layer": LAYER, "a_um": [0, 0], "b_um": [12_000_000, 0]}),
            ),
            (
                "e2",
                "drawing.polyline.create",
                "model-room.json",
                json!({
                    "layer": LAYER,
                    "points_um": [
                        [1_000_000, 1_000_000],
                        [11_000_000, 1_000_000],
                        [11_000_000, 9_000_000],
                        [1_000_000, 9_000_000]
                    ],
                    "closed": true
                }),
            ),
            (
                "e3",
                "drawing.circle.create",
                "model-circle.json",
                json!({"layer": LAYER, "center_um": [3_000_000, 6_000_000], "radius_um": 1_000_000}),
            ),
            (
                "e4",
                "drawing.ellipse.create",
                "model-ellipse.json",
                json!({
                    "layer": LAYER,
                    "center_um": [9_000_000, 6_000_000],
                    "major_radius_um": 1_500_000,
                    "minor_radius_um": 1_000_000
                }),
            ),
            (
                "e5",
                "drawing.spline.create",
                "model-spline.json",
                json!({
                    "layer": LAYER,
                    "control_points_um": [
                        [4_000_000, 2_000_000],
                        [5_000_000, 3_000_000],
                        [6_000_000, 2_000_000],
                        [7_000_000, 3_000_000]
                    ]
                }),
            ),
            (
                "e6",
                "drawing.line.create",
                "model-cross.json",
                json!({"layer": LAYER, "a_um": [6_000_000, -1_000_000], "b_um": [6_000_000, 2_000_000]}),
            ),
        ];
        let mut prev = "s3.scarpa".to_string();
        for (i, (eid, name, env_file, args)) in entities.iter().enumerate() {
            let env = make_envelope(name, 1, "agent", "model-agent", "commit", args.clone());
            write_envelope(ctx, env_file, &env)?;
            let out = format!("m{}.scarpa", i + 1);
            commit_exec(
                ctx,
                &prev,
                env_file,
                &out,
                name,
                "agent",
                "model-agent",
                args,
                Some(eid),
                0,
            )?;
            prev = out;
        }
        let plan = export_plan_json(ctx, &prev, "model6.json")?;
        validate_plan_doc(&plan)?;
        ensure(
            plan.entities.len() == 6 && plan.next_id == 7,
            format!(
                "model entity creation expected 6 model entities/next_id 7, got {}/{}",
                plan.entities.len(),
                plan.next_id
            ),
        )?;
        for sheet in &plan.sheets {
            ensure(
                sheet.entities.is_empty(),
                format!("model entity creation leaked into sheet {} paper entities", sheet.id),
            )?;
        }
        check_viewport_100(&plan.sheets[0].viewports[0])?;
        check_a4_sheet(&plan.sheets[1], 0)?;
        ctx.note("model e1..e6 at true size: 12 m wall, 10x8 m room, r=1 m circle, 1.5x1 m ellipse, cubic spline, 3 m crossing line");
        Ok(())
    });

    // 5. Preview + commit a paper text with sheet_id: predicted entity id e7.
    ctx.run_step("exec.paper_preview_commit", |ctx| {
        let args = json!({
            "layer": LAYER,
            "position_um": [60_000, 260_000],
            "height_um": 5000,
            "text": "A3 PLAN 1:100",
            "sheet_id": "layout1"
        });
        let env = make_envelope(
            "drawing.text.create",
            1,
            "agent",
            "paper-agent",
            "commit",
            args.clone(),
        );
        write_envelope(ctx, "paper-text-a3.json", &env)?;
        let files_before = dir_file_names(&ctx.dir)?;
        let input_bytes = ctx.read_bytes("m6.scarpa")?;
        let input_sha = sha256_hex(&input_bytes);
        let out = ctx.run_cli_ok(
            Tool::Loop,
            &["exec", "m6.scarpa", "paper-text-a3.json", "--preview"],
        )?;
        let files_after = dir_file_names(&ctx.dir)?;
        ensure(
            files_before == files_after,
            format!("preview changed files: {:?} -> {:?}", files_before, files_after),
        )?;
        ensure(
            ctx.read_bytes("m6.scarpa")? == input_bytes,
            "preview modified input m6.scarpa",
        )?;
        let doc = parse_command_result(&out.stdout)?;
        check_result_common(
            &doc,
            "drawing.text.create",
            "agent",
            "paper-agent",
            "preview",
            &args,
            &input_sha,
            None,
            0,
        )?;
        ensure(
            doc.result.get("entity_id").and_then(|v| v.as_str()) == Some("e7"),
            format!("preview predicted entity_id {:?} != e7", doc.result.get("entity_id")),
        )?;
        ensure(
            doc.change.affected_ids == vec!["e7".to_string()],
            format!("preview affected_ids {:?} != [e7]", doc.change.affected_ids),
        )?;
        preview_after_sha = doc.change.after_sha256.clone();

        let out = ctx.run_cli_ok(
            Tool::Loop,
            &["exec", "m6.scarpa", "paper-text-a3.json", "--out", "p1.scarpa"],
        )?;
        let doc = parse_command_result(&out.stdout)?;
        let out_bytes = ctx.read_bytes("p1.scarpa")?;
        let out_sha = sha256_hex(&out_bytes);
        read_scarpa_checked(ctx, "p1.scarpa")?;
        check_result_common(
            &doc,
            "drawing.text.create",
            "agent",
            "paper-agent",
            "commit",
            &args,
            &input_sha,
            Some(&out_sha),
            0,
        )?;
        ensure(
            doc.result.get("entity_id").and_then(|v| v.as_str()) == Some("e7"),
            "commit entity_id != preview predicted e7",
        )?;
        ensure(
            doc.change.affected_ids == vec!["e7".to_string()],
            "commit affected_ids != predicted id e7",
        )?;
        ensure(
            preview_after_sha == out_sha,
            format!(
                "preview after_sha256 {} != committed output sha256 {}",
                preview_after_sha, out_sha
            ),
        )?;
        let plan = export_plan_json(ctx, "p1.scarpa", "p1.json")?;
        validate_plan_doc(&plan)?;
        ensure(
            plan.entities.len() == 6 && plan.next_id == 8,
            "paper entity commit changed model entities/next_id",
        )?;
        let layout = plan.sheet("layout1").ok_or("plan lacks layout1")?;
        ensure(
            layout.entities.len() == 1 && layout.entities[0].id == "e7",
            format!(
                "paper text e7 not created on layout1 (entities={:?})",
                layout.entities.iter().map(|e| &e.id).collect::<Vec<_>>()
            ),
        )?;
        check_entity_metadata(&layout.entities[0], "text")?;
        ensure(
            layout.entities[0].text.as_deref() == Some("A3 PLAN 1:100")
                && layout.entities[0].height_um == Some(5000.0)
                && layout.entities[0].position_um == Some(PointUm::new(60_000.0, 260_000.0)),
            format!("paper text e7 geometry drift: {:?}", layout.entities[0])
        )?;
        ensure(
            plan.sheet("a4").map(|s| s.entities.is_empty()).unwrap_or(false),
            "paper text e7 leaked onto a4",
        )?;
        ctx.note("preview/commit with sheet_id: drawing.text.create predicted e7 == commit id, preview hash == commit hash, entity on layout1 paper");
        Ok(())
    });

    // 6. Create remaining paper entities e8..e12 on layout1/a4 via sheet_id.
    ctx.run_step("exec.paper_entities", |ctx| {
        let entities: [(&str, &str, &str, Value); 5] = [
            (
                "e8",
                "drawing.line.create",
                "paper-cross-line.json",
                json!({
                    "layer": LAYER,
                    "a_um": [200_000, 105_000],
                    "b_um": [200_000, 115_000],
                    "sheet_id": "layout1"
                }),
            ),
            (
                "e9",
                "drawing.text.create",
                "paper-text-a4.json",
                json!({
                    "layer": LAYER,
                    "position_um": [20_000, 180_000],
                    "height_um": 5000,
                    "text": "TITLEBLOCK A4",
                    "sheet_id": "a4"
                }),
            ),
            (
                "e10",
                "drawing.polyline.create",
                "paper-titleband.json",
                json!({
                    "layer": LAYER,
                    "points_um": [[15_000, 15_000], [280_000, 15_000], [280_000, 45_000]],
                    "sheet_id": "a4"
                }),
            ),
            (
                "e11",
                "drawing.line.create",
                "paper-rule.json",
                json!({
                    "layer": LAYER,
                    "a_um": [30_000, 120_000],
                    "b_um": [270_000, 120_000],
                    "sheet_id": "a4"
                }),
            ),
            (
                "e12",
                "drawing.line.create",
                "paper-tick.json",
                json!({
                    "layer": LAYER,
                    "a_um": [150_000, 80_000],
                    "b_um": [150_000, 160_000],
                    "sheet_id": "a4"
                }),
            ),
        ];
        let mut prev = "p1.scarpa".to_string();
        for (i, (eid, name, env_file, args)) in entities.iter().enumerate() {
            let env = make_envelope(name, 1, "agent", "paper-agent", "commit", args.clone());
            write_envelope(ctx, env_file, &env)?;
            let out = format!("p{}.scarpa", i + 2);
            commit_exec(
                ctx,
                &prev,
                env_file,
                &out,
                name,
                "agent",
                "paper-agent",
                args,
                Some(eid),
                0,
            )?;
            prev = out;
        }
        ctx.note("paper entities e8..e12 created with sheet_id on layout1 (text+line) and a4 (text+polyline+2 lines)");
        Ok(())
    });

    // 7. export-json final plan: sheets/viewports/paper entities exact.
    ctx.run_step("verify.export_json", |ctx| {
        let plan = export_plan_json(ctx, "p6.scarpa", "final.json")?;
        validate_plan_doc(&plan)?;
        ensure(
            plan.name == PLAN_NAME
                && plan.entities.len() == 6
                && plan.next_id == 13
                && plan.layers.len() == 1
                && plan.sheets.len() == 2,
            format!(
                "final plan header/shape drift: name={} model={} sheets={} next_id={} layers={}",
                plan.name,
                plan.entities.len(),
                plan.sheets.len(),
                plan.next_id,
                plan.layers.len()
            ),
        )?;
        // Model entities exact true-size geometry.
        let e1 = plan.entity("e1").ok_or("final plan lacks model e1")?;
        check_entity_metadata(e1, "line")?;
        ensure(
            e1.a_um == Some(PointUm::new(0.0, 0.0))
                && e1.b_um == Some(PointUm::new(12_000_000.0, 0.0)),
            format!("e1 wall geometry drift: {:?} -> {:?}", e1.a_um, e1.b_um),
        )?;
        let e2 = plan.entity("e2").ok_or("final plan lacks e2")?;
        check_entity_metadata(e2, "polyline")?;
        ensure(
            e2.closed == Some(true)
                && e2.points_um.len() == 4
                && e2.bulges_mdeg.is_empty()
                && e2.points_um[0] == PointUm::new(1_000_000.0, 1_000_000.0)
                && e2.points_um[1] == PointUm::new(11_000_000.0, 1_000_000.0)
                && e2.points_um[2] == PointUm::new(11_000_000.0, 9_000_000.0)
                && e2.points_um[3] == PointUm::new(1_000_000.0, 9_000_000.0),
            format!("e2 room geometry drift: closed={:?} points={:?}", e2.closed, e2.points_um)
        )?;
        let e3 = plan.entity("e3").ok_or("final plan lacks e3")?;
        check_entity_metadata(e3, "circle")?;
        ensure(
            e3.center_um == Some(PointUm::new(3_000_000.0, 6_000_000.0))
                && e3.radius_um == Some(1_000_000.0),
            format!("e3 circle drift: {:?} r={:?}", e3.center_um, e3.radius_um)
        )?;
        let e4 = plan.entity("e4").ok_or("final plan lacks e4")?;
        check_entity_metadata(e4, "ellipse")?;
        ensure(
            e4.center_um == Some(PointUm::new(9_000_000.0, 6_000_000.0))
                && e4.major_radius_um == Some(1_500_000.0)
                && e4.minor_radius_um == Some(1_000_000.0)
                && e4.rotation_mdeg == Some(0.0)
                && e4.start_mdeg == Some(0.0)
                && e4.sweep_mdeg == Some(360_000.0),
            format!(
                "e4 ellipse drift: center={:?} a={:?} b={:?} rot={:?} start={:?} sweep={:?}",
                e4.center_um, e4.major_radius_um, e4.minor_radius_um,
                e4.rotation_mdeg, e4.start_mdeg, e4.sweep_mdeg
            )
        )?;
        let e5 = plan.entity("e5").ok_or("final plan lacks e5")?;
        check_entity_metadata(e5, "spline")?;
        ensure(
            e5.control_points_um.len() == 4
                && e5.degree == Some(3.0)
                && e5.closed == Some(false)
                && e5.control_points_um[0] == PointUm::new(4_000_000.0, 2_000_000.0)
                && e5.control_points_um[3] == PointUm::new(7_000_000.0, 3_000_000.0),
            format!(
                "e5 spline drift: points={:?} degree={:?} closed={:?}",
                e5.control_points_um, e5.degree, e5.closed
            )
        )?;
        let e6 = plan.entity("e6").ok_or("final plan lacks e6")?;
        check_entity_metadata(e6, "line")?;
        ensure(
            e6.a_um == Some(PointUm::new(6_000_000.0, -1_000_000.0))
                && e6.b_um == Some(PointUm::new(6_000_000.0, 2_000_000.0)),
            format!("e6 cross line drift: {:?} -> {:?}", e6.a_um, e6.b_um)
        )?;

        let layout = plan.sheet("layout1").ok_or("final plan lacks layout1")?;
        ensure(
            layout.entities.len() == 2
                && layout.entities[0].id == "e7"
                && layout.entities[1].id == "e8"
                && layout.viewports.len() == 1,
            format!(
                "layout1 final shape drift: entities={:?} viewports={}",
                layout.entities.iter().map(|e| &e.id).collect::<Vec<_>>(),
                layout.viewports.len()
            ),
        )?;
        check_viewport_100(&layout.viewports[0])?;
        check_entity_metadata(&layout.entities[0], "text")?;
        ensure(
            layout.entities[0].text.as_deref() == Some("A3 PLAN 1:100")
                && layout.entities[0].height_um == Some(5000.0)
                && layout.entities[0].position_um == Some(PointUm::new(60_000.0, 260_000.0)),
            "paper text e7 fields drift",
        )?;
        check_entity_metadata(&layout.entities[1], "line")?;
        ensure(
            layout.entities[1].a_um == Some(PointUm::new(200_000.0, 105_000.0))
                && layout.entities[1].b_um == Some(PointUm::new(200_000.0, 115_000.0)),
            format!(
                "paper line e8 geometry drift: {:?} -> {:?}",
                layout.entities[1].a_um, layout.entities[1].b_um
            )
        )?;

        let a4 = plan.sheet(A4_ID).ok_or("final plan lacks sheet a4")?;
        check_a4_sheet(a4, 4)?;
        let ids: Vec<&str> = a4.entities.iter().map(|e| e.id.as_str()).collect();
        ensure(
            ids == vec!["e9", "e10", "e11", "e12"],
            format!("a4 paper entity ids {:?} != [e9,e10,e11,e12]", ids),
        )?;
        check_entity_metadata(&a4.entities[0], "text")?;
        ensure(
            a4.entities[0].text.as_deref() == Some("TITLEBLOCK A4")
                && a4.entities[0].position_um == Some(PointUm::new(20_000.0, 180_000.0)),
            "a4 paper text e9 fields drift",
        )?;
        check_entity_metadata(&a4.entities[1], "polyline")?;
        ensure(
            a4.entities[1].points_um
                == vec![
                    PointUm::new(15_000.0, 15_000.0),
                    PointUm::new(280_000.0, 15_000.0),
                    PointUm::new(280_000.0, 45_000.0),
                ]
                && a4.entities[1].closed == Some(false),
            format!("a4 polyline e10 drift: {:?}", a4.entities[1].points_um)
        )?;
        check_entity_metadata(&a4.entities[2], "line")?;
        ensure(
            a4.entities[2].a_um == Some(PointUm::new(30_000.0, 120_000.0))
                && a4.entities[2].b_um == Some(PointUm::new(270_000.0, 120_000.0)),
            "a4 line e11 geometry drift",
        )?;
        check_entity_metadata(&a4.entities[3], "line")?;
        ensure(
            a4.entities[3].a_um == Some(PointUm::new(150_000.0, 80_000.0))
                && a4.entities[3].b_um == Some(PointUm::new(150_000.0, 160_000.0)),
            "a4 line e12 geometry drift",
        )?;
        ctx.note("export-json final: 6 model + 2 layout1 paper + 4 a4 paper entities; sheets/viewports/paper flat fields validated");
        Ok(())
    });

    // 8. report: new sheets/sheet lines, counts over all entities, lengths/
    //    areas include every space, intersections model-only/per-sheet,
    //    DERIVED consistency.
    ctx.run_step("verify.report", |ctx| {
        let plan = parse_plan_checked(ctx, "final.json")?;
        let out = ctx.run_cli_ok(Tool::Loop, &["report", "p6.scarpa"])?;
        let rep = report_of(ctx, "p6.scarpa")?;
        check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 0)?;
        // Raw new lines present.
        let raw = out.stdout.replace("\r\n", "\n");
        let raw_lines: Vec<&str> = raw.lines().map(|l| l.trim_end()).collect();
        ensure(
            raw_lines.iter().any(|l| *l == "sheets 2"),
            format!("report stdout lacks `sheets 2` line: {}", raw)
        )?;
        ensure(
            raw_lines.iter().any(|l| {
                l.starts_with("sheet layout1 ")
                    && l.contains("entities=2")
                    && l.contains("viewports=1")
                    && l.contains("paper=")
            }),
            format!("report stdout lacks `sheet layout1 ...` line: {}", raw)
        )?;
        ensure(
            raw_lines.iter().any(|l| {
                l.starts_with("sheet a4 ")
                    && l.contains("entities=4")
                    && l.contains("viewports=0")
                    && l.contains("paper=")
            }),
            format!("report stdout lacks `sheet a4 ...` line: {}", raw)
        )?;
        ensure(
            rep.sheets_count == 2
                && rep.sheets.len() == 2
                && rep.sheets[0].entities == 2
                && rep.sheets[0].viewports == 1
                && (rep.sheets[0].paper_width_um - A3_W as f64).abs() < 1e-6
                && (rep.sheets[0].paper_height_um - A3_H as f64).abs() < 1e-6
                && rep.sheets[1].entities == 4
                && rep.sheets[1].viewports == 0
                && (rep.sheets[1].paper_width_um - A4_W as f64).abs() < 1e-6
                && (rep.sheets[1].paper_height_um - A4_H as f64).abs() < 1e-6,
            format!("parsed sheet report lines drift: {:?}", rep.sheets)
        )?;
        let e = &rep.entities;
        ensure(
            e.total == 12
                && e.confirmed == 12
                && e.proposed == 0
                && e.lines == 5
                && e.polylines == 2
                && e.arcs == 0
                && e.circles == 1
                && e.ellipses == 1
                && e.splines == 1
                && e.texts == 2,
            format!(
                "report entity counts drift: total={} confirmed={} lines={} polylines={} arcs={} circles={} ellipses={} splines={} texts={}",
                e.total, e.confirmed, e.lines, e.polylines, e.arcs, e.circles, e.ellipses, e.splines, e.texts
            ),
        )?;
        let layer = rep
            .layers
            .iter()
            .find(|l| l.name == LAYER)
            .ok_or_else(|| format!("report lacks layer {}", LAYER))?;
        ensure(
            layer.entities == 12,
            format!("report layer {} entities={} expected 12 (model + sheets)", LAYER, layer.entities)
        )?;

        // Lengths over all entities (model + sheets).
        check_length(&rep, "e1", 12_000_000.0, "model 12 m wall")?;
        check_length(&rep, "e2", 36_000_000.0, "model 10x8 m room perimeter")?;
        let circle_len = 2.0 * std::f64::consts::PI * 1_000_000.0;
        check_length(&rep, "e3", circle_len, "model circle circumference")?;
        let ellipse_len = check_positive_length(&rep, "e4", "model full ellipse")?;
        let ellipse_min = 2.0 * std::f64::consts::PI * 1_000_000.0;
        let ellipse_max = 2.0 * std::f64::consts::PI * 1_500_000.0;
        ensure(
            ellipse_len >= ellipse_min - 1.0 && ellipse_len <= ellipse_max + 1.0,
            format!(
                "ellipse length {:.3} outside [2πb, 2πa] [{:.3}, {:.3}]",
                ellipse_len, ellipse_min, ellipse_max
            ),
        )?;
        let spline_len = check_positive_length(&rep, "e5", "model cubic spline")?;
        ensure(
            spline_len > 3_000_000.0,
            format!("spline length {:.3} should exceed its 3 m horizontal span", spline_len),
        )?;
        check_length(&rep, "e6", 3_000_000.0, "model crossing line")?;
        ensure(rep.length_of("e7").is_none(), "paper text e7 must have no length_um")?;
        check_length(&rep, "e8", 10_000.0, "layout1 paper line")?;
        ensure(rep.length_of("e9").is_none(), "paper text e9 must have no length_um")?;
        check_length(&rep, "e10", 295_000.0, "a4 titleband polyline")?;
        check_length(&rep, "e11", 240_000.0, "a4 paper rule")?;
        check_length(&rep, "e12", 80_000.0, "a4 paper tick")?;

        // Areas over all entities.
        check_area(&rep, "e2", 80_000_000_000_000.0, "room 10x8 m area")?;
        check_area(&rep, "e3", std::f64::consts::PI * 1_000_000_000_000.0, "circle area")?;
        check_area(
            &rep,
            "e4",
            std::f64::consts::PI * 1_500_000_000_000.0,
            "full ellipse area πab",
        )?;
        for id in ["e5", "e10", "e11", "e12"] {
            ensure(
                rep.area_of(id).is_none(),
                format!("open entity {} must have no area, got {:?}", id, rep.area_of(id))
            )?;
        }

        // Intersections: 2 proper in model space (wall x e6, room bottom x e6)
        // and 1 proper on sheet a4 paper (e11 x e12); the layout1 paper line
        // e8 visually crosses the rendered model wall but is never counted
        // across spaces.
        expect_intersections(
            &rep,
            &[
                ExpectIntersection {
                    a: "e1",
                    b: "e6",
                    kind: "proper",
                    at: Some((6_000_000.0, 0.0)),
                },
                ExpectIntersection {
                    a: "e2",
                    b: "e6",
                    kind: "proper",
                    at: Some((6_000_000.0, 1_000_000.0)),
                },
                ExpectIntersection {
                    a: "e11",
                    b: "e12",
                    kind: "proper",
                    at: Some((150_000.0, 120_000.0)),
                },
            ],
        )?;
        check_intersection_kinds(&rep, 3, 0, 0)?;
        let printed = rep.lengths.len() as i64 + rep.areas.len() as i64 + rep.intersections.len() as i64;
        ensure(
            rep.register.derived == printed && printed == 16,
            format!(
                "DERIVED {} != printed numeric values {} (expected 16: {} lengths + {} areas + {} intersections)",
                rep.register.derived,
                printed,
                rep.lengths.len(),
                rep.areas.len(),
                rep.intersections.len()
            ),
        )?;
        ctx.note(format!(
            "report: sheets=2, sheet layout1 entities=2 viewports=1 A3, sheet a4 entities=4 viewports=0 A4; 12 entities; lengths/areas include all spaces; 3 proper intersections (2 model + 1 a4 paper, 0 cross-space); DERIVED={}",
            rep.register.derived
        ));
        Ok(())
    });

    // 9. render --sheet layout1: clipPath rect, transformed model geometry,
    //    paper text/line, viewport frame not plotted, deterministic re-render;
    //    render --sheet a4 shows paper entities only.
    ctx.run_step("verify.render_sheet", |ctx| {
        ctx.run_cli_ok(
            Tool::Loop,
            &["render", "p6.scarpa", "sheet-layout1.svg", "--sheet", "layout1"],
        )?;
        let svg = ctx.read_text("sheet-layout1.svg")?;
        check_svg(
            &svg,
            &SvgExpectations {
                plan_name: PLAN_NAME,
                proposed_geometry: false,
            },
        )?;
        let text = xml_unescape_basic(&svg_plain_text(&svg));
        let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
        ensure(
            compact.contains("A3 PLAN 1:100"),
            "layout1 SVG lacks paper text entity `A3 PLAN 1:100`",
        )?;
        ensure(
            !compact.contains("TITLEBLOCK A4"),
            "layout1 SVG unexpectedly includes a4 paper text",
        )?;
        let els = scan_svg_elements(&svg);
        let clips = clip_path_rects(&svg);
        let vp_rect = SvgRect {
            x: svg_px_x(60_000.0),
            y: svg_px_y(250_000.0, A3_H as f64),
            width: svg_px_x(300_000.0),
            height: svg_px_y(50_000.0, A3_H as f64) - svg_px_y(250_000.0, A3_H as f64),
        };
        ensure(
            (vp_rect.width - 1133.85).abs() < 0.01 && (vp_rect.height - 755.9).abs() < 0.01,
            format!("test viewport rect expectation math: {:?}", vp_rect),
        )?;
        let matching_clip = clips
            .iter()
            .find(|(id, r)| !id.is_empty() && r.matches(&vp_rect, 0.05));
        let (clip_id, _) = matching_clip.ok_or_else(|| {
            format!(
                "layout1 SVG lacks clipPath rect matching viewport window {:?}; found {:?}",
                vp_rect, clips
            )
        })?;
        // Viewport frame/rect itself must not be plotted.
        let visible_rects = visible_rects_matching(&svg, &vp_rect, 0.05);
        ensure(
            visible_rects.is_empty(),
            format!("viewport frame rect is plotted outside defs: {:?}", visible_rects),
        )?;
        let visible_lines = visible_frame_lines_on_rect(&svg, &vp_rect, 0.05);
        ensure(
            visible_lines.is_empty(),
            format!("viewport frame lines are plotted: {:?}", visible_lines),
        )?;
        // Transformed model geometry: wall e1 at paper (150000,110000)-(270000,110000)
        // at 1:100; crossing line e6 at (210000,100000)-(210000,130000).
        expect_entity_endpoints_px(
            &els,
            "e1",
            [(150_000.0, 110_000.0), (270_000.0, 110_000.0)],
            A3_H as f64,
            0.1,
            "layout1 1:100",
        )?;
        expect_entity_endpoints_px(
            &els,
            "e6",
            [(210_000.0, 100_000.0), (210_000.0, 130_000.0)],
            A3_H as f64,
            0.1,
            "layout1 1:100",
        )?;
        ensure(
            entity_clipped_by(&els, "e1", Some(clip_id)),
            format!("model wall e1 is not inside viewport clipPath `{}`", clip_id),
        )?;
        ensure(
            entity_clipped_by(&els, "e6", Some(clip_id)),
            "model crossing line e6 is not inside viewport clipPath",
        )?;
        // Circle e3: model (3m,6m) r=1m -> paper (180000,170000) r=10000.
        let circle_els = elements_with_entity(&els, "e3");
        ensure(
            !circle_els.is_empty() && entity_clipped_by(&els, "e3", Some(clip_id)),
            "render lacks clipped model circle e3",
        )?;
        if let Some(cel) = circle_els.iter().find(|e| e.tag == "circle") {
            let cx = attrs_f64(cel, "cx").ok_or("circle e3 lacks cx")?;
            let cy = attrs_f64(cel, "cy").ok_or("circle e3 lacks cy")?;
            let r = attrs_f64(cel, "r").ok_or("circle e3 lacks r")?;
            let m = element_transform(cel)?;
            let (cx, cy) = m.apply(cx, cy);
            let scale = (m.a * m.d - m.b * m.c).abs().sqrt();
            let want_cx = svg_px_x(180_000.0);
            let want_cy = svg_px_y(170_000.0, A3_H as f64);
            let want_r = svg_px_x(10_000.0);
            ensure(
                (cx - want_cx).abs() <= 0.2
                    && (cy - want_cy).abs() <= 0.2
                    && (r * scale - want_r).abs() <= 0.2,
                format!(
                    "circle e3 rendered at ({:.3},{:.3}) r={:.3}, expected ({:.3},{:.3}) r={:.3}",
                    cx, cy, r * scale, want_cx, want_cy, want_r
                ),
            )?;
        }
        // Ellipse e4 and spline e5 present and clipped.
        ensure(
            !elements_with_entity(&els, "e4").is_empty()
                && entity_clipped_by(&els, "e4", Some(clip_id)),
            "render lacks clipped model ellipse e4",
        )?;
        ensure(
            !elements_with_entity(&els, "e5").is_empty()
                && entity_clipped_by(&els, "e5", Some(clip_id)),
            "render lacks clipped model spline e5",
        )?;
        // Paper line e8 lies on top, not clipped by the model viewport clip.
        expect_entity_endpoints_px(
            &els,
            "e8",
            [(200_000.0, 105_000.0), (200_000.0, 115_000.0)],
            A3_H as f64,
            0.1,
            "layout1 paper",
        )?;
        ensure(
            !entity_clipped_by(&els, "e8", Some(clip_id)),
            "paper line e8 should not be clipped by the model viewport",
        )?;

        // Default sheet = first sheet (layout1), byte-identical to --sheet.
        ctx.run_cli_ok(Tool::Loop, &["render", "p6.scarpa", "sheet-default.svg"])?;
        let default_svg = ctx.read_text("sheet-default.svg")?;
        ensure(
            default_svg == svg,
            "default render (first sheet) differs from render --sheet layout1",
        )?;
        // Deterministic re-render.
        ctx.run_cli_ok(
            Tool::Loop,
            &["render", "p6.scarpa", "sheet-layout1.rerun.svg", "--sheet", "layout1"],
        )?;
        let svg_again = ctx.read_text("sheet-layout1.rerun.svg")?;
        ensure(
            svg == svg_again,
            format!(
                "render --sheet layout1 is not byte-identical on re-run ({} vs {} bytes)",
                svg.len(),
                svg_again.len()
            ),
        )?;
        svg_scale100 = svg.clone();

        // Sheet a4: paper entities only, no model viewport/clip rect.
        ctx.run_cli_ok(
            Tool::Loop,
            &["render", "p6.scarpa", "sheet-a4.svg", "--sheet", A4_ID],
        )?;
        let a4_svg = ctx.read_text("sheet-a4.svg")?;
        check_svg(
            &a4_svg,
            &SvgExpectations {
                plan_name: PLAN_NAME,
                proposed_geometry: false,
            },
        )?;
        let a4_text = xml_unescape_basic(&svg_plain_text(&a4_svg));
        let a4_compact = a4_text.split_whitespace().collect::<Vec<_>>().join(" ");
        ensure(
            a4_compact.contains("TITLEBLOCK A4")
                && !a4_compact.contains("A3 PLAN 1:100"),
            "a4 SVG paper text presence drift",
        )?;
        let a4_els = scan_svg_elements(&a4_svg);
        ensure(
            elements_with_entity(&a4_els, "e1").is_empty()
                && elements_with_entity(&a4_els, "e2").is_empty(),
            "a4 sheet has no viewport: model entities must not be rendered",
        )?;
        for id in ["e9", "e10", "e11", "e12"] {
            ensure(
                !elements_with_entity(&a4_els, id).is_empty(),
                format!("a4 SVG lacks paper entity {}", id),
            )?;
        }
        expect_entity_endpoints_px(
            &a4_els,
            "e11",
            [(30_000.0, 120_000.0), (270_000.0, 120_000.0)],
            A4_H as f64,
            0.1,
            "a4 paper",
        )?;
        ctx.note(format!(
            "render --sheet layout1: clipPath `{}` window ({:.3},{:.3}) {:.3}x{:.3}px; wall e1 transformed to (150000,110000)-(270000,110000) um; paper text/line on top; no viewport frame; default==--sheet; byte-identical re-run ({} bytes); --sheet a4 paper-only",
            clip_id, vp_rect.x, vp_rect.y, vp_rect.width, vp_rect.height, svg.len()
        ));
        Ok(())
    });

    // 10. Change viewport scale via sheet.viewport.set (1:100 -> 1:50):
    //     render changes accordingly; measurements unchanged.
    ctx.run_step("verify.viewport_set_scale", |ctx| {
        let args = json!({
            "sheet_id": "layout1",
            "viewport_id": "vp1",
            "scale_denominator": 50
        });
        let env = make_envelope(
            "sheet.viewport.set",
            1,
            "agent",
            "sheets-agent",
            "commit",
            args.clone(),
        );
        write_envelope(ctx, "vp-scale50.json", &env)?;
        commit_exec(
            ctx,
            "p6.scarpa",
            "vp-scale50.json",
            "scaled.scarpa",
            "sheet.viewport.set",
            "agent",
            "sheets-agent",
            &args,
            None,
            0,
        )?;
        let plan = export_plan_json(ctx, "scaled.scarpa", "scaled.json")?;
        validate_plan_doc(&plan)?;
        let vp = &plan.sheets[0].viewports[0];
        ensure(
            vp.scale_denominator == 50
                && vp.rotation_mdeg == 0
                && !vp.locked
                && (vp.center_um.x - VIEWPORT_CENTER[0] as f64).abs() < 1e-6
                && (vp.center_um.y - VIEWPORT_CENTER[1] as f64).abs() < 1e-6
                && (vp.width_um - VIEWPORT_W as f64).abs() < 1e-6
                && (vp.height_um - VIEWPORT_H as f64).abs() < 1e-6
                && (vp.model_center_um.x - MODEL_CENTER[0] as f64).abs() < 1e-6
                && (vp.model_center_um.y - MODEL_CENTER[1] as f64).abs() < 1e-6,
            format!("viewport.set scale_denominator=50 changed other fields: {:?}", vp),
        )?;
        ensure(
            plan.entities == parse_plan_checked(ctx, "final.json")?.entities
                && plan.sheets[0].entities == parse_plan_checked(ctx, "final.json")?.sheets[0].entities,
            "viewport.set changed plan entities",
        )?;
        let rep = report_of(ctx, "scaled.scarpa")?;
        check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 0)?;
        ensure(
            rep.intersections_count == 3
                && rep.length_of("e1").map(|v| (v - 12_000_000.0).abs() <= 0.01).unwrap_or(false)
                && rep.register.derived == 16,
            "viewport scale change altered report lengths/intersections/DERIVED",
        )?;

        ctx.run_cli_ok(
            Tool::Loop,
            &["render", "scaled.scarpa", "sheet-layout1-scale50.svg", "--sheet", "layout1"],
        )?;
        let svg50 = ctx.read_text("sheet-layout1-scale50.svg")?;
        ensure(
            svg50 != svg_scale100,
            "render --sheet did not change after viewport scale 1:100 -> 1:50",
        )?;
        check_svg(
            &svg50,
            &SvgExpectations {
                plan_name: PLAN_NAME,
                proposed_geometry: false,
            },
        )?;
        let els50 = scan_svg_elements(&svg50);
        // At 1:50, model wall e1 maps to paper (90000,70000)-(330000,70000).
        expect_entity_endpoints_px(
            &els50,
            "e1",
            [(90_000.0, 70_000.0), (330_000.0, 70_000.0)],
            A3_H as f64,
            0.1,
            "layout1 1:50",
        )?;
        // Clip window unchanged.
        let clips50 = clip_path_rects(&svg50);
        let vp_rect = SvgRect {
            x: svg_px_x(60_000.0),
            y: svg_px_y(250_000.0, A3_H as f64),
            width: svg_px_x(300_000.0),
            height: svg_px_y(50_000.0, A3_H as f64) - svg_px_y(250_000.0, A3_H as f64),
        };
        ensure(
            clips50.iter().any(|(id, r)| !id.is_empty() && r.matches(&vp_rect, 0.05)),
            format!("scale-50 render lost viewport clipPath rect: {:?}", clips50),
        )?;
        ctx.run_cli_ok(
            Tool::Loop,
            &["render", "scaled.scarpa", "sheet-layout1-scale50.rerun.svg", "--sheet", "layout1"],
        )?;
        let svg50_again = ctx.read_text("sheet-layout1-scale50.rerun.svg")?;
        ensure(
            svg50 == svg50_again,
            "scale-50 render is not byte-identical on re-run",
        )?;
        ctx.note("sheet.viewport.set scale 1:100 -> 1:50: vp1 fields preserved, report unchanged (lengths/areas/intersections/DERIVED), SVG changed with wall e1 at (90000,70000)-(330000,70000) um, clip unchanged, deterministic");
        Ok(())
    });

    // 11. Catalog: 31 commands incl. sheet commands + optional sheet_id on
    //     drawing.*.create, deterministic.
    ctx.run_step("catalog.sheet_commands", |ctx| {
        let first = ctx.run_cli_ok(Tool::Loop, &["commands", "--json"])?;
        let second = ctx.run_cli_ok(Tool::Loop, &["commands", "--json"])?;
        ensure(
            first.stdout == second.stdout,
            "commands --json output is not deterministic",
        )?;
        let entries = parse_command_catalog_full(&first.stdout)?;
        ensure(
            entries.len() == EXPECTED_CATALOG_COUNT && EXPECTED_CATALOG_COUNT == 31,
            format!(
                "catalog has {} commands, expected 31",
                entries.len()
            ),
        )?;
        for name in [
            "sheet.create",
            "sheet.viewport.create",
            "sheet.viewport.set",
            "sheet.viewport.delete",
        ] {
            let entry = entries
                .iter()
                .find(|e| e.name == name)
                .ok_or_else(|| format!("catalog lacks sheet command `{}`", name))?;
            ensure(
                entry.version == 1 && entry.mutates == "document" && !entry.undoable,
                format!(
                    "catalog `{}` version/mutates/undoable drift: {}/{}/{}",
                    name, entry.version, entry.mutates, entry.undoable
                ),
            )?;
            let spec = EXPECTED_NEW_ARGS
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, a)| *a)
                .ok_or_else(|| format!("test spec missing `{}`", name))?;
            for (arg_name, required) in spec {
                let arg = entry
                    .args
                    .iter()
                    .find(|a| a.name == *arg_name)
                    .ok_or_else(|| format!("catalog `{}` lacks arg `{}`", name, arg_name))?;
                ensure(
                    arg.required == *required && !arg.ty.trim().is_empty(),
                    format!(
                        "catalog `{}` arg `{}` required={} type=`{}` (expected required={})",
                        name, arg_name, arg.required, arg.ty, required
                    ),
                )?;
            }
            let mut got: Vec<&str> = entry.args.iter().map(|a| a.name.as_str()).collect();
            got.sort();
            let mut want: Vec<&str> = spec.iter().map(|(n, _)| *n).collect();
            want.sort();
            ensure(
                got == want,
                format!("catalog `{}` args {:?} != expected {:?}", name, got, want),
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
            let entry = entries
                .iter()
                .find(|e| e.name == name)
                .ok_or_else(|| format!("catalog lacks `{}`", name))?;
            let sheet_id = entry
                .args
                .iter()
                .find(|a| a.name == "sheet_id")
                .ok_or_else(|| format!("catalog `{}` lacks optional sheet_id arg", name))?;
            ensure(
                !sheet_id.required && !sheet_id.ty.trim().is_empty(),
                format!("catalog `{}` sheet_id must be optional typed arg", name),
            )?;
        }
        ctx.note("catalog: 31 commands deterministic; sheet.create/viewport.create/set/delete typed args present; all 7 drawing.*.create carry optional sheet_id");
        Ok(())
    });

    // 12. Schema-9 fixture migration smoke: committed fixture loads, report/
    //     export/render exit 0; accept --all re-encodes schema 10.
    ctx.run_step("migration.schema9_fixture", |ctx| {
        let fixture_path = ctx
            .repo_root
            .join("loop")
            .join("tests")
            .join("fixtures")
            .join("plan-schema9.scarpa");
        ensure(
            fixture_path.is_file(),
            format!(
                "committed schema-9 fixture missing: {}",
                fixture_path.display()
            ),
        )?;
        let bytes = fs::read(&fixture_path).map_err(|e| {
            format!("cannot read committed fixture {}: {}", fixture_path.display(), e)
        })?;
        ensure(
            scmb_schema_version(&bytes) == Some(9),
            format!(
                "schema-9 fixture does not have SCMB header schema_version 9 (got {:?})",
                scmb_schema_version(&bytes)
            ),
        )?;
        ctx.write_bytes("schema9.scarpa", &bytes)?;
        let plan_before = export_plan_json(ctx, "schema9.scarpa", "schema9.json")?;
        validate_plan_doc(&plan_before)?;
        check_plan_shape_after_create(&plan_before)?;
        ensure(
            plan_before.entities.len() == 12 && plan_before.next_id == 13,
            format!(
                "migrated schema-9 fixture expected 12 model entities/next_id 13, got {}/{}",
                plan_before.entities.len(),
                plan_before.next_id
            ),
        )?;
        let rep_before = report_of(ctx, "schema9.scarpa")?;
        check_report_matches_plan(&rep_before, &plan_before)?;
        check_register_for_plan(&rep_before, 0)?;
        ensure(
            rep_before.sheets_count == 1
                && rep_before.sheets[0].id == "layout1"
                && rep_before.sheets[0].entities == 0
                && rep_before.sheets[0].viewports == 1
                && rep_before.entities.total == 12
                && rep_before.entities.confirmed == 12
                && rep_before.entities.polylines == 2
                && rep_before.entities.ellipses == 2
                && rep_before.entities.splines == 2
                && rep_before.entities.texts == 6
                && rep_before.intersections_count == 2
                && rep_before.register.derived == 11,
            format!(
                "migrated schema-9 report drift: sheets={:?} counts={:?} intersections={} derived={}",
                rep_before.sheets, rep_before.entities, rep_before.intersections_count, rep_before.register.derived
            ),
        )?;
        // Render the migrated schema-9 plan (default sheet layout1/vp1 1:1).
        ctx.run_cli_ok(Tool::Loop, &["render", "schema9.scarpa", "schema9.svg"])?;
        let svg = ctx.read_text("schema9.svg")?;
        check_svg(
            &svg,
            &SvgExpectations {
                plan_name: "ui0-curves-demo",
                proposed_geometry: false,
            },
        )?;
        ensure(
            !clip_path_rects(&svg).is_empty(),
            "migrated schema-9 render lacks clipPath (page/viewport clip)",
        )?;
        ctx.run_cli_ok(Tool::Loop, &["render", "schema9.scarpa", "schema9.rerun.svg"])?;
        ensure(
            svg == ctx.read_text("schema9.rerun.svg")?,
            "migrated schema-9 render is not byte-identical on re-run",
        )?;

        // accept --all re-encodes schema 10 (schema 9 is never written again).
        run_plan_verb(
            ctx,
            &["accept", "schema9.scarpa", "--all", "schema10.scarpa"],
            "schema10.scarpa",
            "schema10.rerun.scarpa",
        )?;
        read_scarpa_checked(ctx, "schema10.scarpa")?;
        let plan_after = export_plan_json(ctx, "schema10.scarpa", "schema10.json")?;
        validate_plan_doc(&plan_after)?;
        check_accept_only(&plan_before, &plan_after)?;
        ensure(
            plan_after.sheets == plan_before.sheets
                && plan_after.entities.len() == plan_before.entities.len()
                && plan_after.next_id == plan_before.next_id
                && plan_after.layers == plan_before.layers
                && plan_after.entities.iter().all(|e| e.state == "confirmed"),
            "schema-9 -> schema-10 accept changed sheets/entities/header",
        )?;
        let rep_after = report_of(ctx, "schema10.scarpa")?;
        check_report_matches_plan(&rep_after, &plan_after)?;
        check_register_for_plan(&rep_after, 0)?;
        ensure(
            rep_after.lengths == rep_before.lengths
                && rep_after.areas == rep_before.areas
                && rep_after.intersections == rep_before.intersections
                && rep_after.register.derived == rep_before.register.derived
                && rep_after.sheets == rep_before.sheets
                && rep_after.entities == rep_before.entities,
            "schema-9 migration changed report counts/lengths/areas/intersections/sheets",
        )?;
        ctx.note("schema-9 fixture migration: report/export/render exit 0; default layout1/vp1 1:1; accept --all re-encodes schema 10 preserving entities/sheets/report measurements");
        Ok(())
    });

    // 13. Invalid sheet/viewport/entity commands: typed exit 1, no output,
    //     input untouched.
    ctx.run_step("invalid.sheet_viewport_errors", |ctx| {
        let cases: Vec<(&str, &str, Value, &[&str])> = vec![
            (
                "duplicate-sheet",
                "sheet.create",
                json!({"id": "layout1"}),
                &["duplicate", "exists", "sheet"],
            ),
            (
                "viewport-outside-paper",
                "sheet.viewport.create",
                json!({
                    "sheet_id": "a4",
                    "id": "vpout",
                    "center_um": [280000, 100000],
                    "width_um": 40000,
                    "height_um": 40000,
                    "model_center_um": [0, 0],
                    "scale_denominator": 1
                }),
                &["outside", "paper", "viewport"],
            ),
            (
                "viewport-duplicate-id",
                "sheet.viewport.create",
                json!({
                    "sheet_id": "layout1",
                    "id": "vp1",
                    "center_um": [210000, 150000],
                    "width_um": 300000,
                    "height_um": 200000,
                    "model_center_um": [0, 0],
                    "scale_denominator": 1
                }),
                &["duplicate", "exists", "viewport"],
            ),
            (
                "viewport-bad-scale-zero",
                "sheet.viewport.create",
                json!({
                    "sheet_id": "a4",
                    "id": "vps",
                    "center_um": [100000, 100000],
                    "width_um": 20000,
                    "height_um": 20000,
                    "model_center_um": [0, 0],
                    "scale_denominator": 0
                }),
                &["scale"],
            ),
            (
                "viewport-bad-scale-negative",
                "sheet.viewport.set",
                json!({
                    "sheet_id": "layout1",
                    "viewport_id": "vp1",
                    "scale_denominator": -5
                }),
                &["scale"],
            ),
            (
                "viewport-bad-rotation",
                "sheet.viewport.create",
                json!({
                    "sheet_id": "a4",
                    "id": "vpr",
                    "center_um": [100000, 100000],
                    "width_um": 20000,
                    "height_um": 20000,
                    "model_center_um": [0, 0],
                    "scale_denominator": 1,
                    "rotation_mdeg": 360001
                }),
                &["rotation", "rotat"],
            ),
            (
                "viewport-set-bad-rotation",
                "sheet.viewport.set",
                json!({
                    "sheet_id": "layout1",
                    "viewport_id": "vp1",
                    "rotation_mdeg": -360001
                }),
                &["rotation", "rotat"],
            ),
            (
                "viewport-unknown-sheet",
                "sheet.viewport.create",
                json!({
                    "sheet_id": "missing",
                    "id": "vpx",
                    "center_um": [100000, 100000],
                    "width_um": 20000,
                    "height_um": 20000,
                    "model_center_um": [0, 0],
                    "scale_denominator": 1
                }),
                &["sheet", "unknown", "not found"],
            ),
            (
                "viewport-unknown-viewport",
                "sheet.viewport.set",
                json!({
                    "sheet_id": "layout1",
                    "viewport_id": "vp999",
                    "scale_denominator": 50
                }),
                &["viewport", "unknown", "not found"],
            ),
            (
                "viewport-delete-unknown",
                "sheet.viewport.delete",
                json!({"sheet_id": "layout1", "viewport_id": "vp999"}),
                &["viewport", "unknown", "not found"],
            ),
            (
                "sheet-entity-outside-page",
                "drawing.text.create",
                json!({
                    "layer": LAYER,
                    "position_um": [300000, 100000],
                    "height_um": 3500,
                    "text": "OUT",
                    "sheet_id": "a4"
                }),
                &["outside", "paper", "page", "sheet"],
            ),
            (
                "sheet-line-outside-page",
                "drawing.line.create",
                json!({
                    "layer": LAYER,
                    "a_um": [10000, 10000],
                    "b_um": [310000, 10000],
                    "sheet_id": "a4"
                }),
                &["outside", "paper", "page", "sheet"],
            ),
            (
                "sheet-entity-unknown-sheet",
                "drawing.text.create",
                json!({
                    "layer": LAYER,
                    "position_um": [50000, 50000],
                    "height_um": 3500,
                    "text": "NOPE",
                    "sheet_id": "missing"
                }),
                &["sheet", "unknown", "not found"],
            ),
        ];
        for (i, (label, name, args, fragments)) in cases.iter().enumerate() {
            let env = make_envelope(name, 1, "agent", "sheets-agent", "commit", args.clone());
            let file = format!("err-{:02}-{}.json", i + 1, label);
            let out = format!("err-{:02}-{}.scarpa", i + 1, label);
            write_envelope(ctx, &file, &env)?;
            expect_exec_typed_failure(ctx, "p6.scarpa", &file, &out, label, fragments)?;
            ctx.note(format!("invalid `{}` -> typed exit 1, no output, input untouched", label));
        }
        Ok(())
    });

    // 14. Same-space trim/extend still work (model line-line + a4 paper
    //     line-line); cross-space trim/extend (model target + sheet cutter,
    //     sheet target + model cutter, two different sheets) are refused
    //     typed with no output and input bytes untouched.
    ctx.run_step("verify.trim_extend_space_isolation", |ctx| {
        let before = parse_plan_checked(ctx, "final.json")?;

        // Same-space model trim: e6 vertical crossing line trimmed at model
        // wall e1, keeping the top (pick) side: (6m,0)-(6m,2m), length 2 m.
        let trim_model_args = json!({
            "target_id": "e6",
            "cutter_id": "e1",
            "pick_um": [6_000_000, 2_000_000]
        });
        let env = make_envelope(
            "drawing.trim",
            1,
            "agent",
            "sheets-agent",
            "commit",
            trim_model_args.clone(),
        );
        write_envelope(ctx, "trim-model.json", &env)?;
        commit_exec(
            ctx,
            "p6.scarpa",
            "trim-model.json",
            "trim-model.scarpa",
            "drawing.trim",
            "agent",
            "sheets-agent",
            &trim_model_args,
            Some("e6"),
            0,
        )?;
        let after_model = export_plan_json(ctx, "trim-model.scarpa", "trim-model-plan.json")?;
        validate_plan_doc(&after_model)?;
        ensure(
            after_model.name == before.name
                && after_model.paper_width_um == before.paper_width_um
                && after_model.paper_height_um == before.paper_height_um
                && after_model.layers == before.layers
                && after_model.next_id == before.next_id
                && after_model.sheets == before.sheets,
            "same-space model trim changed plan header/layers/sheets/next_id",
        )?;
        let mut expected_e6 = before.entity("e6").ok_or("baseline lacks model e6")?.clone();
        expected_e6.a_um = Some(PointUm::new(6_000_000.0, 0.0));
        expected_e6.b_um = Some(PointUm::new(6_000_000.0, 2_000_000.0));
        ensure(
            after_model.entity("e6") == Some(&expected_e6),
            format!(
                "same-space model trim e6 geometry drift: {:?} -> {:?}",
                after_model.entity("e6").and_then(|e| e.a_um),
                after_model.entity("e6").and_then(|e| e.b_um)
            ),
        )?;
        for e in &before.entities {
            if e.id != "e6" {
                ensure(
                    after_model.entity(&e.id) == Some(e),
                    format!("same-space model trim changed non-target model entity {}", e.id),
                )?;
            }
        }
        let rep_model = report_of(ctx, "trim-model.scarpa")?;
        check_report_matches_plan(&rep_model, &after_model)?;
        check_register_for_plan(&rep_model, 0)?;
        check_length(&rep_model, "e6", 2_000_000.0, "model e6 after same-space trim")?;
        expect_intersections(
            &rep_model,
            &[
                ExpectIntersection {
                    a: "e1",
                    b: "e6",
                    kind: "endpoint",
                    at: Some((6_000_000.0, 0.0)),
                },
                ExpectIntersection {
                    a: "e2",
                    b: "e6",
                    kind: "proper",
                    at: Some((6_000_000.0, 1_000_000.0)),
                },
                ExpectIntersection {
                    a: "e11",
                    b: "e12",
                    kind: "proper",
                    at: Some((150_000.0, 120_000.0)),
                },
            ],
        )?;
        check_intersection_kinds(&rep_model, 2, 1, 0)?;
        ensure(
            rep_model.register.derived == 16,
            format!("same-space model trim DERIVED {} != 16", rep_model.register.derived),
        )?;

        // Same-space paper trim: a4 paper rule e11 trimmed at a4 paper tick
        // e12, keeping the left (pick) side: (30000,120000)-(150000,120000),
        // length 120 mm; e12 unchanged.
        let trim_paper_args = json!({
            "target_id": "e11",
            "cutter_id": "e12",
            "pick_um": [30_000, 120_000]
        });
        let env = make_envelope(
            "drawing.trim",
            1,
            "agent",
            "sheets-agent",
            "commit",
            trim_paper_args.clone(),
        );
        write_envelope(ctx, "trim-paper.json", &env)?;
        commit_exec(
            ctx,
            "p6.scarpa",
            "trim-paper.json",
            "trim-paper.scarpa",
            "drawing.trim",
            "agent",
            "sheets-agent",
            &trim_paper_args,
            Some("e11"),
            0,
        )?;
        let after_paper = export_plan_json(ctx, "trim-paper.scarpa", "trim-paper-plan.json")?;
        validate_plan_doc(&after_paper)?;
        ensure(
            after_paper.name == before.name
                && after_paper.paper_width_um == before.paper_width_um
                && after_paper.paper_height_um == before.paper_height_um
                && after_paper.layers == before.layers
                && after_paper.next_id == before.next_id
                && after_paper.entities == before.entities
                && after_paper.sheets[0] == before.sheets[0],
            "same-space paper trim changed plan header/model/layout1/next_id",
        )?;
        let mut expected_a4 = before.sheets[1].clone();
        expected_a4.entities[2].b_um = Some(PointUm::new(150_000.0, 120_000.0));
        ensure(
            after_paper.sheets[1] == expected_a4,
            format!(
                "same-space paper trim e11 drift: expected a4 {:?}, got {:?}",
                expected_a4.entities[2], after_paper.sheets[1].entities[2]
            ),
        )?;
        let rep_paper = report_of(ctx, "trim-paper.scarpa")?;
        check_report_matches_plan(&rep_paper, &after_paper)?;
        check_register_for_plan(&rep_paper, 0)?;
        check_length(&rep_paper, "e11", 120_000.0, "a4 paper e11 after same-space trim")?;
        expect_intersections(
            &rep_paper,
            &[
                ExpectIntersection {
                    a: "e1",
                    b: "e6",
                    kind: "proper",
                    at: Some((6_000_000.0, 0.0)),
                },
                ExpectIntersection {
                    a: "e2",
                    b: "e6",
                    kind: "proper",
                    at: Some((6_000_000.0, 1_000_000.0)),
                },
                ExpectIntersection {
                    a: "e11",
                    b: "e12",
                    kind: "endpoint",
                    at: Some((150_000.0, 120_000.0)),
                },
            ],
        )?;
        check_intersection_kinds(&rep_paper, 2, 1, 0)?;
        ensure(
            rep_paper.register.derived == 16,
            format!("same-space paper trim DERIVED {} != 16", rep_paper.register.derived),
        )?;
        ctx.note("same-space trim works: model e6 trimmed at e1 -> (6000000,0)-(6000000,2000000), length 2 m; a4 paper e11 trimmed at e12 -> (30000,120000)-(150000,120000), length 120 mm; reports/DERIVED consistent");

        // Add temporary lines whose mixed-space coordinates WOULD intersect
        // or extend if frames were silently mixed (the P1-1 defect):
        // e13 model vertical x=100000 y=0..200000
        // e14 layout1 paper horizontal y=100000 x=0..420000
        // e15 model vertical x=120000 y=0..50000
        // e16 layout1 paper horizontal y=20000 x=0..50000
        // e17 model horizontal y=100000 x=0..300000 (same-space extend boundary)
        let temp: [(&str, &str, Value); 5] = [
            (
                "e13",
                "cross-e13.json",
                json!({"layer": LAYER, "a_um": [100000, 0], "b_um": [100000, 200000]}),
            ),
            (
                "e14",
                "cross-e14.json",
                json!({
                    "layer": LAYER,
                    "a_um": [0, 100000],
                    "b_um": [420000, 100000],
                    "sheet_id": "layout1"
                }),
            ),
            (
                "e15",
                "cross-e15.json",
                json!({"layer": LAYER, "a_um": [120000, 0], "b_um": [120000, 50000]}),
            ),
            (
                "e16",
                "cross-e16.json",
                json!({
                    "layer": LAYER,
                    "a_um": [0, 20000],
                    "b_um": [50000, 20000],
                    "sheet_id": "layout1"
                }),
            ),
            (
                "e17",
                "cross-e17.json",
                json!({"layer": LAYER, "a_um": [0, 100000], "b_um": [300000, 100000]}),
            ),
        ];
        let mut prev = "p6.scarpa".to_string();
        for (i, (eid, env_file, args)) in temp.iter().enumerate() {
            let env = make_envelope(
                "drawing.line.create",
                1,
                "agent",
                "sheets-agent",
                "commit",
                args.clone(),
            );
            write_envelope(ctx, env_file, &env)?;
            let out = format!("cross{}.scarpa", i + 1);
            commit_exec(
                ctx,
                &prev,
                env_file,
                &out,
                "drawing.line.create",
                "agent",
                "sheets-agent",
                args,
                Some(eid),
                0,
            )?;
            prev = out;
        }
        let cross_before = export_plan_json(ctx, "cross5.scarpa", "cross-base.json")?;
        validate_plan_doc(&cross_before)?;
        ensure(
            cross_before.entities.len() == 9 && cross_before.next_id == 18,
            format!(
                "cross-space fixture expected 9 model entities/next_id 18, got {}/{}",
                cross_before.entities.len(),
                cross_before.next_id
            ),
        )?;

        // Same-space model extend still works: e15 (x=120000, y=0..50000)
        // extended to model boundary e17 (y=100000) -> (120000,0)-(120000,100000).
        let extend_model_args = json!({
            "id": "e15",
            "boundary_id": "e17",
            "pick_um": [120000, 50000]
        });
        let env = make_envelope(
            "drawing.extend",
            1,
            "agent",
            "sheets-agent",
            "commit",
            extend_model_args.clone(),
        );
        write_envelope(ctx, "extend-model.json", &env)?;
        commit_exec(
            ctx,
            "cross5.scarpa",
            "extend-model.json",
            "extend-model.scarpa",
            "drawing.extend",
            "agent",
            "sheets-agent",
            &extend_model_args,
            Some("e15"),
            0,
        )?;
        let extended = export_plan_json(ctx, "extend-model.scarpa", "extend-model.json")?;
        validate_plan_doc(&extended)?;
        let mut expected_e15 = cross_before
            .entity("e15")
            .ok_or("cross-base lacks e15")?
            .clone();
        expected_e15.b_um = Some(PointUm::new(120_000.0, 100_000.0));
        ensure(
            extended.entity("e15") == Some(&expected_e15)
                && extended.sheets == cross_before.sheets
                && extended.next_id == cross_before.next_id,
            format!(
                "same-space model extend e15 drift: {:?} -> {:?}",
                extended.entity("e15").and_then(|e| e.a_um),
                extended.entity("e15").and_then(|e| e.b_um)
            ),
        )?;
        for e in &cross_before.entities {
            if e.id != "e15" {
                ensure(
                    extended.entity(&e.id) == Some(e),
                    format!("same-space model extend changed non-target entity {}", e.id),
                )?;
            }
        }
        ctx.note("same-space extend works: model e15 extended at boundary e17 -> (120000,0)-(120000,100000)");

        // Cross-space trim/extend combinations must be typed exit 1 with no
        // output and input untouched. Every pair would geometrically succeed
        // if one space's coordinates were silently applied in the other.
        let cross_cases: Vec<(&str, &str, Value, &[&str])> = vec![
            (
                "trim-model-target-sheet-cutter",
                "drawing.trim",
                json!({
                    "target_id": "e13",
                    "cutter_id": "e14",
                    "pick_um": [100000, 200000]
                }),
                &["space"],
            ),
            (
                "trim-sheet-target-model-cutter",
                "drawing.trim",
                json!({
                    "target_id": "e14",
                    "cutter_id": "e13",
                    "pick_um": [0, 100000]
                }),
                &["space"],
            ),
            (
                "trim-two-sheets",
                "drawing.trim",
                json!({
                    "target_id": "e14",
                    "cutter_id": "e12",
                    "pick_um": [0, 100000]
                }),
                &["space"],
            ),
            (
                "extend-model-target-sheet-boundary",
                "drawing.extend",
                json!({
                    "id": "e15",
                    "boundary_id": "e14",
                    "pick_um": [120000, 50000]
                }),
                &["space"],
            ),
            (
                "extend-sheet-target-model-boundary",
                "drawing.extend",
                json!({
                    "id": "e16",
                    "boundary_id": "e13",
                    "pick_um": [50000, 20000]
                }),
                &["space"],
            ),
            (
                "extend-two-sheets",
                "drawing.extend",
                json!({
                    "id": "e16",
                    "boundary_id": "e12",
                    "pick_um": [50000, 20000]
                }),
                &["space"],
            ),
        ];
        for (i, (label, name, args, fragments)) in cross_cases.iter().enumerate() {
            let env = make_envelope(name, 1, "agent", "sheets-agent", "commit", args.clone());
            let file = format!("err-cross-{:02}-{}.json", i + 1, label);
            let out = format!("err-cross-{:02}-{}.scarpa", i + 1, label);
            write_envelope(ctx, &file, &env)?;
            let reason = expect_exec_typed_failure(
                ctx,
                "cross5.scarpa",
                &file,
                &out,
                label,
                fragments,
            )?;
            ctx.note(format!(
                "cross-space `{}` -> typed exit 1, no output, input untouched ({})",
                label, reason
            ));
        }
        ctx.note("cross-space trim/extend: model-target/sheet-cutter, sheet-target/model-cutter and two-sheet pairs all refused typed with no output; same-space trim/extend succeed");
        Ok(())
    });

    // 15. Invalid render: unknown --sheet and --paper override refusing sheet
    //     content that does not fit: typed exit 1, no output.
    ctx.run_step("invalid.render_errors", |ctx| {
        let reason = expect_render_typed_failure(
            ctx,
            &["render", "p6.scarpa", "err-unknown-sheet.svg", "--sheet", "nope"],
            "err-unknown-sheet.svg",
            "render-unknown-sheet",
            &["sheet", "unknown", "not found"],
        )?;
        ctx.note(format!("render --sheet nope -> typed exit 1 no output ({})", reason));
        let reason = expect_render_typed_failure(
            ctx,
            &[
                "render",
                "p6.scarpa",
                "err-paper-override.svg",
                "--sheet",
                "layout1",
                "--paper",
                "100x100",
            ],
            "err-paper-override.svg",
            "render-paper-override-refusal",
            &["paper", "outside", "fit", "sheet", "viewport"],
        )?;
        ctx.note(format!(
            "render --sheet layout1 --paper 100x100 (smaller than viewport rect/paper entities) -> typed exit 1 no output ({})",
            reason
        ));
        // Sanity: an override large enough for the sheet still succeeds.
        ctx.run_cli_ok(
            Tool::Loop,
            &[
                "render",
                "p6.scarpa",
                "sheet-layout1-a3.svg",
                "--sheet",
                "layout1",
                "--paper",
                "420x297",
            ],
        )?;
        let svg = ctx.read_text("sheet-layout1-a3.svg")?;
        check_svg(
            &svg,
            &SvgExpectations {
                plan_name: PLAN_NAME,
                proposed_geometry: false,
            },
        )?;
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_schema10_report_geometry_constants_are_consistent() {
        // World-frame model: wall 12 m, room 10x8 m (perimeter 36 m, area 80 m²),
        // circle r=1 m, ellipse a=1.5 m b=1 m, crossing line 3 m.
        assert_eq!(12_000_000.0_f64 / 100.0, 120_000.0);
        assert_eq!(36_000_000.0_f64, 2.0 * (10_000_000.0 + 8_000_000.0));
        assert_eq!(80_000_000_000_000.0_f64, 10_000_000.0 * 8_000_000.0);
        assert_eq!(
            MODEL_CENTER,
            [6_000_000, 4_000_000]
        );
        // 1:100 wall endpoints around the viewport centre (210000,150000).
        assert_eq!(
            (
                VIEWPORT_CENTER[0] as f64 + (0.0 - MODEL_CENTER[0] as f64) / 100.0,
                VIEWPORT_CENTER[1] as f64 + (0.0 - MODEL_CENTER[1] as f64) / 100.0
            ),
            (150_000.0, 110_000.0)
        );
        assert_eq!(
            (
                VIEWPORT_CENTER[0] as f64 + (12_000_000.0 - MODEL_CENTER[0] as f64) / 100.0,
                VIEWPORT_CENTER[1] as f64 + (0.0 - MODEL_CENTER[1] as f64) / 100.0
            ),
            (270_000.0, 110_000.0)
        );
        // 1:50 wall endpoints.
        assert_eq!(
            (
                VIEWPORT_CENTER[0] as f64 + (0.0 - MODEL_CENTER[0] as f64) / 50.0,
                VIEWPORT_CENTER[1] as f64 + (0.0 - MODEL_CENTER[1] as f64) / 50.0
            ),
            (90_000.0, 70_000.0)
        );
        assert_eq!(
            (
                VIEWPORT_CENTER[0] as f64 + (12_000_000.0 - MODEL_CENTER[0] as f64) / 50.0,
                VIEWPORT_CENTER[1] as f64 + (0.0 - MODEL_CENTER[1] as f64) / 50.0
            ),
            (330_000.0, 70_000.0)
        );
        // Viewport rect fits on A3 with margins.
        let vp = PlanViewport {
            id: "vp1".into(),
            center_um: PointUm::new(VIEWPORT_CENTER[0] as f64, VIEWPORT_CENTER[1] as f64),
            width_um: VIEWPORT_W as f64,
            height_um: VIEWPORT_H as f64,
            model_center_um: PointUm::new(MODEL_CENTER[0] as f64, MODEL_CENTER[1] as f64),
            scale_denominator: 100,
            rotation_mdeg: 0,
            locked: false,
        };
        let (minx, miny, maxx, maxy) = crate::model::viewport_rect_um(&vp);
        assert!(minx >= 0.0 && miny >= 0.0 && maxx <= A3_W as f64 && maxy <= A3_H as f64);
        // 1:100 transformations via the parser helper.
        let a = crate::model::viewport_model_to_paper(&vp, PointUm::new(0.0, 0.0));
        let b = crate::model::viewport_model_to_paper(&vp, PointUm::new(12_000_000.0, 0.0));
        assert!((a.x - 150_000.0).abs() < 1e-6 && (a.y - 110_000.0).abs() < 1e-6);
        assert!((b.x - 270_000.0).abs() < 1e-6 && (b.y - 110_000.0).abs() < 1e-6);
        // SVG px conversion (1 µm = 0.001 mm, 96 dpi = 3.7795 px/mm).
        assert!((svg_px_x(300_000.0) - 1133.85).abs() < 1e-9);
        assert!((svg_px_y(50_000.0, 297_000.0) - 933.5365).abs() < 1e-9);
        assert!(
            ((svg_px_y(50_000.0, 297_000.0) - svg_px_y(250_000.0, 297_000.0)) - 755.9).abs()
                < 1e-9
        );
    }

    #[test]
    fn invalid_sheet_helper_rejects_duplicates_and_outside_page() {
        let sheet = PlanSheet {
            id: "a4".into(),
            name: "A4".into(),
            paper_width_um: 297_000.0,
            paper_height_um: 210_000.0,
            entities: vec![],
            viewports: vec![],
        };
        let mut vp = PlanViewport {
            id: "vp1".into(),
            center_um: PointUm::new(280_000.0, 100_000.0),
            width_um: 40_000.0,
            height_um: 40_000.0,
            model_center_um: PointUm::new(0.0, 0.0),
            scale_denominator: 1,
            rotation_mdeg: 0,
            locked: false,
        };
        assert!(crate::model::validate_viewport(&sheet, &vp)
            .unwrap_err()
            .contains("outside"));
        vp.center_um = PointUm::new(100_000.0, 100_000.0);
        crate::model::validate_viewport(&sheet, &vp).unwrap();
        vp.scale_denominator = 0;
        assert!(crate::model::validate_viewport(&sheet, &vp)
            .unwrap_err()
            .contains("scale"));
        vp.scale_denominator = 1_000_000_001;
        assert!(crate::model::validate_viewport(&sheet, &vp)
            .unwrap_err()
            .contains("scale"));
        vp.scale_denominator = 1;
        vp.rotation_mdeg = 360_001;
        assert!(crate::model::validate_viewport(&sheet, &vp)
            .unwrap_err()
            .contains("rotation"));
    }
}
