//! Scenario 8 — `curves_loop`:
//! curves slice end-to-end on binary `.scarpa` plans (schema 10 written):
//! blank plan + `layer.create`, via `exec` one of every entity kind (line,
//! bulge polyline, closed bulged polyline, arc, circle, full ellipse,
//! elliptical arc, open cubic spline, closed spline, text), preview predicted
//! id == commit id, report lengths/areas (exact ellipse area, closed
//! bulge-polyline analytic area) and curve intersections, DERIVED
//! consistency, SVG curve elements + byte-identical re-render, deterministic
//! `export-json`, schema-8 fixture migration (schema 10 re-encode), invalid
//! curve arg typed errors, and catalog entries for ellipse/spline/bulge args
//! (plus optional sheet_id).

use super::{
    check_intersection_kinds, check_register_for_plan, ensure, export_plan_json,
    parse_plan_checked, read_scarpa_checked, report_of, run_plan_verb, scmb_schema_version,
    ScenarioCtx, Tool,
};
use crate::command::{
    make_envelope, parse_command_catalog_full, parse_command_result, schema8_migration_fixture_plan,
    sha256_hex, validate_result_register, EXPECTED_NEW_ARGS,
};
use crate::model::{
    check_accept_only, parse_sensed_str, validate_plan_doc, validate_sensed_doc, PlanEntity,
};
use crate::report::{check_report_matches_plan, PlanReport};
use crate::runner::one_line_preview;
use crate::svg::{check_svg, SvgExpectations};
use serde_json::{json, Value};
use std::fs;

const LENGTH_TOL_UM: f64 = 0.01;
const AREA_TOL_UM2: f64 = 0.05;
/// Curve intersections are flattened with declared sagitta <= 50 µm; 150 µm
/// tolerates the sagitta on curved primitives without accepting a wrong hit.
const CURVE_INTERSECTION_TOL_UM: f64 = 150.0;

const PLAN_NAME: &str = "curves-blank";
const CURVE_LAYER: &str = "curves";

// Geometry fixtures. Coordinates are paper micrometres on A3 (420000×297000).
const LINE_STD: ([i64; 2], [i64; 2]) = ([20_000, 250_000], [80_000, 250_000]);
const LINE_ELLIPSE: ([i64; 2], [i64; 2]) = ([240_000, 220_000], [380_000, 220_000]);
const LINE_SPLINE: ([i64; 2], [i64; 2]) = ([285_000, 40_000], [285_000, 95_000]);
const LINE_BULGE: ([i64; 2], [i64; 2]) = ([50_000, 40_000], [50_000, 70_000]);

const POLY_OPEN_POINTS: [[i64; 2]; 3] =
    [[30_000, 60_000], [70_000, 60_000], [70_000, 100_000]];
const POLY_OPEN_BULGES: [i64; 3] = [90_000, 0, 0];

const POLY_CLOSED_POINTS: [[i64; 2]; 4] = [
    [90_000, 105_000],
    [150_000, 105_000],
    [150_000, 135_000],
    [90_000, 135_000],
];
const POLY_CLOSED_BULGES: [i64; 4] = [0, 180_000, 0, 180_000];

const ARC_CENTER: [i64; 2] = [120_000, 240_000];
const ARC_RADIUS: i64 = 20_000;
const ARC_START: i64 = 0;
const ARC_SWEEP: i64 = 90_000;

const CIRCLE_CENTER: [i64; 2] = [120_000, 190_000];
const CIRCLE_RADIUS: i64 = 15_000;

const ELLIPSE_FULL_CENTER: [i64; 2] = [310_000, 220_000];
const ELLIPSE_FULL_MAJOR: i64 = 40_000;
const ELLIPSE_FULL_MINOR: i64 = 20_000;

const ELLIPSE_ARC_CENTER: [i64; 2] = [310_000, 170_000];
const ELLIPSE_ARC_MAJOR: i64 = 25_000;
const ELLIPSE_ARC_MINOR: i64 = 12_000;
const ELLIPSE_ARC_ROTATION: i64 = 30_000;
const ELLIPSE_ARC_START: i64 = 0;
const ELLIPSE_ARC_SWEEP: i64 = 90_000;

const SPLINE_OPEN_POINTS: [[i64; 2]; 4] = [
    [240_000, 30_000],
    [270_000, 90_000],
    [300_000, 90_000],
    [330_000, 30_000],
];

const SPLINE_CLOSED_POINTS: [[i64; 2]; 4] = [
    [370_000, 40_000],
    [400_000, 45_000],
    [395_000, 85_000],
    [365_000, 75_000],
];

// ---------------------------------------------------------------------------
// Analytic helpers (unit-tested below)
// ---------------------------------------------------------------------------

fn dist(a: [i64; 2], b: [i64; 2]) -> f64 {
    let dx = (a[0] - b[0]) as f64;
    let dy = (a[1] - b[1]) as f64;
    (dx * dx + dy * dy).sqrt()
}

/// Arc length of one bulged polyline segment (chord or minor arc).
fn bulge_segment_length(chord: f64, angle_mdeg: i64) -> f64 {
    if angle_mdeg == 0 {
        return chord;
    }
    assert!(angle_mdeg.unsigned_abs() < 360_000);
    let theta = angle_mdeg as f64 * std::f64::consts::PI / 180_000.0;
    let r = chord / (2.0 * (theta.abs() / 2.0).sin());
    r * theta.abs()
}

/// Signed circular-segment area for one bulge segment, positive for a
/// positive included angle: (r²/2)(θ − sin θ).
fn bulge_segment_area(chord: f64, angle_mdeg: i64) -> f64 {
    if angle_mdeg == 0 {
        return 0.0;
    }
    let theta = angle_mdeg as f64 * std::f64::consts::PI / 180_000.0;
    let r = chord / (2.0 * (theta.abs() / 2.0).sin());
    0.5 * r * r * (theta - theta.sin())
}

/// Expected length of a bulged polyline (open: segments 0..n-1; closed:
/// includes the last→first wrap segment).
fn expected_bulge_polyline_length(points: &[[i64; 2]], bulges: &[i64], closed: bool) -> f64 {
    let n = points.len();
    let mut total = 0.0;
    let seg_count = if closed { n } else { n - 1 };
    for i in 0..seg_count {
        let a = points[i];
        let b = points[(i + 1) % n];
        let angle = bulges.get(i).copied().unwrap_or(0);
        total += bulge_segment_length(dist(a, b), angle);
    }
    total
}

