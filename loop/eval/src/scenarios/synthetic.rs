//! Scenario 1 — `synthetic_image_loop`:
//! synthetic sheet → raster sensor → sensed JSON vs truth → Blood import
//! (binary `.scarpa` plan) → report (all PROPOSED) → deterministic re-import /
//! export-json → proposed render → accept → move e1 → report/geometry →
//! moved render (deterministic).
//!
//! Authored plan files are binary SCMB v1 `.scarpa` (plan schema 8). Debug
//! JSON (`scarpa.plan/1`) is obtained only through `scarpa-loop export-json`
//! and is never passed back as a plan input.

use super::{
    check_register_for_plan, ensure, export_plan_json, parse_plan_checked, read_scarpa_checked,
    report_of, require_file, run_plan_verb, ScenarioCtx, Tool,
};
use crate::geom::{match_lines, LineSeg, MatchParams};
use crate::model::{
    check_accept_only, check_import_matches_sensed, check_shift, parse_sensed_file, read_json,
    validate_sensed_doc,
};
use crate::svg::{check_svg, SvgExpectations};
use std::fs;

/// Declared paper passed to `scarpa-sense image --paper 297x210`.
pub const PAPER_W_UM: f64 = 297_000.0;
pub const PAPER_H_UM: f64 = 210_000.0;
/// Ground-truth line matching tolerances (task: 3 mm, angle < 3°).
pub const ENDPOINT_TOL_UM: f64 = 3_000.0;
pub const ANGLE_TOL_DEG: f64 = 3.0;
/// Minimum recall/precision on the clean synthetic sheet.
pub const MIN_RECALL: f64 = 0.70;
pub const MIN_PRECISION: f64 = 0.70;
/// Generous clean-sheet residual bound (rasterisation + tracing, no noise).
pub const MAX_RESIDUAL_UM: f64 = 1_000.0;

const MOVE_DX_UM: i64 = 5_000;
const MOVE_DY_UM: i64 = -3_000;

