//! Scenario 3 — `kernel_invariants`:
//! constructed plans through the CLI exercise the exact2d kernel's intersection
//! classification (proper crossing, endpoint touch, parallel disjoint,
//! collinear overlap, X pattern), intersection recomputation after `move`
//! (removing and creating a proper intersection), entity-state preservation,
//! byte-identical `.scarpa` output on re-run, and the required register keys.
//!
//! All geometry stays inside the declared A3 paper bounds (0..420000 ×
//! 0..297000 µm): the Blood CLI refuses out-of-paper lines. Authored plan files
//! are binary `.scarpa`; JSON is only read from `export-json` debug exports.

use super::{
    check_intersection_kinds, check_register_for_plan, ensure, expect_intersections,
    export_plan_json, parse_plan_checked, read_scarpa_checked, report_of, run_plan_verb,
    ExpectIntersection, ScenarioCtx, Tool,
};
use crate::geom::PointUm;
use crate::model::{
    check_accept_only, check_add_line, check_import_matches_sensed, check_shift, parse_sensed_str,
    validate_sensed_doc,
};
use crate::report::{parse_report, validate_report_consistency, PlanReport};
use crate::runner::check_typed_failure;
use serde_json::{json, Value};

const LENGTH_TOL_UM: f64 = 0.01;

// Base horizontal line (bottom-left room wall), length 100000 µm.
const BASE_A: (i64, i64) = (20_000, 100_000);
const BASE_B: (i64, i64) = (120_000, 100_000);
// Vertical line crossing BASE properly at (70000, 100000); length 100000 µm.
const V_A: (i64, i64) = (70_000, 50_000);
const V_B: (i64, i64) = (70_000, 150_000);
// Vertical line whose endpoint touches BASE endpoint (120000, 100000); length 50000 µm.
const T_A: (i64, i64) = (120_000, 100_000);
const T_B: (i64, i64) = (120_000, 150_000);
// Short horizontal line parallel to BASE at y=120000, disjoint from everything; length 20000 µm.
const P_A: (i64, i64) = (20_000, 120_000);
const P_B: (i64, i64) = (40_000, 120_000);
// Collinear line overlapping the left part of BASE (x 20000..60000); length 40000 µm.
const O_A: (i64, i64) = (20_000, 100_000);
const O_B: (i64, i64) = (60_000, 100_000);
// Move deltas staying inside the paper: V x 70000 -> 10000 (no crossing) -> 100000 (crossing).
const V_MOVE_LEFT_DX: i64 = -60_000;
const V_MOVE_RIGHT_DX: i64 = 90_000;
// X pattern diagonals crossing properly at (100000, 100000).
const X_A: ((i64, i64), (i64, i64)) = ((50_000, 50_000), (150_000, 150_000));
const X_B: ((i64, i64), (i64, i64)) = ((50_000, 150_000), (150_000, 50_000));

fn pt(p: (i64, i64)) -> PointUm {
    PointUm::new(p.0 as f64, p.1 as f64)
}

fn ints(p: (i64, i64)) -> (String, String) {
    (p.0.to_string(), p.1.to_string())
}

fn json_name_for(scarpa: &str) -> String {
    match scarpa.strip_suffix(".scarpa") {
        Some(stem) => format!("{}.json", stem),
        None => format!("{}.json", scarpa),
    }
}

fn rerun_name_for(scarpa: &str) -> String {
    match scarpa.strip_suffix(".scarpa") {
        Some(stem) => format!("{}.rerun.scarpa", stem),
        None => format!("{}.rerun.scarpa", scarpa),
    }
}

/// Build a contract `scarpa.sensed/1` document with line entities on layer "0".
/// Coordinates are integer micrometres; residual 0, confidence 1 (declared
/// harness fixture). Sensed coordinate fields are JSON integers per contract.
fn sensed_doc(lines: &[((i64, i64), (i64, i64))]) -> String {
    let entities: Vec<Value> = lines
        .iter()
        .enumerate()
        .map(|(i, (a, b))| {
            json!({
                "sensed_id": format!("k{}", i + 1),
                "kind": "line",
                "layer": "0",
                "a_um": [a.0, a.1],
                "b_um": [b.0, b.1],
                "residual_um": 0.0,
                "confidence": 1.0
            })
        })
        .collect();
    let doc = json!({
        "schema": "scarpa.sensed/1",
        "source": { "kind": "synthetic", "name": "kernel-invariants", "sha256": "" },
        "paper": {
            "width_um": 420000,
            "height_um": 297000,
            "calibration": "known",
            "note": "harness-declared A3 paper for kernel invariants"
        },
        "entities": entities
    });
    serde_json::to_string_pretty(&doc).expect("serialize kernel sensed fixture")
}