/// Expected closed bulged-polyline area: abs(shoelace(vertices) + signed
/// circular segment areas). Exact closed form in f64 per the curves contract.
fn expected_bulge_polyline_area(points: &[[i64; 2]], bulges: &[i64]) -> f64 {
    let n = points.len();
    let mut cross_sum = 0.0;
    let mut seg_sum = 0.0;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        cross_sum += (a[0] as f64) * (b[1] as f64) - (a[1] as f64) * (b[0] as f64);
        let angle = bulges.get(i).copied().unwrap_or(0);
        seg_sum += bulge_segment_area(dist(a, b), angle);
    }
    (0.5 * cross_sum + seg_sum).abs()
}

// ---------------------------------------------------------------------------
// Step helpers
// ---------------------------------------------------------------------------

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

fn check_result_common(
    doc: &crate::command::CommandResultDoc,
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
        format!("result actor {}/{} != {}/{}", doc.actor.kind, doc.actor.id, actor_kind, actor_id),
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
            format!("change.after_sha256 {} != output {}", doc.change.after_sha256, sha),
        )?,
        None => {
            ensure(
                doc.change.after_sha256 != before_sha,
                "preview after_sha256 equals input hash",
            )?;
        }
    }
    validate_result_register(&doc.register, expected_proposed)
}

/// Commit one entity-creating `exec` envelope, checking result/hashes/header.
fn commit_entity(
    ctx: &mut ScenarioCtx,
    plan: &str,
    envelope_file: &str,
    out_plan: &str,
    expected_name: &str,
    actor_kind: &str,
    actor_id: &str,
    args: &Value,
    expected_id: &str,
) -> Result<(), String> {
    let input_bytes = ctx.read_bytes(plan)?;
    let input_sha = sha256_hex(&input_bytes);
    let out = ctx.run_cli_ok(
        Tool::Loop,
        &["exec", plan, envelope_file, "--out", out_plan],
    )?;
    let doc = parse_command_result(&out.stdout)?;
    let out_bytes = ctx.read_bytes(out_plan)?;
    let out_sha = sha256_hex(&out_bytes);
    read_scarpa_checked(ctx, out_plan)?;
    ensure(
        ctx.read_bytes(plan)? == input_bytes,
        format!("commit {} modified input plan {}", expected_id, plan),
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
        0,
    )?;
    ensure(
        doc.change.affected_ids == vec![expected_id.to_string()],
        format!(
            "{} affected_ids {:?} != [{}]",
            expected_name, doc.change.affected_ids, expected_id
        ),
    )?;
    ensure(
        doc.result.get("entity_id").and_then(|v| v.as_str()) == Some(expected_id),
        format!(
            "{} result.entity_id {:?} != `{}`",
            expected_name,
            doc.result.get("entity_id"),
            expected_id
        ),
    )?;
    Ok(())
}

fn expect_exec_typed_failure(
    ctx: &mut ScenarioCtx,
    plan: &str,
    cmd_file: &str,
    out_file: &str,
    label: &str,
    reason_any: &[&str],
) -> Result<(), String> {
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
        format!("{}: reason `{}` does not contain any of {:?}", label, reason, reason_any),
    )?;
    ensure(
        ctx.read_bytes(plan)? == input_before,
        format!("{}: failed exec modified input plan {}", label, plan),
    )?;
    Ok(())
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

struct CurveHit<'a> {
    a: &'a str,
    b: &'a str,
    kind: &'a str,
    at: Option<(f64, f64)>,
}