pub fn run(ctx: &mut ScenarioCtx) {
    let mut plan_bytes: Vec<u8> = Vec::new();
    let mut plan_json_bytes: Vec<u8> = Vec::new();
    let mut plan_entity_count: usize = 0;
    let mut plan_name = String::new();

    // 1. Synthetic sheet + ground truth.
    ctx.run_step("sense.synthetic", |ctx| {
        ctx.run_cli_ok(Tool::Sense, &["synthetic", "sheet.png", "truth.json"])?;
        require_file(ctx, "sheet.png")?;
        require_file(ctx, "truth.json")?;
        Ok(())
    });

    // 2. Raster sensor on the declared A4-landscape paper.
    ctx.run_step("sense.image", |ctx| {
        ctx.run_cli_ok(
            Tool::Sense,
            &[
                "image",
                "sheet.png",
                "--paper",
                "297x210",
                "--out",
                "sensed.json",
            ],
        )?;
        require_file(ctx, "sensed.json")?;
        Ok(())
    });

    // 3. Sensed JSON vs truth lines + honesty/residual/calibration checks.
    ctx.run_step("check.sensed_vs_truth", |ctx| {
        let sensed = parse_sensed_file(&ctx.path("sensed.json"))?;
        validate_sensed_doc(&sensed)?;
        if sensed.calibration != "known" {
            return Err(format!(
                "paper.calibration is `{}`, expected `known` for declared --paper 297x210 (note: {})",
                sensed.calibration, sensed.paper_note
            ));
        }
        if (sensed.paper_width_um - PAPER_W_UM).abs() > 1.0
            || (sensed.paper_height_um - PAPER_H_UM).abs() > 1.0
        {
            return Err(format!(
                "sensed paper is {}x{} µm, expected declared 297x210 mm ({}x{} µm)",
                sensed.paper_width_um,
                sensed.paper_height_um,
                PAPER_W_UM,
                PAPER_H_UM
            ));
        }
        let max_residual = sensed
            .entities
            .iter()
            .map(|e| e.residual_um)
            .fold(0.0_f64, f64::max);
        if max_residual > MAX_RESIDUAL_UM {
            return Err(format!(
                "max sensed residual {:.3} µm exceeds clean-sheet bound {:.0} µm",
                max_residual, MAX_RESIDUAL_UM
            ));
        }
        let truth_doc = read_json(&ctx.path("truth.json"))?;
        let truth_lines = crate::model::parse_truth_lines(&truth_doc)?;
        if truth_lines.is_empty() {
            return Err("truth.json contains no ground-truth line entities".to_string());
        }
        let sensed_lines: Vec<LineSeg> = sensed
            .entities
            .iter()
            .filter(|e| e.kind == "line")
            .filter_map(|e| e.line_seg())
            .collect();
        let params = MatchParams {
            endpoint_tol_um: ENDPOINT_TOL_UM,
            angle_tol_deg: ANGLE_TOL_DEG,
        };
        let outcome = match_lines(&truth_lines, &sensed_lines, &params);
        let stats = format!(
            "truth_lines={} sensed_lines={} matched={} recall={:.3} precision={:.3} max_endpoint_um={} max_angle_deg={} max_residual_um={:.3}",
            outcome.truth_count,
            outcome.sensed_count,
            outcome.matched,
            outcome.recall,
            outcome.precision,
            outcome
                .max_endpoint_um
                .map(|v| format!("{:.1}", v))
                .unwrap_or_else(|| "n/a".to_string()),
            outcome
                .max_angle_deg
                .map(|v| format!("{:.3}", v))
                .unwrap_or_else(|| "n/a".to_string()),
            max_residual
        );
        ctx.note(format!("synthetic: {}", stats));
        if outcome.recall < MIN_RECALL {
            return Err(format!(
                "line recall {:.3} ({}/{}) below minimum {:.2} (endpoint tol {:.0} µm, angle tol {:.1}°) [{}]",
                outcome.recall,
                outcome.matched,
                outcome.truth_count,
                MIN_RECALL,
                ENDPOINT_TOL_UM,
                ANGLE_TOL_DEG,
                stats
            ));
        }
        if outcome.precision < MIN_PRECISION {
            return Err(format!(
                "line precision {:.3} ({}/{}) below minimum {:.2} (endpoint tol {:.0} µm, angle tol {:.1}°) [{}]",
                outcome.precision,
                outcome.matched,
                outcome.sensed_count,
                MIN_PRECISION,
                ENDPOINT_TOL_UM,
                ANGLE_TOL_DEG,
                stats
            ));
        }
        Ok(())
    });

    // 4. Import sensed -> binary plan.scarpa: every entity proposed, provenance
    //    sensed. Debug JSON only via export-json (run twice, byte-identical).
    ctx.run_step("loop.import_sensed", |ctx| {
        ctx.run_cli_ok(Tool::Loop, &["import-sensed", "sensed.json", "plan.scarpa"])?;
        let sensed = parse_sensed_file(&ctx.path("sensed.json"))?;
        let plan = export_plan_json(ctx, "plan.scarpa", "plan.json")?;
        check_import_matches_sensed(&plan, &sensed)?;
        plan_bytes = read_scarpa_checked(ctx, "plan.scarpa")?;
        plan_json_bytes = ctx.read_bytes("plan.json")?;
        plan_entity_count = plan.entities.len();
        plan_name = plan.name.clone();
        ensure(
            plan_entity_count > 0,
            "import-sensed produced a plan with zero entities",
        )?;
        Ok(())
    });

    // 5. Report before accept: all proposed, register honesty.
    ctx.run_step("loop.report_proposed", |ctx| {
        let plan = parse_plan_checked(ctx, "plan.json")?;
        let rep = report_of(ctx, "plan.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, plan_entity_count as i64)?;
        ensure(
            rep.entities.total == plan_entity_count as i64
                && rep.entities.confirmed == 0
                && rep.entities.proposed == plan_entity_count as i64,
            format!(
                "expected all {} entities proposed before accept, report has total={} confirmed={} proposed={}",
                plan_entity_count, rep.entities.total, rep.entities.confirmed, rep.entities.proposed
            ),
        )?;
        ensure(
            rep.register.raw.contains("FACTS 0")
                && rep.register.raw.contains("DERIVED")
                && rep.register.raw.contains(&format!("PROPOSED {}", plan_entity_count)),
            format!(
                "register line must contain `FACTS 0`, `DERIVED`, `PROPOSED {}`: {}",
                plan_entity_count, rep.register.raw
            ),
        )?;
        Ok(())
    });

    // 6. Re-running import produces byte-identical plan.scarpa bytes, and the
    //    debug export of the independently produced re-run plan is
    //    byte-identical to plan.json (export-json determinism is also checked
    //    inside export_plan_json above).
    ctx.run_step("loop.import_deterministic", |ctx| {
        ctx.run_cli_ok(
            Tool::Loop,
            &["import-sensed", "sensed.json", "plan.rerun.scarpa"],
        )?;
        let rerun = ctx.read_bytes("plan.rerun.scarpa")?;
        ensure(
            rerun == plan_bytes,
            format!(
                "re-running import-sensed is not byte-identical: plan.scarpa {} bytes vs plan.rerun.scarpa {} bytes",
                plan_bytes.len(),
                rerun.len()
            ),
        )?;
        ctx.run_cli_ok(
            Tool::Loop,
            &["export-json", "plan.rerun.scarpa", "plan.rerun.json"],
        )?;
        let rerun_json = ctx.read_bytes("plan.rerun.json")?;
        ensure(
            rerun_json == plan_json_bytes,
            format!(
                "export-json of the re-run plan is not byte-identical to plan.json: {} bytes vs {} bytes",
                plan_json_bytes.len(),
                rerun_json.len()
            ),
        )?;
        let _ = fs::remove_file(ctx.path("plan.rerun.scarpa"));
        let _ = fs::remove_file(ctx.path("plan.rerun.json"));
        Ok(())
    });

    // 7. Render proposed: PROPOSED ghost styling + register block.
    ctx.run_step("loop.render_proposed", |ctx| {
        ctx.run_cli_ok(Tool::Loop, &["render", "plan.scarpa", "before.svg"])?;
        let svg = ctx.read_text("before.svg")?;
        check_svg(
            &svg,
            &SvgExpectations {
                plan_name: &plan_name,
                proposed_geometry: true,
            },
        )
    });

    // 8. Render is byte-deterministic.
    ctx.run_step("loop.render_proposed_deterministic", |ctx| {
        ctx.run_cli_ok(Tool::Loop, &["render", "plan.scarpa", "before.rerun.svg"])?;
        let a = ctx.read_bytes("before.svg")?;
        let b = ctx.read_bytes("before.rerun.svg")?;
        ensure(
            a == b,
            format!(
                "render is not byte-deterministic: before.svg {} bytes vs re-run {} bytes",
                a.len(),
                b.len()
            ),
        )?;
        let _ = fs::remove_file(ctx.path("before.rerun.svg"));
        Ok(())
    });

    // 9. Accept --all: proposed -> confirmed, only state changes. The verb is
    //    re-run to confirmed.rerun.scarpa and must be byte-identical; the
    //    debug export is re-run twice inside export_plan_json.
    ctx.run_step("loop.accept_all", |ctx| {
        run_plan_verb(
            ctx,
            &["accept", "plan.scarpa", "--all", "confirmed.scarpa"],
            "confirmed.scarpa",
            "confirmed.rerun.scarpa",
        )?;
        let before = parse_plan_checked(ctx, "plan.json")?;
        let after = export_plan_json(ctx, "confirmed.scarpa", "confirmed.json")?;
        check_accept_only(&before, &after)?;
        ensure(
            after.entities.iter().all(|e| e.state == "confirmed"),
            "accept --all left non-confirmed entities",
        )?;
        ensure(
            after.entities.len() == plan_entity_count,
            format!(
                "accept changed entity count {} -> {}",
                plan_entity_count,
                after.entities.len()
            ),
        )?;
        read_scarpa_checked(ctx, "confirmed.scarpa")?;
        let rep = report_of(ctx, "confirmed.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &after)?;
        check_register_for_plan(&rep, 0)?;
        ensure(
            rep.entities.proposed == 0 && rep.entities.confirmed == plan_entity_count as i64,
            format!(
                "after accept expected confirmed={} proposed=0, report has confirmed={} proposed={}",
                plan_entity_count, rep.entities.confirmed, rep.entities.proposed
            ),
        )?;
        Ok(())
    });

    // 10. Move e1 by (+5000, -3000) µm: exact geometry shift, others untouched,
    //     byte-identical .scarpa on re-run.
    ctx.run_step("loop.move_e1", |ctx| {
        let before = parse_plan_checked(ctx, "confirmed.json")?;
        ensure(
            before.entity("e1").is_some(),
            "confirmed plan has no entity e1 to move",
        )?;
        let dx = MOVE_DX_UM.to_string();
        let dy = MOVE_DY_UM.to_string();
        run_plan_verb(
            ctx,
            &["move", "confirmed.scarpa", "e1", &dx, &dy, "moved.scarpa"],
            "moved.scarpa",
            "moved.rerun.scarpa",
        )?;
        let after = export_plan_json(ctx, "moved.scarpa", "moved.json")?;
        read_scarpa_checked(ctx, "moved.scarpa")?;
        check_shift(
            &before,
            &after,
            "e1",
            MOVE_DX_UM as f64,
            MOVE_DY_UM as f64,
        )?;
        ensure(
            after.entities.len() == plan_entity_count,
            format!(
                "move changed entity count {} -> {}",
                plan_entity_count,
                after.entities.len()
            ),
        )?;
        Ok(())
    });

    // 11. Report moved plan: counts consistent, no proposed.
    ctx.run_step("loop.report_moved", |ctx| {
        let moved = parse_plan_checked(ctx, "moved.json")?;
        let rep = report_of(ctx, "moved.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &moved)?;
        check_register_for_plan(&rep, 0)?;
        ensure(
            rep.entities.total == plan_entity_count as i64
                && rep.entities.confirmed == plan_entity_count as i64
                && rep.entities.proposed == 0,
            format!(
                "moved report counts inconsistent: total={} confirmed={} proposed={} (expected {})",
                rep.entities.total,
                rep.entities.confirmed,
                rep.entities.proposed,
                plan_entity_count
            ),
        )?;
        // Intersections are recomputed deterministically after the move: the
        // printed count must equal the printed list (validated in report_of).
        ctx.note(format!(
            "moved: entities={} intersections={} (proper={} endpoint={} overlap={}) derived={}",
            rep.entities.total,
            rep.intersections_count,
            rep.kind_count("proper"),
            rep.kind_count("endpoint"),
            rep.kind_count("overlap"),
            rep.register.derived
        ));
        Ok(())
    });

    // 12. Render moved (confirmed) plan.
    ctx.run_step("loop.render_moved", |ctx| {
        ctx.run_cli_ok(Tool::Loop, &["render", "moved.scarpa", "after.svg"])?;
        let moved = parse_plan_checked(ctx, "moved.json")?;
        let svg = ctx.read_text("after.svg")?;
        check_svg(
            &svg,
            &SvgExpectations {
                plan_name: &moved.name,
                proposed_geometry: false,
            },
        )
    });

    // 13. Render after move is byte-deterministic.
    ctx.run_step("loop.render_moved_deterministic", |ctx| {
        ctx.run_cli_ok(Tool::Loop, &["render", "moved.scarpa", "after.rerun.svg"])?;
        let a = ctx.read_bytes("after.svg")?;
        let b = ctx.read_bytes("after.rerun.svg")?;
        ensure(
            a == b,
            format!(
                "after-move render is not byte-deterministic: after.svg {} bytes vs re-run {} bytes",
                a.len(),
                b.len()
            ),
        )?;
        let _ = fs::remove_file(ctx.path("after.rerun.svg"));
        Ok(())
    });
}