fn ensure_length(rep: &PlanReport, id: &str, expected: f64, label: &str) -> Result<(), String> {
    let got = rep
        .length_of(id)
        .ok_or_else(|| format!("report lacks `length_um {}` ({})", id, label))?;
    ensure(
        (got - expected).abs() <= LENGTH_TOL_UM,
        format!(
            "length_um {} ({}) = {:.3}, expected {:.3} ± {:.2} µm",
            id, label, got, expected, LENGTH_TOL_UM
        ),
    )
}

/// DERIVED must equal the numeric values printed (lengths + areas +
/// intersections; `validate_report_consistency` enforces the exact rule) and
/// cover at least one value per confirmed line. Moving a line can legitimately
/// lower DERIVED when it removes an intersection, so this is not a monotonic
/// gate across moves.
fn check_derived(
    rep: &PlanReport,
    last: &mut i64,
    line_count: i64,
    what: &str,
) -> Result<(), String> {
    let d = rep.register.derived;
    let printed =
        rep.lengths.len() as i64 + rep.areas.len() as i64 + rep.intersections.len() as i64;
    ensure(
        d == printed && d >= line_count,
        format!(
            "{}: register DERIVED {} != printed numeric values {} (lengths {} + areas {} + intersections {}) or below {} lines",
            what,
            d,
            printed,
            rep.lengths.len(),
            rep.areas.len(),
            rep.intersections.len(),
            line_count
        ),
    )?;
    *last = d;
    Ok(())
}

/// Run `add-line PREV.scarpa LAYER X1 Y1 X2 Y2 OUT.scarpa` with a byte-identical
/// re-run, export debug JSON for the new plan, validate the new confirmed
/// entity, and return its id.
fn add_line(
    ctx: &mut ScenarioCtx,
    prev_scarpa: &str,
    out_scarpa: &str,
    layer: &str,
    a: (i64, i64),
    b: (i64, i64),
) -> Result<String, String> {
    let prev = parse_plan_checked(ctx, &json_name_for(prev_scarpa))?;
    let (ax, ay) = ints(a);
    let (bx, by) = ints(b);
    let rerun = rerun_name_for(out_scarpa);
    run_plan_verb(
        ctx,
        &[
            "add-line",
            prev_scarpa,
            layer,
            &ax,
            &ay,
            &bx,
            &by,
            out_scarpa,
        ],
        out_scarpa,
        &rerun,
    )?;
    let plan = export_plan_json(ctx, out_scarpa, &json_name_for(out_scarpa))?;
    read_scarpa_checked(ctx, out_scarpa)?;
    check_add_line(&prev, &plan, layer, pt(a), pt(b))
}