fn check_curve_intersections(rep: &PlanReport, expected: &[CurveHit<'_>]) -> Result<(), String> {
    ensure(
        rep.intersections_count == expected.len() as i64
            && rep.intersections.len() == expected.len(),
        format!(
            "expected {} curve intersections, report has count={} lines={:?}",
            expected.len(),
            rep.intersections_count,
            rep.intersections
        ),
    )?;
    let mut remaining: Vec<&crate::report::IntersectionInfo> = rep.intersections.iter().collect();
    for exp in expected {
        let pos = remaining
            .iter()
            .position(|i| {
                i.has_pair(exp.a, exp.b)
                    && i.kind == exp.kind
                    && match exp.at {
                        Some((x, y)) => {
                            (i.x_um - x).abs() <= CURVE_INTERSECTION_TOL_UM
                                && (i.y_um - y).abs() <= CURVE_INTERSECTION_TOL_UM
                        }
                        None => true,
                    }
            })
            .ok_or_else(|| {
                format!(
                    "missing expected curve intersection {}~{} kind={} at {:?}; report has {:?}",
                    exp.a, exp.b, exp.kind, exp.at, rep.intersections
                )
            })?;
        remaining.remove(pos);
    }
    ensure(
        remaining.is_empty(),
        format!("unexpected extra intersections: {:?}", remaining),
    )?;
    check_intersection_kinds(
        rep,
        expected.iter().filter(|h| h.kind == "proper").count(),
        expected.iter().filter(|h| h.kind == "endpoint").count(),
        expected.iter().filter(|h| h.kind == "overlap").count(),
    )
}

fn blank_sensed_json() -> String {
    let doc = json!({
        "schema": "scarpa.sensed/1",
        "source": { "kind": "synthetic", "name": PLAN_NAME, "sha256": "" },
        "paper": {
            "width_um": 420000,
            "height_um": 297000,
            "calibration": "known",
            "note": "harness-declared A3 paper for curves scenario"
        },
        "entities": []
    });
    serde_json::to_string_pretty(&doc).expect("serialize blank sensed fixture")
}

fn check_entity_metadata(e: &PlanEntity, kind: &str, layer: &str) -> Result<(), String> {
    ensure(
        e.kind == kind
            && e.layer == layer
            && e.state == "confirmed"
            && e.provenance == "declared"
            && e.sensed_id == ""
            && (e.residual_um - 0.0).abs() <= 1e-9
            && (e.confidence - 1.0).abs() <= 1e-9,
        format!(
            "entity {} metadata drift: kind={} layer={} state={} provenance={} sensed_id={} residual={} confidence={}",
            e.id, e.kind, e.layer, e.state, e.provenance, e.sensed_id, e.residual_um, e.confidence
        ),
    )
}

// ---------------------------------------------------------------------------
// Scenario
// ---------------------------------------------------------------------------

pub fn run(ctx: &mut ScenarioCtx) {
    let mut predicted_id = String::new();
    let mut preview_after_sha = String::new();

    // 1. Blank schema-10 plan via import-sensed with zero entities (layer 0,
    //    next_id 1, default layout1/vp1 sheet), verified via export-json + report.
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
                && plan.layers[0].name == "0",
            format!(
                "blank plan expected name={} entities=0 next_id=1 layers=[0], got name={} entities={} next_id={} layers={:?}",
                PLAN_NAME,
                plan.name,
                plan.entities.len(),
                plan.next_id,
                plan.layers.iter().map(|l| &l.name).collect::<Vec<_>>()
            ),
        )?;
        let rep = report_of(ctx, "blank.scarpa")?;
        check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 0)?;
        ensure(
            rep.intersections_count == 0 && rep.register.derived == 0,
            format!(
                "blank report expected 0 intersections/derived, got {} / {}",
                rep.intersections_count, rep.register.derived
            ),
        )?;
        ctx.note("blank schema-10 plan: 0 entities, layer 0, next_id 1, default layout1/vp1, DERIVED 0");
        Ok(())
    });

    // 2. layer.create `curves` via exec (blank plan, no entity id allocated).
    ctx.run_step("exec.layer_create", |ctx| {
        let args = json!({"name": CURVE_LAYER});
        let env = make_envelope("layer.create", 1, "script", "curves-setup", "commit", args.clone());
        write_envelope(ctx, "layer-curves.json", &env)?;
        let input_bytes = ctx.read_bytes("blank.scarpa")?;
        let input_sha = sha256_hex(&input_bytes);
        let out = ctx.run_cli_ok(
            Tool::Loop,
            &["exec", "blank.scarpa", "layer-curves.json", "--out", "layer.scarpa"],
        )?;
        let doc = parse_command_result(&out.stdout)?;
        let out_bytes = ctx.read_bytes("layer.scarpa")?;
        let out_sha = sha256_hex(&out_bytes);
        read_scarpa_checked(ctx, "layer.scarpa")?;
        check_result_common(
            &doc,
            "layer.create",
            "script",
            "curves-setup",
            "commit",
            &args,
            &input_sha,
            Some(&out_sha),
            0,
        )?;
        let plan = export_plan_json(ctx, "layer.scarpa", "layer.json")?;
        ensure(
            plan.entities.is_empty()
                && plan.next_id == 1
                && plan.layers.len() == 2
                && plan.layers[1].name == CURVE_LAYER
                && !plan.layers[1].locked
                && plan.layers[1].visible,
            format!(
                "layer.create expected 2 layers (0, curves), 0 entities, next_id 1; got {:?} entities={} next_id={}",
                plan.layers.iter().map(|l| &l.name).collect::<Vec<_>>(),
                plan.entities.len(),
                plan.next_id
            ),
        )?;
        ctx.note("exec layer.create `curves`: layer added, next_id still 1");
        Ok(())
    });

    // 3. Preview drawing.line.create: predicted id e1, zero side effects.
    ctx.run_step("exec.preview_line_create", |ctx| {
        let args = json!({
            "layer": CURVE_LAYER,
            "a_um": LINE_STD.0,
            "b_um": LINE_STD.1
        });
        let env = make_envelope(
            "drawing.line.create",
            1,
            "agent",
            "curves-agent",
            "commit",
            args.clone(),
        );
        write_envelope(ctx, "line-std.json", &env)?;
        let files_before = dir_file_names(&ctx.dir)?;
        let input_bytes = ctx.read_bytes("layer.scarpa")?;
        let input_sha = sha256_hex(&input_bytes);
        let out = ctx.run_cli_ok(
            Tool::Loop,
            &["exec", "layer.scarpa", "line-std.json", "--preview"],
        )?;
        let files_after = dir_file_names(&ctx.dir)?;
        ensure(
            files_before == files_after,
            format!("preview changed files: {:?} -> {:?}", files_before, files_after),
        )?;
        ensure(
            ctx.read_bytes("layer.scarpa")? == input_bytes,
            "preview modified input layer.scarpa",
        )?;
        let doc = parse_command_result(&out.stdout)?;
        check_result_common(
            &doc,
            "drawing.line.create",
            "agent",
            "curves-agent",
            "preview",
            &args,
            &input_sha,
            None,
            0,
        )?;
        ensure(
            doc.result.get("entity_id").and_then(|v| v.as_str()) == Some("e1"),
            format!("preview predicted entity_id {:?} != e1", doc.result.get("entity_id")),
        )?;
        ensure(
            doc.change.affected_ids == vec!["e1".to_string()],
            format!("preview affected_ids {:?} != [e1]", doc.change.affected_ids),
        )?;
        predicted_id = "e1".to_string();
        preview_after_sha = doc.change.after_sha256.clone();
        ctx.note(format!(
            "preview line.create predicted {} after_sha256={} (input unchanged, no files)",
            predicted_id, preview_after_sha
        ));
        Ok(())
    });

    // 4. Commit the same envelope: predicted id == commit id, hash matches.
    ctx.run_step("exec.commit_matches_preview", |ctx| {
        let args = json!({
            "layer": CURVE_LAYER,
            "a_um": LINE_STD.0,
            "b_um": LINE_STD.1
        });
        let input_bytes = ctx.read_bytes("layer.scarpa")?;
        let input_sha = sha256_hex(&input_bytes);
        let out = ctx.run_cli_ok(
            Tool::Loop,
            &["exec", "layer.scarpa", "line-std.json", "--out", "p01-line.scarpa"],
        )?;
        let doc = parse_command_result(&out.stdout)?;
        let out_bytes = ctx.read_bytes("p01-line.scarpa")?;
        let out_sha = sha256_hex(&out_bytes);
        read_scarpa_checked(ctx, "p01-line.scarpa")?;
        check_result_common(
            &doc,
            "drawing.line.create",
            "agent",
            "curves-agent",
            "commit",
            &args,
            &input_sha,
            Some(&out_sha),
            0,
        )?;
        ensure(
            doc.result.get("entity_id").and_then(|v| v.as_str()) == Some(predicted_id.as_str()),
            format!(
                "commit entity_id {:?} != preview predicted `{}`",
                doc.result.get("entity_id"),
                predicted_id
            ),
        )?;
        ensure(
            preview_after_sha == out_sha,
            format!(
                "preview after_sha256 {} != committed output sha256 {}",
                preview_after_sha, out_sha
            ),
        )?;
        ensure(
            doc.change.affected_ids == vec![predicted_id.clone()],
            "commit affected_ids != predicted id",
        )?;
        ctx.note(format!(
            "commit line.create: predicted == committed id {}, preview hash == commit hash",
            predicted_id
        ));
        Ok(())
    });

    // 5. Commit the remaining curve entities in a fixed order, e2..e13.
    ctx.run_step("exec.create_curves", |ctx| {
        let entities: [(&str, &str, &str, Value); 11] = [
            (
                "e2",
                "drawing.line.create",
                "line-ellipse.json",
                json!({"layer": CURVE_LAYER, "a_um": LINE_ELLIPSE.0, "b_um": LINE_ELLIPSE.1}),
            ),
            (
                "e3",
                "drawing.line.create",
                "line-spline.json",
                json!({"layer": CURVE_LAYER, "a_um": LINE_SPLINE.0, "b_um": LINE_SPLINE.1}),
            ),
            (
                "e4",
                "drawing.line.create",
                "line-bulge.json",
                json!({"layer": CURVE_LAYER, "a_um": LINE_BULGE.0, "b_um": LINE_BULGE.1}),
            ),
            (
                "e5",
                "drawing.polyline.create",
                "poly-open.json",
                json!({
                    "layer": CURVE_LAYER,
                    "points_um": POLY_OPEN_POINTS,
                    "closed": false,
                    "bulges_mdeg": POLY_OPEN_BULGES
                }),
            ),
            (
                "e6",
                "drawing.polyline.create",
                "poly-closed.json",
                json!({
                    "layer": CURVE_LAYER,
                    "points_um": POLY_CLOSED_POINTS,
                    "closed": true,
                    "bulges_mdeg": POLY_CLOSED_BULGES
                }),
            ),
            (
                "e7",
                "drawing.arc.create",
                "arc.json",
                json!({
                    "layer": CURVE_LAYER,
                    "center_um": ARC_CENTER,
                    "radius_um": ARC_RADIUS,
                    "start_mdeg": ARC_START,
                    "sweep_mdeg": ARC_SWEEP
                }),
            ),
            (
                "e8",
                "drawing.circle.create",
                "circle.json",
                json!({
                    "layer": CURVE_LAYER,
                    "center_um": CIRCLE_CENTER,
                    "radius_um": CIRCLE_RADIUS
                }),
            ),
            (
                "e9",
                "drawing.ellipse.create",
                "ellipse-full.json",
                json!({
                    "layer": CURVE_LAYER,
                    "center_um": ELLIPSE_FULL_CENTER,
                    "major_radius_um": ELLIPSE_FULL_MAJOR,
                    "minor_radius_um": ELLIPSE_FULL_MINOR
                }),
            ),
            (
                "e10",
                "drawing.ellipse.create",
                "ellipse-arc.json",
                json!({
                    "layer": CURVE_LAYER,
                    "center_um": ELLIPSE_ARC_CENTER,
                    "major_radius_um": ELLIPSE_ARC_MAJOR,
                    "minor_radius_um": ELLIPSE_ARC_MINOR,
                    "rotation_mdeg": ELLIPSE_ARC_ROTATION,
                    "start_mdeg": ELLIPSE_ARC_START,
                    "sweep_mdeg": ELLIPSE_ARC_SWEEP
                }),
            ),
            (
                "e11",
                "drawing.spline.create",
                "spline-open.json",
                json!({
                    "layer": CURVE_LAYER,
                    "control_points_um": SPLINE_OPEN_POINTS
                }),
            ),
            (
                "e12",
                "drawing.spline.create",
                "spline-closed.json",
                json!({
                    "layer": CURVE_LAYER,
                    "control_points_um": SPLINE_CLOSED_POINTS,
                    "degree": 3,
                    "closed": true
                }),
            ),
        ];
        let mut prev = "p01-line.scarpa".to_string();
        for (index, (id, name, env_file, args)) in entities.iter().enumerate() {
            let env = make_envelope(name, 1, "agent", "curves-agent", "commit", args.clone());
            write_envelope(ctx, env_file, &env)?;
            let out_plan = format!("p{:02}.scarpa", index + 2);
            commit_entity(
                ctx,
                &prev,
                env_file,
                &out_plan,
                name,
                "agent",
                "curves-agent",
                args,
                id,
            )?;
            prev = out_plan;
        }
        // e13 text (not a curve but part of the one-of-every-kind plan).
        let text_args = json!({
            "layer": CURVE_LAYER,
            "position_um": [20000, 200000],
            "height_um": 3500,
            "text": "CURVES"
        });
        let env = make_envelope(
            "drawing.text.create",
            1,
            "human",
            "curves-drafter",
            "commit",
            text_args.clone(),
        );
        write_envelope(ctx, "text.json", &env)?;
        commit_entity(
            ctx,
            &prev,
            "text.json",
            "p13.scarpa",
            "drawing.text.create",
            "human",
            "curves-drafter",
            &text_args,
            "e13",
        )?;
        ctx.note(format!(
            "created e1..e13 via exec: 4 lines, 2 bulge polylines (open/closed), arc, circle, 2 ellipses, 2 splines, text"
        ));
        Ok(())
    });

    // 6. Final plan export-json: deterministic, schema-10 flat fields/kinds/sheets.
    ctx.run_step("verify.export_json", |ctx| {
        let plan = export_plan_json(ctx, "p13.scarpa", "final.json")?;
        read_scarpa_checked(ctx, "p13.scarpa")?;
        let c = plan.counts();
        ensure(
            c.total == 13
                && c.confirmed == 13
                && c.proposed == 0
                && c.lines == 4
                && c.polylines == 2
                && c.arcs == 1
                && c.circles == 1
                && c.ellipses == 2
                && c.splines == 2
                && c.texts == 1,
            format!("final plan counts {:?}, expected 13/13/0 l4 pl2 a1 c1 e2 s2 t1", c),
        )?;
        ensure(
            plan.name == PLAN_NAME && plan.next_id == 14,
            format!("final plan name={} next_id={}, expected {} / 14", plan.name, plan.next_id, PLAN_NAME),
        )?;
        ensure(
            plan.layers.iter().any(|l| l.name == CURVE_LAYER && !l.locked && l.visible),
            "final plan lacks unlocked visible layer `curves`",
        )?;
        // Existing flat fields for each new kind.
        for id in ["e1", "e2", "e3", "e4"] {
            let e = plan.entity(id).ok_or_else(|| format!("final plan lacks {}", id))?;
            check_entity_metadata(e, "line", CURVE_LAYER)?;
            ensure(
                e.a_um.is_some() && e.b_um.is_some(),
                format!("line {} lacks endpoints", id),
            )?;
        }
        let e5 = plan.entity("e5").ok_or("final plan lacks e5")?;
        check_entity_metadata(e5, "polyline", CURVE_LAYER)?;
        ensure(
            e5.closed == Some(false)
                && e5.bulges_mdeg == POLY_OPEN_BULGES
                && e5.points_um.len() == 3,
            format!(
                "e5 open bulge polyline drift: closed={:?} bulges={:?} points={}",
                e5.closed, e5.bulges_mdeg, e5.points_um.len()
            ),
        )?;
        let e6 = plan.entity("e6").ok_or("final plan lacks e6")?;
        check_entity_metadata(e6, "polyline", CURVE_LAYER)?;
        ensure(
            e6.closed == Some(true)
                && e6.bulges_mdeg == POLY_CLOSED_BULGES
                && e6.points_um.len() == 4,
            format!(
                "e6 closed bulge polyline drift: closed={:?} bulges={:?} points={}",
                e6.closed, e6.bulges_mdeg, e6.points_um.len()
            ),
        )?;
        let e7 = plan.entity("e7").ok_or("final plan lacks e7")?;
        check_entity_metadata(e7, "arc", CURVE_LAYER)?;
        ensure(
            e7.radius_um == Some(ARC_RADIUS as f64)
                && e7.sweep_mdeg == Some(ARC_SWEEP as f64),
            format!("e7 arc geometry drift: radius={:?} sweep={:?}", e7.radius_um, e7.sweep_mdeg),
        )?;
        let e8 = plan.entity("e8").ok_or("final plan lacks e8")?;
        check_entity_metadata(e8, "circle", CURVE_LAYER)?;
        ensure(
            e8.radius_um == Some(CIRCLE_RADIUS as f64),
            format!("e8 circle radius {:?} != {}", e8.radius_um, CIRCLE_RADIUS),
        )?;
        let e9 = plan.entity("e9").ok_or("final plan lacks e9")?;
        check_entity_metadata(e9, "ellipse", CURVE_LAYER)?;
        ensure(
            e9.major_radius_um == Some(ELLIPSE_FULL_MAJOR as f64)
                && e9.minor_radius_um == Some(ELLIPSE_FULL_MINOR as f64)
                && e9.rotation_mdeg == Some(0.0)
                && e9.start_mdeg == Some(0.0)
                && e9.sweep_mdeg == Some(360_000.0),
            format!(
                "e9 full ellipse defaults drift: major={:?} minor={:?} rot={:?} start={:?} sweep={:?}",
                e9.major_radius_um, e9.minor_radius_um, e9.rotation_mdeg, e9.start_mdeg, e9.sweep_mdeg
            ),
        )?;
        let e10 = plan.entity("e10").ok_or("final plan lacks e10")?;
        check_entity_metadata(e10, "ellipse", CURVE_LAYER)?;
        ensure(
            e10.major_radius_um == Some(ELLIPSE_ARC_MAJOR as f64)
                && e10.minor_radius_um == Some(ELLIPSE_ARC_MINOR as f64)
                && e10.rotation_mdeg == Some(ELLIPSE_ARC_ROTATION as f64)
                && e10.start_mdeg == Some(ELLIPSE_ARC_START as f64)
                && e10.sweep_mdeg == Some(ELLIPSE_ARC_SWEEP as f64),
            format!(
                "e10 elliptical arc geometry drift: major={:?} minor={:?} rot={:?} start={:?} sweep={:?}",
                e10.major_radius_um, e10.minor_radius_um, e10.rotation_mdeg, e10.start_mdeg, e10.sweep_mdeg
            ),
        )?;
        let e11 = plan.entity("e11").ok_or("final plan lacks e11")?;
        check_entity_metadata(e11, "spline", CURVE_LAYER)?;
        ensure(
            e11.control_points_um.len() == 4
                && e11.degree == Some(3.0)
                && e11.closed == Some(false),
            format!(
                "e11 open spline defaults drift: points={} degree={:?} closed={:?}",
                e11.control_points_um.len(),
                e11.degree,
                e11.closed
            ),
        )?;
        let e12 = plan.entity("e12").ok_or("final plan lacks e12")?;
        check_entity_metadata(e12, "spline", CURVE_LAYER)?;
        ensure(
            e12.control_points_um.len() == 4
                && e12.degree == Some(3.0)
                && e12.closed == Some(true),
            format!(
                "e12 closed spline drift: points={} degree={:?} closed={:?}",
                e12.control_points_um.len(),
                e12.degree,
                e12.closed
            ),
        )?;
        let e13 = plan.entity("e13").ok_or("final plan lacks e13")?;
        check_entity_metadata(e13, "text", CURVE_LAYER)?;
        ensure(
            e13.text.as_deref() == Some("CURVES") && e13.height_um == Some(3500.0),
            format!("e13 text drift: {:?} / {:?}", e13.text, e13.height_um),
        )?;
        validate_plan_doc(&plan)?;
        ctx.note("export-json deterministic schema 10: e1..e13 fields/kinds/bulges/defaults validated");
        Ok(())
    });

    // 7. Report: counts, lengths, exact areas, curved intersections, DERIVED.
    ctx.run_step("verify.report_measurements", |ctx| {
        let plan = parse_plan_checked(ctx, "final.json")?;
        let rep = report_of(ctx, "p13.scarpa")?;
        check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 0)?;
        let e = &rep.entities;
        ensure(
            e.total == 13
                && e.confirmed == 13
                && e.proposed == 0
                && e.lines == 4
                && e.polylines == 2
                && e.arcs == 1
                && e.circles == 1
                && e.ellipses == 2
                && e.splines == 2
                && e.texts == 1,
            format!(
                "report entity counts drift: total={} confirmed={} proposed={} lines={} polylines={} arcs={} circles={} ellipses={} splines={} texts={}",
                e.total, e.confirmed, e.proposed, e.lines, e.polylines, e.arcs, e.circles, e.ellipses, e.splines, e.texts
            ),
        )?;
        let curves_layer = rep
            .layers
            .iter()
            .find(|l| l.name == CURVE_LAYER)
            .ok_or_else(|| format!("report lacks layer {}", CURVE_LAYER))?;
        ensure(
            curves_layer.entities == 13 && curves_layer.visible && !curves_layer.locked,
            format!(
                "report layer {} entities={} visible={} locked={}, expected 13/true/false",
                CURVE_LAYER, curves_layer.entities, curves_layer.visible, curves_layer.locked
            ),
        )?;

        // Exact line/polyline/arc/circle lengths.
        check_length(&rep, "e1", 60_000.0, "line")?;
        check_length(&rep, "e2", 140_000.0, "line through ellipse")?;
        check_length(&rep, "e3", 55_000.0, "line through spline")?;
        check_length(&rep, "e4", 30_000.0, "line through bulge arc")?;
        let open_poly_len = expected_bulge_polyline_length(
            &POLY_OPEN_POINTS,
            &POLY_OPEN_BULGES,
            false,
        );
        check_length(&rep, "e5", open_poly_len, "open bulge polyline")?;
        let closed_poly_len = expected_bulge_polyline_length(
            &POLY_CLOSED_POINTS,
            &POLY_CLOSED_BULGES,
            true,
        );
        check_length(&rep, "e6", closed_poly_len, "closed bulge polyline (stadium)")?;
        let arc_len = ARC_RADIUS as f64 * ARC_SWEEP as f64 * std::f64::consts::PI / 180_000.0;
        check_length(&rep, "e7", arc_len, "arc")?;
        let circle_len = 2.0 * std::f64::consts::PI * CIRCLE_RADIUS as f64;
        check_length(&rep, "e8", circle_len, "circle circumference")?;

        // Flattened ellipse/spline lengths: positive and within chord/radius bounds.
        let ellipse_len = check_positive_length(&rep, "e9", "full ellipse")?;
        let ellipse_min = 2.0 * std::f64::consts::PI * ELLIPSE_FULL_MINOR as f64;
        let ellipse_max = 2.0 * std::f64::consts::PI * ELLIPSE_FULL_MAJOR as f64;
        ensure(
            ellipse_len >= ellipse_min - 1.0 && ellipse_len <= ellipse_max + 1.0,
            format!(
                "full ellipse length {:.3} outside [2πb, 2πa] = [{:.3}, {:.3}]",
                ellipse_len, ellipse_min, ellipse_max
            ),
        )?;
        check_positive_length(&rep, "e10", "elliptical arc")?;
        let spline_open_len = check_positive_length(&rep, "e11", "open cubic spline")?;
        ensure(
            spline_open_len > dist(SPLINE_OPEN_POINTS[0], SPLINE_OPEN_POINTS[3]) - 1e-6,
            format!(
                "open spline length {:.3} must exceed its chord 90000",
                spline_open_len
            ),
        )?;
        check_positive_length(&rep, "e12", "closed spline")?;
        ensure(
            rep.length_of("e13").is_none(),
            format!("text e13 should have no length_um, got {:?}", rep.length_of("e13")),
        )?;

        // Exact / closed-form areas.
        check_area(&rep, "e8", std::f64::consts::PI * (CIRCLE_RADIUS as f64).powi(2), "circle area")?;
        let ellipse_area = std::f64::consts::PI
            * ELLIPSE_FULL_MAJOR as f64
            * ELLIPSE_FULL_MINOR as f64;
        check_area(&rep, "e9", ellipse_area, "full ellipse area πab")?;
        let stadium_area =
            expected_bulge_polyline_area(&POLY_CLOSED_POINTS, &POLY_CLOSED_BULGES);
        check_area(&rep, "e6", stadium_area, "closed bulge polyline area")?;
        ensure(
            rep.area_of("e5").is_none(),
            format!("open polyline e5 must have no area, got {:?}", rep.area_of("e5")),
        )?;
        ensure(
            rep.area_of("e7").is_none(),
            format!("arc e7 must have no area, got {:?}", rep.area_of("e7")),
        )?;
        ensure(
            rep.area_of("e10").is_none(),
            format!("elliptical arc e10 must have no area, got {:?}", rep.area_of("e10")),
        )?;
        ensure(
            rep.area_of("e11").is_none(),
            format!("open spline e11 must have no area, got {:?}", rep.area_of("e11")),
        )?;
        let closed_spline_area = rep
            .area_of("e12")
            .ok_or("report lacks area_um2 e12 (closed spline area)")?;
        ensure(
            closed_spline_area.is_finite() && closed_spline_area > 0.0,
            format!("closed spline area {} is not positive/finite", closed_spline_area),
        )?;

        // Curved intersections: line through full ellipse (2 proper), vertical
        // line through open spline arch (1 proper), vertical line through the
        // open polyline's bulge arc bottom (1 proper).
        // Chord y=60000, center y = chord y + d where d = r cos(45°) = 20000;
        // arc bottom = center y - r = 80000 - 28284.271 = 51715.729.
        let bulge_arc_bottom_y = 80_000.0 - 40_000.0 / (2.0 * (std::f64::consts::FRAC_PI_4).sin());
        check_curve_intersections(
            &rep,
            &[
                CurveHit {
                    a: "e2",
                    b: "e9",
                    kind: "proper",
                    at: Some((270_000.0, 220_000.0)),
                },
                CurveHit {
                    a: "e2",
                    b: "e9",
                    kind: "proper",
                    at: Some((350_000.0, 220_000.0)),
                },
                CurveHit {
                    a: "e3",
                    b: "e11",
                    kind: "proper",
                    at: Some((285_000.0, 75_000.0)),
                },
                CurveHit {
                    a: "e4",
                    b: "e5",
                    kind: "proper",
                    at: Some((50_000.0, bulge_arc_bottom_y)),
                },
            ],
        )?;
        let printed = rep.lengths.len() as i64 + rep.areas.len() as i64 + rep.intersections.len() as i64;
        ensure(
            rep.register.derived == printed,
            format!(
                "DERIVED {} != printed numeric values {} ({} lengths + {} areas + {} intersections)",
                rep.register.derived,
                printed,
                rep.lengths.len(),
                rep.areas.len(),
                rep.intersections.len()
            ),
        )?;
        ctx.note(format!(
            "report: 13 confirmed; ellipse area={:.3} stadium area={:.3} lengths e5={:.3} e6={:.3} e7={:.3} e9={:.3} e11={:.3}; 4 proper curve intersections; DERIVED={}",
            ellipse_area,
            stadium_area,
            open_poly_len,
            closed_poly_len,
            arc_len,
            ellipse_len,
            spline_open_len,
            rep.register.derived
        ));
        Ok(())
    });

    // 8. Render: SVG contains ellipse/arc/path curve elements, honesty markers,
    //    byte-identical on re-run.
    ctx.run_step("verify.render_svg", |ctx| {
        ctx.run_cli_ok(
            Tool::Loop,
            &["render", "p13.scarpa", "curves.svg"],
        )?;
        let svg = ctx.read_text("curves.svg")?;
        check_svg(
            &svg,
            &SvgExpectations {
                plan_name: PLAN_NAME,
                proposed_geometry: false,
            },
        )?;
        ensure(
            svg.contains("<path"),
            "curve render lacks <path> elements (arcs/splines/bulges)",
        )?;
        ensure(
            svg.contains(" A ") || svg.contains("A "),
            "curve render lacks an SVG arc (A) command in path data",
        )?;
        ensure(
            svg.contains("<ellipse") || svg.contains("data-kind=\"ellipse\""),
            "curve render lacks an ellipse element/path",
        )?;
        ensure(
            svg.contains("data-kind=\"spline\"") || svg.matches("<path").count() >= 4,
            "curve render lacks spline path geometry",
        )?;
        ctx.run_cli_ok(
            Tool::Loop,
            &["render", "p13.scarpa", "curves.rerun.svg"],
        )?;
        let svg_again = ctx.read_text("curves.rerun.svg")?;
        ensure(
            svg == svg_again,
            format!(
                "render is not byte-identical on re-run ({} vs {} bytes)",
                svg.len(),
                svg_again.len()
            ),
        )?;
        ctx.note(format!(
            "render SVG: {} bytes with ellipse/arc(A)/path elements, byte-identical re-render",
            svg.len()
        ));
        Ok(())
    });

    // 9. Catalog: ellipse + spline commands with typed args/aliases; polyline
    //    carries optional bulges_mdeg; deterministic `commands --json`.
    ctx.run_step("catalog.curve_commands", |ctx| {
        let first = ctx.run_cli_ok(Tool::Loop, &["commands", "--json"])?;
        let second = ctx.run_cli_ok(Tool::Loop, &["commands", "--json"])?;
        ensure(
            first.stdout == second.stdout,
            "commands --json output is not deterministic",
        )?;
        let entries = parse_command_catalog_full(&first.stdout)?;
        for name in [
            "drawing.ellipse.create",
            "drawing.spline.create",
            "drawing.polyline.create",
        ] {
            let entry = entries
                .iter()
                .find(|e| e.name == name)
                .ok_or_else(|| format!("catalog lacks `{}`", name))?;
            ensure(
                entry.version == 1,
                format!("catalog `{}` version {} != 1", name, entry.version),
            )?;
            ensure(
                entry.mutates == "document" && !entry.undoable,
                format!(
                    "catalog `{}` mutates={} undoable={}, expected document/false",
                    name, entry.mutates, entry.undoable
                ),
            )?;
            let spec = EXPECTED_NEW_ARGS
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, args)| *args)
                .ok_or_else(|| format!("test missing expected args for `{}`", name))?;
            for (arg_name, required) in spec {
                let arg = entry
                    .args
                    .iter()
                    .find(|a| a.name == *arg_name)
                    .ok_or_else(|| format!("catalog `{}` lacks arg `{}`", name, arg_name))?;
                ensure(
                    arg.required == *required,
                    format!(
                        "catalog `{}` arg `{}` required={}, expected {}",
                        name, arg_name, arg.required, required
                    ),
                )?;
                ensure(
                    !arg.ty.trim().is_empty(),
                    format!("catalog `{}` arg `{}` lacks a type", name, arg_name),
                )?;
            }
            let extra: Vec<&str> = entry
                .args
                .iter()
                .map(|a| a.name.as_str())
                .filter(|a| !spec.iter().any(|(n, _)| n == a))
                .collect();
            ensure(
                extra.is_empty(),
                format!("catalog `{}` has unexpected args {:?}", name, extra),
            )?;
            let want_aliases: &[&str] = match name {
                "drawing.ellipse.create" => &["EL"],
                "drawing.spline.create" => &["SPL"],
                "drawing.polyline.create" => &["PL"],
                _ => &[],
            };
            for alias in want_aliases {
                ensure(
                    entry.aliases.iter().any(|a| a == alias),
                    format!(
                        "catalog `{}` aliases {:?} lack `{}`",
                        name, entry.aliases, alias
                    ),
                )?;
            }
            ctx.note(format!(
                "catalog {}: args={:?} aliases={:?} requires_confirm={}",
                name,
                entry.args.iter().map(|a| (a.name.as_str(), a.ty.as_str())).collect::<Vec<_>>(),
                entry.aliases,
                entry.requires_confirm
            ));
        }
        let poly = entries
            .iter()
            .find(|e| e.name == "drawing.polyline.create")
            .unwrap();
        let bulges = poly
            .args
            .iter()
            .find(|a| a.name == "bulges_mdeg")
            .ok_or("drawing.polyline.create lacks optional bulges_mdeg arg")?;
        ensure(
            !bulges.required,
            "drawing.polyline.create arg bulges_mdeg must be optional (required=false)",
        )?;
        ctx.note("catalog: commands --json deterministic; ellipse(EL), spline(SPL), polyline(PL + optional bulges_mdeg) typed args present");
        Ok(())
    });

    // 10. Schema-8 migration: committed fixture if present (true schema-8 SCMB
    //     bytes), else a genuine harness-encoded schema-8 fixture; report +
    //     export-json read it, accept --all writes schema 10 preserving entities.
    ctx.run_step("migration.schema8_fixture", |ctx| {
        let fixture_path = ctx
            .repo_root
            .join("loop")
            .join("tests")
            .join("fixtures")
            .join("plan-schema8.scarpa");
        let (bytes, source) = if fixture_path.is_file() {
            let b = fs::read(&fixture_path).map_err(|e| {
                format!("cannot read committed fixture {}: {}", fixture_path.display(), e)
            })?;
            (b, "committed loop/tests/fixtures/plan-schema8.scarpa".to_string())
        } else {
            (
                schema8_migration_fixture_plan(),
                "harness-encoded genuine schema-8 fixture (committed fixture absent)".to_string(),
            )
        };
        ensure(
            scmb_schema_version(&bytes) == Some(8),
            format!(
                "schema-8 fixture {} does not have SCMB header schema_version 8 (got {:?})",
                source,
                scmb_schema_version(&bytes)
            ),
        )?;
        ctx.write_bytes("schema8.scarpa", &bytes)?;
        let plan_before = export_plan_json(ctx, "schema8.scarpa", "schema8.json")?;
        let rep_before = report_of(ctx, "schema8.scarpa")?;
        check_report_matches_plan(&rep_before, &plan_before)?;
        check_register_for_plan(&rep_before, plan_before.counts().proposed)?;
        ensure(
            plan_before.entities.iter().all(|e| e.bulges_mdeg.is_empty() || e.kind != "polyline"),
            "migrated schema-8 polyline should have empty bulges_mdeg",
        )?;
        run_plan_verb(
            ctx,
            &["accept", "schema8.scarpa", "--all", "schema9.scarpa"],
            "schema9.scarpa",
            "schema9.rerun.scarpa",
        )?;
        read_scarpa_checked(ctx, "schema9.scarpa")?;
        let plan_after = export_plan_json(ctx, "schema9.scarpa", "schema9.json")?;
        check_accept_only(&plan_before, &plan_after)?;
        ensure(
            plan_after.entities.iter().all(|e| e.state == "confirmed"),
            "accept --all on migrated schema-8 plan left proposed entities",
        )?;
        ensure(
            plan_after.entities.len() == plan_before.entities.len()
                && plan_after.next_id == plan_before.next_id
                && plan_after.layers == plan_before.layers
                && plan_after.paper_width_um == plan_before.paper_width_um
                && plan_after.paper_height_um == plan_before.paper_height_um,
            "schema-8 migration changed entity count/next_id/layers/paper",
        )?;
        let rep_after = report_of(ctx, "schema9.scarpa")?;
        check_report_matches_plan(&rep_after, &plan_after)?;
        check_register_for_plan(&rep_after, 0)?;
        ctx.note(format!(
            "schema-8 migration via {}: {} entities read (report/export exit 0); accept --all re-encoded schema 10 preserving all {} entities",
            source,
            plan_before.entities.len(),
            plan_after.entities.len()
        ));
        Ok(())
    });

    // 11. Invalid curve args: typed exit 1, no output, input untouched.
    ctx.run_step("exec.invalid_curve_args", |ctx| {
        let cases: Vec<(&str, &str, Value, &[&str])> = vec![
            (
                "bulge-length-mismatch",
                "drawing.polyline.create",
                json!({
                    "layer": CURVE_LAYER,
                    "points_um": [[10000, 10000], [20000, 10000]],
                    "bulges_mdeg": [90000]
                }),
                &["bulge"],
            ),
            (
                "bulge-angle-full-turn",
                "drawing.polyline.create",
                json!({
                    "layer": CURVE_LAYER,
                    "points_um": [[10000, 10000], [20000, 10000]],
                    "bulges_mdeg": [360000, 0]
                }),
                &["bulge"],
            ),
            (
                "ellipse-zero-major",
                "drawing.ellipse.create",
                json!({
                    "layer": CURVE_LAYER,
                    "center_um": [100000, 100000],
                    "major_radius_um": 0,
                    "minor_radius_um": 5000
                }),
                &["radius"],
            ),
            (
                "ellipse-minor-gt-major",
                "drawing.ellipse.create",
                json!({
                    "layer": CURVE_LAYER,
                    "center_um": [100000, 100000],
                    "major_radius_um": 5000,
                    "minor_radius_um": 6000
                }),
                &["minor", "radius"],
            ),
            (
                "ellipse-zero-sweep",
                "drawing.ellipse.create",
                json!({
                    "layer": CURVE_LAYER,
                    "center_um": [100000, 100000],
                    "major_radius_um": 8000,
                    "minor_radius_um": 4000,
                    "sweep_mdeg": 0
                }),
                &["sweep"],
            ),
            (
                "ellipse-sweep-too-large",
                "drawing.ellipse.create",
                json!({
                    "layer": CURVE_LAYER,
                    "center_um": [100000, 100000],
                    "major_radius_um": 8000,
                    "minor_radius_um": 4000,
                    "sweep_mdeg": 360001
                }),
                &["sweep"],
            ),
            (
                "spline-degree-exceeds-points",
                "drawing.spline.create",
                json!({
                    "layer": CURVE_LAYER,
                    "control_points_um": [[10000, 10000], [20000, 20000]],
                    "degree": 3
                }),
                &["degree"],
            ),
            (
                "spline-degree-range",
                "drawing.spline.create",
                json!({
                    "layer": CURVE_LAYER,
                    "control_points_um": [[10000, 10000], [20000, 20000], [30000, 10000]],
                    "degree": 0
                }),
                &["degree"],
            ),
            (
                "spline-too-few-points",
                "drawing.spline.create",
                json!({
                    "layer": CURVE_LAYER,
                    "control_points_um": [[10000, 10000]],
                    "degree": 1
                }),
                &["point", "control"],
            ),
        ];
        for (i, (label, name, args, fragments)) in cases.iter().enumerate() {
            let env = make_envelope(
                name,
                1,
                "agent",
                "curves-agent",
                "commit",
                args.clone(),
            );
            let file = format!("err-{:02}-{}.json", i + 1, label);
            let out = format!("err-{:02}-{}.scarpa", i + 1, label);
            write_envelope(ctx, &file, &env)?;
            expect_exec_typed_failure(ctx, "layer.scarpa", &file, &out, label, fragments)?;
            ctx.note(format!(
                "invalid curve args `{}` -> typed exit 1, no output",
                label
            ));
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulge_analytic_helpers_match_stadium_and_quarter_arc() {
        // Quarter arc chord 40000: r = 20000/sin45 = 28284.271, arc length 44428.820.
        let quarter = bulge_segment_length(40_000.0, 90_000);
        let r = 40_000.0 / (2.0 * (std::f64::consts::FRAC_PI_4).sin());
        assert!((quarter - r * std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        // Open 3-point polyline: arc + one straight 40000 chord.
        let open_len = expected_bulge_polyline_length(
            &POLY_OPEN_POINTS,
            &POLY_OPEN_BULGES,
            false,
        );
        assert!((open_len - (quarter + 40_000.0)).abs() < 1e-6);

        // Stadium: 60000×30000 rectangle plus two 180° bulges of radius 15000
        // => area = 1.8e9 + π·15000², perimeter = 120000 + 2π·15000.
        let area = expected_bulge_polyline_area(&POLY_CLOSED_POINTS, &POLY_CLOSED_BULGES);
        let want_area = 60_000.0 * 30_000.0
            + std::f64::consts::PI * 15_000.0 * 15_000.0;
        assert!((area - want_area).abs() < 1e-5, "area {} vs {}", area, want_area);
        let len = expected_bulge_polyline_length(
            &POLY_CLOSED_POINTS,
            &POLY_CLOSED_BULGES,
            true,
        );
        let want_len = 120_000.0 + 2.0 * std::f64::consts::PI * 15_000.0;
        assert!((len - want_len).abs() < 1e-6, "len {} vs {}", len, want_len);

        // All-straight closed square: shoelace 40000², no arc addition.
        let square = [[0, 0], [40000, 0], [40000, 40000], [0, 40000]];
        assert!(
            (expected_bulge_polyline_area(&square, &[0, 0, 0, 0]) - 1.6e9).abs() < 1e-6
        );
    }

    #[test]
    fn schema8_fixture_is_genuine_v8_scmb() {
        let bytes = schema8_migration_fixture_plan();
        assert_eq!(super::scmb_schema_version(&bytes), Some(8));
        assert_eq!(u16::from_le_bytes([bytes[6], bytes[7]]), 8);
        assert_eq!(crate::command::crc32c(&bytes[32..]), u32::from_le_bytes([
            bytes[16], bytes[17], bytes[18], bytes[19]
        ]));
        assert_eq!(bytes, schema8_migration_fixture_plan());
    }
}
