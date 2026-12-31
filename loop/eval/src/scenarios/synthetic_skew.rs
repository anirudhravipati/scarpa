//! Scenario 2 — `synthetic_skew_noise_loop`:
//! synthetic sheet with skew (-7°) and fixed-seed speckle noise (100) →
//! raster sensor with declared paper → tightened sensed-vs-truth thresholds →
//! binary `.scarpa` import/report → proposed render determinism → accept →
//! confirmed render determinism. `export-json` determinism is checked by
//! `export_plan_json` on both the imported and accepted plans.

use super::synthetic::{check_synthetic_sensed, PAPER_H_UM, PAPER_W_UM};
use super::{
    check_register_for_plan, ensure, export_plan_json, parse_plan_checked, read_scarpa_checked,
    report_of, require_file, run_plan_verb, ScenarioCtx, Tool,
};
use crate::model::{check_accept_only, check_import_matches_sensed, parse_sensed_file};
use crate::svg::{check_svg, SvgExpectations};
use std::fs;

pub fn run(ctx: &mut ScenarioCtx) {
    let mut plan_entity_count: usize = 0;
    let mut plan_name = String::new();

    // 1. Skewed + noisy synthetic sheet and its ground truth.
    ctx.run_step("sense.synthetic_skew_noise", |ctx| {
        ctx.run_cli_ok(
            Tool::Sense,
            &[
                "synthetic",
                "sheet.png",
                "truth.json",
                "--skew",
                "-7",
                "--noise",
                "100",
                "--paper",
                "297x210",
            ],
        )?;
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

    // 3. Tightened sensed-vs-truth checks (endpoint <= 1500 µm, angle < 1.0°,
    //    recall/precision >= 0.90, residual <= 1000 µm, calibration known).
    ctx.run_step("check.sensed_vs_truth", |ctx| {
        check_synthetic_sensed(
            ctx,
            "sensed.json",
            "truth.json",
            PAPER_W_UM,
            PAPER_H_UM,
            "synthetic skew+noise",
        )?;
        Ok(())
    });

    // 4. Import sensed -> binary plan.scarpa; export-json run twice must be
    //    byte-identical; every entity proposed with sensed provenance.
    ctx.run_step("loop.import_sensed", |ctx| {
        ctx.run_cli_ok(Tool::Loop, &["import-sensed", "sensed.json", "plan.scarpa"])?;
        let sensed = parse_sensed_file(&ctx.path("sensed.json"))?;
        let plan = export_plan_json(ctx, "plan.scarpa", "plan.json")?;
        check_import_matches_sensed(&plan, &sensed)?;
        read_scarpa_checked(ctx, "plan.scarpa")?;
        plan_entity_count = plan.entities.len();
        plan_name = plan.name.clone();
        ensure(
            plan_entity_count > 0,
            "import-sensed produced a plan with zero entities",
        )?;
        ensure(
            plan.entities.iter().all(|e| e.state == "proposed"),
            "import-sensed produced a non-proposed entity",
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
        ctx.note(format!(
            "skew+noise proposed report: entities={} intersections={} derived={}",
            rep.entities.total, rep.intersections_count, rep.register.derived
        ));
        Ok(())
    });

    // 6. Proposed render: PROPOSED ghost + register honesty.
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

    // 7. Proposed render byte-determinism.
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

    // 8. Accept --all -> confirmed.scarpa (byte-identical re-run), export-json
    //    determinism, only state changes, report confirmed.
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

    // 9. Confirmed render: issued styling (no PROPOSED ghost expectation, but
    //    register/title block still present).
    ctx.run_step("loop.render_confirmed", |ctx| {
        ctx.run_cli_ok(Tool::Loop, &["render", "confirmed.scarpa", "after.svg"])?;
        let confirmed = parse_plan_checked(ctx, "confirmed.json")?;
        let svg = ctx.read_text("after.svg")?;
        check_svg(
            &svg,
            &SvgExpectations {
                plan_name: &confirmed.name,
                proposed_geometry: false,
            },
        )
    });

    // 10. Confirmed render byte-determinism.
    ctx.run_step("loop.render_confirmed_deterministic", |ctx| {
        ctx.run_cli_ok(Tool::Loop, &["render", "confirmed.scarpa", "after.rerun.svg"])?;
        let a = ctx.read_bytes("after.svg")?;
        let b = ctx.read_bytes("after.rerun.svg")?;
        ensure(
            a == b,
            format!(
                "confirmed render is not byte-deterministic: after.svg {} bytes vs re-run {} bytes",
                a.len(),
                b.len()
            ),
        )?;
        let _ = fs::remove_file(ctx.path("after.rerun.svg"));
        Ok(())
    });
}