pub fn run(ctx: &mut ScenarioCtx) {
    let mut base_id = String::new();
    let mut v_id = String::new();
    let mut t_id = String::new();
    let mut p_id = String::new();
    let mut o_id = String::new();
    let mut last_derived: i64 = 0;

    // 1. Base plan: one confirmed horizontal line via import+accept on binary
    //    `.scarpa` plans; both verbs are checked for byte-identical re-runs.
    ctx.run_step("setup.base_line", |ctx| {
        let text = sensed_doc(&[(BASE_A, BASE_B)]);
        ctx.write_text("k0.sensed.json", &text)?;
        let sensed = parse_sensed_str(&text)?;
        validate_sensed_doc(&sensed)?;
        run_plan_verb(
            ctx,
            &["import-sensed", "k0.sensed.json", "k0.plan.scarpa"],
            "k0.plan.scarpa",
            "k0.plan.rerun.scarpa",
        )?;
        let p0 = export_plan_json(ctx, "k0.plan.scarpa", "k0.plan.json")?;
        read_scarpa_checked(ctx, "k0.plan.scarpa")?;
        check_import_matches_sensed(&p0, &sensed)?;
        ensure(
            p0.entities.len() == 1 && p0.entities[0].state == "proposed",
            "base sensed import should produce exactly 1 proposed line",
        )?;
        run_plan_verb(
            ctx,
            &["accept", "k0.plan.scarpa", "--all", "k1.plan.scarpa"],
            "k1.plan.scarpa",
            "k1.plan.rerun.scarpa",
        )?;
        let p1 = export_plan_json(ctx, "k1.plan.scarpa", "k1.plan.json")?;
        read_scarpa_checked(ctx, "k1.plan.scarpa")?;
        check_accept_only(&p0, &p1)?;
        ensure(
            p1.entities.len() == 1 && p1.entities[0].state == "confirmed",
            "base plan should have exactly 1 confirmed line",
        )?;
        base_id = p1.entities[0].id.clone();
        let rep = report_of(ctx, "k1.plan.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &p1)?;
        check_register_for_plan(&rep, 0)?;
        ensure(
            rep.intersections_count == 0,
            format!(
                "single line should have 0 intersections, got {}",
                rep.intersections_count
            ),
        )?;
        check_derived(&rep, &mut last_derived, 1, "base line")?;
        ctx.note(format!(
            "kernel base: id={} derived={}",
            base_id, last_derived
        ));
        Ok(())
    });

    // 2. Proper crossing: vertical line crosses base at (70000,100000).
    ctx.run_step("kernel.crossing_proper", |ctx| {
        v_id = add_line(ctx, "k1.plan.scarpa", "k2.plan.scarpa", "0", V_A, V_B)?;
        let plan = parse_plan_checked(ctx, "k2.plan.json")?;
        let rep = report_of(ctx, "k2.plan.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 0)?;
        ensure(
            rep.entities.total == 2
                && rep.entities.confirmed == 2
                && rep.entities.proposed == 0
                && rep.entities.lines == 2,
            format!(
                "expected 2 confirmed lines, report total={} confirmed={} proposed={} lines={}",
                rep.entities.total,
                rep.entities.confirmed,
                rep.entities.proposed,
                rep.entities.lines
            ),
        )?;
        expect_intersections(
            &rep,
            &[ExpectIntersection {
                a: &base_id,
                b: &v_id,
                kind: "proper",
                at: Some((70_000.0, 100_000.0)),
            }],
        )?;
        check_intersection_kinds(&rep, 1, 0, 0)?;
        ensure_length(&rep, &base_id, 100_000.0, "base")?;
        ensure_length(&rep, &v_id, 100_000.0, "crossing line")?;
        check_derived(&rep, &mut last_derived, 2, "crossing")?;
        ctx.note(format!(
            "kernel crossing: {} x {} proper at (70000,100000)",
            base_id, v_id
        ));
        Ok(())
    });

    // 3. Endpoint touch: line from base endpoint (120000,100000) upward.
    ctx.run_step("kernel.endpoint_touch", |ctx| {
        t_id = add_line(ctx, "k2.plan.scarpa", "k3.plan.scarpa", "0", T_A, T_B)?;
        let plan = parse_plan_checked(ctx, "k3.plan.json")?;
        let rep = report_of(ctx, "k3.plan.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 0)?;
        expect_intersections(
            &rep,
            &[
                ExpectIntersection {
                    a: &base_id,
                    b: &v_id,
                    kind: "proper",
                    at: Some((70_000.0, 100_000.0)),
                },
                ExpectIntersection {
                    a: &base_id,
                    b: &t_id,
                    kind: "endpoint",
                    at: Some((120_000.0, 100_000.0)),
                },
            ],
        )?;
        check_intersection_kinds(&rep, 1, 1, 0)?;
        ensure_length(&rep, &t_id, 50_000.0, "endpoint-touch line")?;
        check_derived(&rep, &mut last_derived, 3, "endpoint touch")?;
        ctx.note(format!(
            "kernel endpoint touch: {} endpoint at (120000,100000), total intersections 2",
            t_id
        ));
        Ok(())
    });

    // 4. Parallel disjoint: short horizontal line at y=120000 adds no intersection.
    ctx.run_step("kernel.parallel_disjoint", |ctx| {
        p_id = add_line(ctx, "k3.plan.scarpa", "k4.plan.scarpa", "0", P_A, P_B)?;
        let plan = parse_plan_checked(ctx, "k4.plan.json")?;
        let rep = report_of(ctx, "k4.plan.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 0)?;
        expect_intersections(
            &rep,
            &[
                ExpectIntersection {
                    a: &base_id,
                    b: &v_id,
                    kind: "proper",
                    at: Some((70_000.0, 100_000.0)),
                },
                ExpectIntersection {
                    a: &base_id,
                    b: &t_id,
                    kind: "endpoint",
                    at: Some((120_000.0, 100_000.0)),
                },
            ],
        )?;
        ensure(
            rep.intersections_involving(&p_id).is_empty(),
            format!("parallel disjoint line {} appears in intersections", p_id),
        )?;
        check_intersection_kinds(&rep, 1, 1, 0)?;
        ensure_length(&rep, &p_id, 20_000.0, "parallel line")?;
        check_derived(&rep, &mut last_derived, 4, "parallel disjoint")?;
        ctx.note(format!(
            "kernel parallel: {} disjoint, intersections still 2",
            p_id
        ));
        Ok(())
    });

    // 5. Collinear overlap: (20000,100000)-(60000,100000) overlaps base.
    ctx.run_step("kernel.collinear_overlap", |ctx| {
        o_id = add_line(ctx, "k4.plan.scarpa", "k5.plan.scarpa", "0", O_A, O_B)?;
        let plan = parse_plan_checked(ctx, "k5.plan.json")?;
        let rep = report_of(ctx, "k5.plan.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 0)?;
        expect_intersections(
            &rep,
            &[
                ExpectIntersection {
                    a: &base_id,
                    b: &v_id,
                    kind: "proper",
                    at: Some((70_000.0, 100_000.0)),
                },
                ExpectIntersection {
                    a: &base_id,
                    b: &t_id,
                    kind: "endpoint",
                    at: Some((120_000.0, 100_000.0)),
                },
                ExpectIntersection {
                    a: &base_id,
                    b: &o_id,
                    kind: "overlap",
                    at: None,
                },
            ],
        )?;
        check_intersection_kinds(&rep, 1, 1, 1)?;
        ensure_length(&rep, &o_id, 40_000.0, "overlapping line")?;
        check_derived(&rep, &mut last_derived, 5, "collinear overlap")?;
        ctx.note(format!(
            "kernel overlap: {} collinear overlap with {}, intersections 3 (proper=1 endpoint=1 overlap=1)",
            o_id, base_id
        ));
        Ok(())
    });

    // 6. X pattern in a fresh plan: two diagonals cross properly at (100000,100000).
    ctx.run_step("kernel.x_pattern", |ctx| {
        let text = sensed_doc(&[X_A, X_B]);
        ctx.write_text("kx0.sensed.json", &text)?;
        let sensed = parse_sensed_str(&text)?;
        validate_sensed_doc(&sensed)?;
        run_plan_verb(
            ctx,
            &["import-sensed", "kx0.sensed.json", "kx0.plan.scarpa"],
            "kx0.plan.scarpa",
            "kx0.plan.rerun.scarpa",
        )?;
        let p0 = export_plan_json(ctx, "kx0.plan.scarpa", "kx0.plan.json")?;
        check_import_matches_sensed(&p0, &sensed)?;
        run_plan_verb(
            ctx,
            &["accept", "kx0.plan.scarpa", "--all", "kx1.plan.scarpa"],
            "kx1.plan.scarpa",
            "kx1.plan.rerun.scarpa",
        )?;
        let plan = export_plan_json(ctx, "kx1.plan.scarpa", "kx1.plan.json")?;
        check_accept_only(&p0, &plan)?;
        read_scarpa_checked(ctx, "kx1.plan.scarpa")?;
        let ids: Vec<String> = plan.entities.iter().map(|e| e.id.clone()).collect();
        ensure(
            ids.len() == 2,
            format!("X pattern plan should have 2 entities, got {}", ids.len()),
        )?;
        let (a_id, b_id) = (ids[0].clone(), ids[1].clone());
        let rep = report_of(ctx, "kx1.plan.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &plan)?;
        check_register_for_plan(&rep, 0)?;
        expect_intersections(
            &rep,
            &[ExpectIntersection {
                a: &a_id,
                b: &b_id,
                kind: "proper",
                at: Some((100_000.0, 100_000.0)),
            }],
        )?;
        check_intersection_kinds(&rep, 1, 0, 0)?;
        let diag = 2.0_f64.sqrt() * 100_000.0;
        ensure_length(&rep, &a_id, diag, "X diagonal A")?;
        ensure_length(&rep, &b_id, diag, "X diagonal B")?;
        ensure(
            rep.register.derived >= 2,
            format!(
                "X pattern DERIVED {} < 2 line lengths",
                rep.register.derived
            ),
        )?;
        ctx.note(format!(
            "kernel X pattern: {} x {} proper at (100000,100000), diagonal length {:.3}",
            a_id, b_id, diag
        ));
        Ok(())
    });

    // 7. Move V off the base line (x 70000 -> 10000): proper intersection removed (3 -> 2).
    ctx.run_step("kernel.move_removes_intersection", |ctx| {
        let before = parse_plan_checked(ctx, "k5.plan.json")?;
        ensure(
            before.entity(&v_id).is_some(),
            format!("plan k5 has no entity {} to move", v_id),
        )?;
        let dx = V_MOVE_LEFT_DX.to_string();
        run_plan_verb(
            ctx,
            &["move", "k5.plan.scarpa", &v_id, &dx, "0", "k6.plan.scarpa"],
            "k6.plan.scarpa",
            "k6.plan.rerun.scarpa",
        )?;
        let after = export_plan_json(ctx, "k6.plan.scarpa", "k6.plan.json")?;
        read_scarpa_checked(ctx, "k6.plan.scarpa")?;
        check_shift(&before, &after, &v_id, V_MOVE_LEFT_DX as f64, 0.0)?;
        ensure(
            after.entities.len() == 5 && after.entities.iter().all(|e| e.state == "confirmed"),
            "move changed entity count or states",
        )?;
        let rep = report_of(ctx, "k6.plan.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &after)?;
        check_register_for_plan(&rep, 0)?;
        expect_intersections(
            &rep,
            &[
                ExpectIntersection {
                    a: &base_id,
                    b: &t_id,
                    kind: "endpoint",
                    at: Some((120_000.0, 100_000.0)),
                },
                ExpectIntersection {
                    a: &base_id,
                    b: &o_id,
                    kind: "overlap",
                    at: None,
                },
            ],
        )?;
        check_intersection_kinds(&rep, 0, 1, 1)?;
        ensure(
            rep.intersections_involving(&v_id).is_empty(),
            format!("moved line {} still intersects something", v_id),
        )?;
        ensure_length(&rep, &v_id, 100_000.0, "moved line length preserved")?;
        check_derived(&rep, &mut last_derived, 5, "move removes intersection")?;
        ctx.note(format!(
            "kernel move {} by ({},0): intersections 3 -> {} (proper 1 -> 0)",
            v_id, V_MOVE_LEFT_DX, rep.intersections_count
        ));
        Ok(())
    });

    // 8. Move V back across the base (x 10000 -> 100000): proper intersection is
    //    created at the new coordinates (2 -> 3, proper at (100000,100000)).
    ctx.run_step("kernel.move_creates_intersection", |ctx| {
        let before = parse_plan_checked(ctx, "k6.plan.json")?;
        let dx = V_MOVE_RIGHT_DX.to_string();
        run_plan_verb(
            ctx,
            &["move", "k6.plan.scarpa", &v_id, &dx, "0", "k7.plan.scarpa"],
            "k7.plan.scarpa",
            "k7.plan.rerun.scarpa",
        )?;
        let after = export_plan_json(ctx, "k7.plan.scarpa", "k7.plan.json")?;
        read_scarpa_checked(ctx, "k7.plan.scarpa")?;
        check_shift(&before, &after, &v_id, V_MOVE_RIGHT_DX as f64, 0.0)?;
        ensure(
            after.entities.len() == 5 && after.entities.iter().all(|e| e.state == "confirmed"),
            "second move changed entity count or states",
        )?;
        let rep = report_of(ctx, "k7.plan.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &after)?;
        check_register_for_plan(&rep, 0)?;
        expect_intersections(
            &rep,
            &[
                ExpectIntersection {
                    a: &base_id,
                    b: &v_id,
                    kind: "proper",
                    at: Some((100_000.0, 100_000.0)),
                },
                ExpectIntersection {
                    a: &base_id,
                    b: &t_id,
                    kind: "endpoint",
                    at: Some((120_000.0, 100_000.0)),
                },
                ExpectIntersection {
                    a: &base_id,
                    b: &o_id,
                    kind: "overlap",
                    at: None,
                },
            ],
        )?;
        check_intersection_kinds(&rep, 1, 1, 1)?;
        ensure_length(&rep, &v_id, 100_000.0, "moved line length preserved")?;
        check_derived(&rep, &mut last_derived, 5, "move creates intersection")?;
        ctx.note(format!(
            "kernel move {} by (+{},0): intersections 2 -> {} (proper 0 -> 1 at (100000,100000))",
            v_id, V_MOVE_RIGHT_DX, rep.intersections_count
        ));
        Ok(())
    });

    // 9. Register line keys and report line structure.
    ctx.run_step("kernel.register_required_keys", |ctx| {
        let plan = parse_plan_checked(ctx, "k7.plan.json")?;
        let out = ctx.run_cli_ok(Tool::Loop, &["report", "k7.plan.scarpa"])?;
        let parsed = parse_report(&out.stdout)?;
        validate_report_consistency(&parsed)?;
        crate::report::check_report_matches_plan(&parsed, &plan)?;
        check_register_for_plan(&parsed, 0)?;
        let lines: Vec<&str> = out
            .stdout
            .lines()
            .map(|l| l.trim_end_matches('\r'))
            .filter(|l| !l.trim().is_empty())
            .collect();
        for prefix in ["plan ", "paper ", "entities ", "layer ", "register "] {
            ensure(
                lines.iter().any(|l| l.starts_with(prefix)),
                format!("report output lacks a `{}` line", prefix.trim()),
            )?;
        }
        let reg = &parsed.register;
        ensure(
            reg.raw.starts_with("register "),
            format!("register line does not start with `register `: {}", reg.raw),
        )?;
        for needle in [
            "FACTS 0",
            "DERIVED ",
            "ESTIMATES 0",
            "PROPOSED 0",
            "not claimed:",
        ] {
            ensure(
                reg.raw.contains(needle),
                format!(
                    "register line lacks required token `{}`: {}",
                    needle, reg.raw
                ),
            )?;
        }
        ensure(
            reg.raw.contains(&format!("DERIVED {}", reg.derived)),
            format!(
                "register raw line lacks `DERIVED {}`: {}",
                reg.derived, reg.raw
            ),
        )?;
        ensure(
            reg.facts == 0 && reg.estimates == 0 && reg.proposed == 0,
            format!(
                "register counts must be FACTS 0 / ESTIMATES 0 / PROPOSED 0, got {} / {} / {}: {}",
                reg.facts, reg.estimates, reg.proposed, reg.raw
            ),
        )?;
        ensure(
            reg.derived >= last_derived && reg.derived >= 5,
            format!(
                "register DERIVED {} regressed below previous {} or below 5 lines",
                reg.derived, last_derived
            ),
        )?;
        ensure(
            !reg.not_claimed.is_empty(),
            format!("register `not claimed` list is empty: {}", reg.raw),
        )?;
        ctx.note(format!("kernel register: {}", reg.raw));
        Ok(())
    });

    // 10. Unknown entity id on move is a typed failure, exit 1, no output.
    ctx.run_step("kernel.unknown_id_rejected", |ctx| {
        let out = ctx.run_cli(
            Tool::Loop,
            &[
                "move",
                "k7.plan.scarpa",
                "e999",
                "0",
                "0",
                "bad-unknown-id.scarpa",
            ],
        )?;
        check_typed_failure(
            &out,
            "scarpa-loop",
            "k7.plan.scarpa",
            &ctx.path("bad-unknown-id.scarpa"),
        )?;
        Ok(())
    });
}
