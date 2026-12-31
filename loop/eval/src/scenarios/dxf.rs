//! Scenario 2 — `dxf_vector_loop`:
//! harness-written ASCII DXF fixture → `scarpa-sense dxf` → exact sensed
//! entities → Blood import/accept/report on binary `.scarpa` plans (exact
//! lengths, areas, intersections, monotonic DERIVED) → `add-line` → optional
//! `trim` → deterministic render → typed bad-input rejection (sensed JSON,
//! JSON plan paths, garbage, corrupted `.scarpa`).
//!
//! Plan files are always `.scarpa` (SCMB v1, plan schema 10). `scarpa.plan/1`
//! JSON exists only as `export-json` debug output and is never fed to a verb.

use super::{
    check_intersection_kinds, check_register_for_plan, ensure, expect_intersections,
    export_plan_json, flip_byte_copy, parse_plan_checked, read_scarpa_checked, report_of,
    require_file, run_plan_verb, ExpectIntersection, ScenarioCtx, Tool,
};
use crate::geom::PointUm;
use crate::model::{
    check_accept_only, check_add_line, check_import_matches_sensed, parse_sensed_file,
    validate_sensed_doc, PlanDoc, SensedDoc, SensedEntity,
};
use crate::report::PlanReport;
use crate::runner::{check_typed_failure, check_typed_failure_reason, one_line_preview};
use crate::svg::{check_svg, SvgExpectations};
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::fs;

/// Exact vector geometry tolerance (µm): DXF values are decimal mm → µm.
const EXACT_TOL_UM: f64 = 1e-6;
/// Report prints 3 decimals for lengths/coordinates and areas.
const REPORT_TOL_LENGTH_UM: f64 = 0.01;
const REPORT_TOL_AREA_UM2: f64 = 0.05;

const RAIL_A: (f64, f64) = (10_000.0, 10_000.0);
const RAIL_B: (f64, f64) = (110_000.0, 10_000.0);
const RISER_A: (f64, f64) = (60_000.0, 0.0);
const RISER_B: (f64, f64) = (60_000.0, 100_000.0);
const EDGE_A: (f64, f64) = (110_000.0, 10_000.0);
const EDGE_B: (f64, f64) = (110_000.0, 40_000.0);
const RECT_POINTS: [(f64, f64); 4] = [
    (150_000.0, 20_000.0),
    (210_000.0, 20_000.0),
    (210_000.0, 70_000.0),
    (150_000.0, 70_000.0),
];
const ARC_CENTER: (f64, f64) = (150_000.0, 120_000.0);
const ARC_RADIUS_UM: f64 = 30_000.0;
const ARC_SWEEP_MDEG: f64 = 90_000.0;
const CIRCLE_CENTER: (f64, f64) = (250_000.0, 60_000.0);
const CIRCLE_RADIUS_UM: f64 = 15_000.0;
const TEXT_POSITION: (f64, f64) = (150_000.0, 100_000.0);
const TEXT_HEIGHT_UM: f64 = 3_500.0;

const RAIL_LENGTH_UM: f64 = 100_000.0;
const RISER_LENGTH_UM: f64 = 100_000.0;
const EDGE_LENGTH_UM: f64 = 30_000.0;
const RECT_LENGTH_UM: f64 = 220_000.0;
const RECT_AREA_UM2: f64 = 3_000_000_000.0;
const ADDED_LINE_LENGTH_UM: f64 = 100_000.0;
const TRIMMED_RAIL_LENGTH_UM: f64 = 50_000.0;

/// New line added by `add-line`: (10,50)-(110,50) mm, crosses riser at (60,50).
const ADDED_LINE_A: (f64, f64) = (10_000.0, 50_000.0);
const ADDED_LINE_B: (f64, f64) = (110_000.0, 50_000.0);

/// Exact deterministic stderr warning for the fixture with one INSERT.
const SKIPPED_WARNING: &str = "scarpa-sense: skipped 1 unsupported entities (INSERT=1)";
/// Full-turn ARC fixture becomes a circle at the same center/radius on ARCS.
const FULLTURN_RADIUS_UM: f64 = 30_000.0;

fn fullturn_circumference_um() -> f64 {
    2.0 * PI * FULLTURN_RADIUS_UM
}

fn fullturn_area_um2() -> f64 {
    PI * FULLTURN_RADIUS_UM * FULLTURN_RADIUS_UM
}

fn pt(p: (f64, f64)) -> PointUm {
    PointUm::new(p.0, p.1)
}

fn arc_length_um() -> f64 {
    PI * ARC_RADIUS_UM * ARC_SWEEP_MDEG / 180_000.0
}

fn circle_area_um2() -> f64 {
    PI * CIRCLE_RADIUS_UM * CIRCLE_RADIUS_UM
}

fn circle_circumference_um() -> f64 {
    2.0 * PI * CIRCLE_RADIUS_UM
}

struct FixtureIds {
    rail: String,
    riser: String,
    edge: String,
    rect: String,
    arc: String,
    circle: String,
    text: String,
}

fn find_line_id(plan: &PlanDoc, a: PointUm, b: PointUm, label: &str) -> Result<String, String> {
    for e in &plan.entities {
        if e.kind != "line" {
            continue;
        }
        if let Some(seg) = e.line_seg() {
            if seg.endpoints_match(a, b, EXACT_TOL_UM) && e.layer == "WALLS" {
                return Ok(e.id.clone());
            }
        }
    }
    Err(format!(
        "plan has no WALLS line matching {} ({:.0},{:.0})-({:.0},{:.0})",
        label, a.x, a.y, b.x, b.y
    ))
}

fn find_unique_kind(plan: &PlanDoc, kind: &str) -> Result<String, String> {
    let hits: Vec<&str> = plan
        .entities
        .iter()
        .filter(|e| e.kind == kind)
        .map(|e| e.id.as_str())
        .collect();
    match hits.as_slice() {
        [id] => Ok((*id).to_string()),
        _ => Err(format!(
            "expected exactly one `{}` entity in plan, found {} ({:?})",
            kind,
            hits.len(),
            hits
        )),
    }
}

fn fixture_ids(plan: &PlanDoc) -> Result<FixtureIds, String> {
    Ok(FixtureIds {
        rail: find_line_id(plan, pt(RAIL_A), pt(RAIL_B), "rail")?,
        riser: find_line_id(plan, pt(RISER_A), pt(RISER_B), "riser")?,
        edge: find_line_id(plan, pt(EDGE_A), pt(EDGE_B), "edge")?,
        rect: find_unique_kind(plan, "polyline")?,
        arc: find_unique_kind(plan, "arc")?,
        circle: find_unique_kind(plan, "circle")?,
        text: find_unique_kind(plan, "text")?,
    })
}

fn check_sensed_fixture(sensed: &SensedDoc) -> Result<(), String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for e in &sensed.entities {
        *counts.entry(e.kind.as_str()).or_insert(0) += 1;
    }
    let expected_counts = [
        ("line", 3usize),
        ("polyline", 1),
        ("arc", 1),
        ("circle", 1),
        ("text", 1),
    ];
    if sensed.entities.len() != 7 {
        return Err(format!(
            "expected exactly 7 sensed entities, got {} ({:?})",
            sensed.entities.len(),
            counts
        ));
    }
    for (kind, n) in expected_counts {
        let got = counts.get(kind).copied().unwrap_or(0);
        if got != n {
            return Err(format!("expected {} `{}` entities, got {}", n, kind, got));
        }
    }
    // Vector input: residual 0, confidence 1, layers preserved.
    for e in &sensed.entities {
        if e.residual_um.abs() > 1e-9 {
            return Err(format!(
                "vector entity {} ({}) has residual_um {}, expected 0",
                e.sensed_id, e.kind, e.residual_um
            ));
        }
        if (e.confidence - 1.0).abs() > 1e-9 {
            return Err(format!(
                "vector entity {} ({}) has confidence {}, expected 1",
                e.sensed_id, e.kind, e.confidence
            ));
        }
    }
    let mut used = vec![false; sensed.entities.len()];
    let mut claim = |idx: usize| -> Result<(), String> {
        if used[idx] {
            return Err(format!(
                "sensed entity {} matched more than one expected fixture entity",
                sensed.entities[idx].sensed_id
            ));
        }
        used[idx] = true;
        Ok(())
    };

    // 3 LINEs on WALLS, either orientation.
    for (a, b, label) in [
        (RAIL_A, RAIL_B, "rail"),
        (RISER_A, RISER_B, "riser"),
        (EDGE_A, EDGE_B, "edge"),
    ] {
        let mut found = None;
        for (i, e) in sensed.entities.iter().enumerate() {
            if e.kind != "line" || e.layer != "WALLS" {
                continue;
            }
            if let Some(seg) = e.line_seg() {
                if seg.endpoints_match(pt(a), pt(b), EXACT_TOL_UM) {
                    found = Some(i);
                    break;
                }
            }
        }
        let idx = found.ok_or_else(|| {
            format!(
                "sensed LINE {} ({:.0},{:.0})-({:.0},{:.0}) µm missing or layer != WALLS",
                label, a.0, a.1, b.0, b.1
            )
        })?;
        claim(idx)?;
    }

    // LWPOLYLINE closed, points in order.
    let rect = sensed
        .entities
        .iter()
        .enumerate()
        .find(|(_, e)| e.kind == "polyline")
        .map(|(i, e)| (i, e))
        .ok_or_else(|| "sensed polyline missing".to_string())?;
    {
        let (idx, e) = rect;
        if e.layer != "WALLS" {
            return Err(format!("polyline layer `{}` != WALLS", e.layer));
        }
        if e.closed != Some(true) {
            return Err(format!(
                "closed LWPOLYLINE became closed={:?}, expected true",
                e.closed
            ));
        }
        if e.points_um.len() != 4 {
            return Err(format!(
                "polyline has {} points, expected 4",
                e.points_um.len()
            ));
        }
        for (i, (want, got)) in RECT_POINTS.iter().zip(e.points_um.iter()).enumerate() {
            if !got.close(&pt(*want), EXACT_TOL_UM) {
                return Err(format!(
                    "polyline point[{}] = ({:.3}, {:.3}) µm, expected ({:.0}, {:.0})",
                    i, got.x, got.y, want.0, want.1
                ));
            }
        }
        claim(idx)?;
    }

    // ARC on ARCS.
    let arc = find_entity(sensed, "arc")?;
    if arc.0.layer != "ARCS"
        || !arc
            .0
            .center_um
            .map(|p| p.close(&pt(ARC_CENTER), EXACT_TOL_UM))
            .unwrap_or(false)
        || (arc.0.radius_um.unwrap_or(0.0) - ARC_RADIUS_UM).abs() > EXACT_TOL_UM
        || arc.0.start_mdeg.unwrap_or(0.0).abs() > EXACT_TOL_UM
        || (arc.0.sweep_mdeg.unwrap_or(0.0) - ARC_SWEEP_MDEG).abs() > EXACT_TOL_UM
    {
        return Err(format!(
            "sensed ARC mismatch: layer={} center={:?} radius={:?} start={:?} sweep={:?}",
            arc.0.layer,
            arc.0.center_um,
            arc.0.radius_um,
            arc.0.start_mdeg,
            arc.0.sweep_mdeg
        ));
    }
    claim(arc.1)?;

    // CIRCLE on COLUMNS.
    let circle = find_entity(sensed, "circle")?;
    if circle.0.layer != "COLUMNS"
        || !circle
            .0
            .center_um
            .map(|p| p.close(&pt(CIRCLE_CENTER), EXACT_TOL_UM))
            .unwrap_or(false)
        || (circle.0.radius_um.unwrap_or(0.0) - CIRCLE_RADIUS_UM).abs() > EXACT_TOL_UM
    {
        return Err(format!(
            "sensed CIRCLE mismatch: layer={} center={:?} radius={:?}",
            circle.0.layer, circle.0.center_um, circle.0.radius_um
        ));
    }
    claim(circle.1)?;

    // TEXT on TEXT.
    let text = find_entity(sensed, "text")?;
    if text.0.layer != "TEXT"
        || !text
            .0
            .position_um
            .map(|p| p.close(&pt(TEXT_POSITION), EXACT_TOL_UM))
            .unwrap_or(false)
        || (text.0.height_um.unwrap_or(0.0) - TEXT_HEIGHT_UM).abs() > EXACT_TOL_UM
        || text.0.rotation_mdeg.unwrap_or(0.0).abs() > EXACT_TOL_UM
        || text.0.text.as_deref() != Some("KITCHEN")
    {
        return Err(format!(
            "sensed TEXT mismatch: layer={} position={:?} height={:?} rotation={:?} text={:?}",
            text.0.layer,
            text.0.position_um,
            text.0.height_um,
            text.0.rotation_mdeg,
            text.0.text
        ));
    }
    claim(text.1)?;

    if let Some(i) = used.iter().position(|u| !*u) {
        return Err(format!(
            "unexpected sensed entity {} ({} on layer {})",
            sensed.entities[i].sensed_id, sensed.entities[i].kind, sensed.entities[i].layer
        ));
    }
    Ok(())
}

/// Validate the sensed output of the full-turn ARC fixture: exactly one
/// `circle` on ARCS at center (150,120) mm, r=30 mm, residual 0, confidence 1,
/// no `arc` entity (a full-turn arc must be emitted as a circle).
fn check_full_turn_sensed(sensed: &SensedDoc) -> Result<(), String> {
    if sensed.entities.len() != 1 {
        return Err(format!(
            "full-turn ARC fixture should sense exactly 1 entity (a circle), got {}",
            sensed.entities.len()
        ));
    }
    let e = &sensed.entities[0];
    if e.kind != "circle" {
        return Err(format!(
            "full-turn ARC should be emitted as a `circle`, got kind `{}` (sweep_mdeg={:?})",
            e.kind, e.sweep_mdeg
        ));
    }
    if e.layer != "ARCS" {
        return Err(format!("full-turn ARC circle layer `{}` != ARCS", e.layer));
    }
    if !e
        .center_um
        .map(|p| p.close(&pt(ARC_CENTER), EXACT_TOL_UM))
        .unwrap_or(false)
        || (e.radius_um.unwrap_or(0.0) - FULLTURN_RADIUS_UM).abs() > EXACT_TOL_UM
    {
        return Err(format!(
            "full-turn ARC circle geometry mismatch: center={:?} radius={:?}, expected ({:.0},{:.0}) r={:.0}",
            e.center_um, e.radius_um, ARC_CENTER.0, ARC_CENTER.1, FULLTURN_RADIUS_UM
        ));
    }
    if e.residual_um.abs() > 1e-9 || (e.confidence - 1.0).abs() > 1e-9 {
        return Err(format!(
            "full-turn ARC circle vector metadata wrong: residual={} confidence={}",
            e.residual_um, e.confidence
        ));
    }
    Ok(())
}

fn find_entity<'a>(sensed: &'a SensedDoc, kind: &str) -> Result<(&'a SensedEntity, usize), String> {
    let mut hits = sensed
        .entities
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind == kind);
    let (idx, entity) = hits
        .next()
        .ok_or_else(|| format!("sensed {} missing", kind))?;
    if hits.next().is_some() {
        return Err(format!("sensed has more than one {} entity", kind));
    }
    Ok((entity, idx))
}

fn ensure_length(rep: &PlanReport, id: &str, expected: f64, label: &str) -> Result<(), String> {
    let got = rep
        .length_of(id)
        .ok_or_else(|| format!("report lacks `length_um {}` ({})", id, label))?;
    ensure(
        (got - expected).abs() <= REPORT_TOL_LENGTH_UM,
        format!(
            "length_um {} ({}) = {:.3}, expected {:.3} ± {:.2} µm",
            id, label, got, expected, REPORT_TOL_LENGTH_UM
        ),
    )
}

fn ensure_area(rep: &PlanReport, id: &str, expected: f64, label: &str) -> Result<(), String> {
    let got = rep
        .area_of(id)
        .ok_or_else(|| format!("report lacks `area_um2 {}` ({})", id, label))?;
    ensure(
        (got - expected).abs() <= REPORT_TOL_AREA_UM2,
        format!(
            "area_um2 {} ({}) = {:.3}, expected {:.3} ± {:.2} µm²",
            id, label, got, expected, REPORT_TOL_AREA_UM2
        ),
    )
}

pub fn run(ctx: &mut ScenarioCtx) {
    let mut derived_before: i64 = 0;
    let mut new_line_id = String::new();

    // 1. Write the DXF fixture from the harness.
    ctx.run_step("fixture.write_dxf", |ctx| {
        let fixture = crate::dxfgen::fixture_dxf();
        ctx.write_text("fixture.dxf", &fixture)?;
        require_file(ctx, "fixture.dxf")?;
        ensure(
            fixture.ends_with("0\nEOF\n"),
            "DXF fixture does not end with EOF",
        )?;
        Ok(())
    });

    // 2. Sense DXF -> scarpa.sensed/1 (JSON interchange stays JSON).
    ctx.run_step("sense.dxf", |ctx| {
        ctx.run_cli_ok(Tool::Sense, &["dxf", "fixture.dxf", "dxf.sensed.json"])?;
        require_file(ctx, "dxf.sensed.json")?;
        Ok(())
    });

    // 3. Exact sensed entity counts/values.
    ctx.run_step("check.sensed_entities", |ctx| {
        let sensed = parse_sensed_file(&ctx.path("dxf.sensed.json"))?;
        validate_sensed_doc(&sensed)?;
        ensure(
            sensed.source_kind == "dxf",
            format!(
                "sensed.source.kind `{}` != `dxf` for `scarpa-sense dxf`",
                sensed.source_kind
            ),
        )?;
        check_sensed_fixture(&sensed)?;
        ctx.note(
            "dxf sensed: entities=7 lines=3 polylines=1 arcs=1 circles=1 texts=1 residual_um=0 confidence=1",
        );
        Ok(())
    });

    // 3b. Skipped unsupported DXF entity: INSERT is dropped from geometry
    //     with exit 0 and a deterministic stderr warning; output is
    //     byte-identical on re-run and the supported LINE survives.
    ctx.run_step("sense.dxf_skipped_warning", |ctx| {
        ctx.write_text("skipped.dxf", &crate::dxfgen::fixture_dxf_with_insert())?;
        let out = ctx.run_cli_ok(
            Tool::Sense,
            &["dxf", "skipped.dxf", "skipped.sensed.json"],
        )?;
        let warning = out.stderr.replace("\r\n", "\n");
        ensure(
            warning.trim() == SKIPPED_WARNING,
            format!(
                "expected exact stderr warning `{}` for INSERT fixture, got {:?}",
                SKIPPED_WARNING, out.stderr
            ),
        )?;
        require_file(ctx, "skipped.sensed.json")?;
        let rerun = ctx.run_cli_ok(
            Tool::Sense,
            &["dxf", "skipped.dxf", "skipped.rerun.sensed.json"],
        )?;
        let warning_rerun = rerun.stderr.replace("\r\n", "\n");
        ensure(
            warning_rerun == warning,
            format!(
                "skipped-DXF stderr warning is not deterministic: {:?} vs {:?}",
                out.stderr, rerun.stderr
            ),
        )?;
        let first = ctx.read_bytes("skipped.sensed.json")?;
        let second = ctx.read_bytes("skipped.rerun.sensed.json")?;
        ensure(
            first == second,
            format!(
                "skipped-DXF sensed JSON is not byte-identical on re-run: {} vs {} bytes",
                first.len(),
                second.len()
            ),
        )?;
        let _ = fs::remove_file(ctx.path("skipped.rerun.sensed.json"));
        let sensed = parse_sensed_file(&ctx.path("skipped.sensed.json"))?;
        validate_sensed_doc(&sensed)?;
        ensure(
            sensed.source_kind == "dxf",
            format!(
                "skipped-DXF sensed source.kind `{}` != dxf",
                sensed.source_kind
            ),
        )?;
        ensure(
            sensed.entities.len() == 1,
            format!(
                "skipped-DXF fixture should sense exactly 1 supported LINE (INSERT skipped), got {} entities",
                sensed.entities.len()
            ),
        )?;
        let e = &sensed.entities[0];
        ensure(
            e.kind == "line"
                && e.layer == "WALLS"
                && e.line_seg()
                    .map(|seg| seg.endpoints_match(pt(RAIL_A), pt(RAIL_B), EXACT_TOL_UM))
                    .unwrap_or(false)
                && e.residual_um.abs() <= 1e-9
                && (e.confidence - 1.0).abs() <= 1e-9,
            format!(
                "skipped-DXF fixture LINE mismatch: kind={} layer={} geom={:?}",
                e.kind, e.layer, e.line_seg()
            ),
        )?;
        ctx.note(format!(
            "dxf skipped: INSERT dropped (exit 0), stderr `{}` deterministic; 1 LINE sensed",
            SKIPPED_WARNING
        ));
        Ok(())
    });

    // 4. Import sensed -> binary plan.scarpa (all proposed). Re-running the
    //    verb must produce byte-identical .scarpa; export-json is checked for
    //    byte determinism inside export_plan_json.
    ctx.run_step("loop.import_sensed", |ctx| {
        run_plan_verb(
            ctx,
            &["import-sensed", "dxf.sensed.json", "plan.scarpa"],
            "plan.scarpa",
            "plan.rerun.scarpa",
        )?;
        let sensed = parse_sensed_file(&ctx.path("dxf.sensed.json"))?;
        let plan = export_plan_json(ctx, "plan.scarpa", "plan.json")?;
        read_scarpa_checked(ctx, "plan.scarpa")?;
        check_import_matches_sensed(&plan, &sensed)?;
        ensure(
            plan.entities.len() == 7,
            format!("expected 7 imported entities, got {}", plan.entities.len()),
        )?;
        Ok(())
    });

    // 5. Accept --all -> all confirmed, only state changes; byte-identical
    //    .scarpa on re-run.
    ctx.run_step("loop.accept_all", |ctx| {
        run_plan_verb(
            ctx,
            &["accept", "plan.scarpa", "--all", "confirmed.scarpa"],
            "confirmed.scarpa",
            "confirmed.rerun.scarpa",
        )?;
        let before = parse_plan_checked(ctx, "plan.json")?;
        let after = export_plan_json(ctx, "confirmed.scarpa", "confirmed.json")?;
        read_scarpa_checked(ctx, "confirmed.scarpa")?;
        check_accept_only(&before, &after)?;
        ensure(
            after.entities.len() == 7 && after.entities.iter().all(|e| e.state == "confirmed"),
            "accept --all did not confirm all 7 entities",
        )?;
        Ok(())
    });

    // 6. Report: exact counts, lengths, areas, intersections, DERIVED baseline.
    ctx.run_step("loop.report", |ctx| {
        let confirmed = parse_plan_checked(ctx, "confirmed.json")?;
        let rep = report_of(ctx, "confirmed.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &confirmed)?;
        check_register_for_plan(&rep, 0)?;
        let e = &rep.entities;
        ensure(
            e.total == 7
                && e.confirmed == 7
                && e.proposed == 0
                && e.lines == 3
                && e.polylines == 1
                && e.arcs == 1
                && e.circles == 1
                && e.texts == 1,
            format!(
                "report entity counts mismatch: total={} confirmed={} proposed={} lines={} polylines={} arcs={} circles={} texts={}",
                e.total, e.confirmed, e.proposed, e.lines, e.polylines, e.arcs, e.circles, e.texts
            ),
        )?;
        let ids = fixture_ids(&confirmed)?;
        ensure_length(&rep, &ids.rail, RAIL_LENGTH_UM, "rail line")?;
        ensure_length(&rep, &ids.riser, RISER_LENGTH_UM, "riser line")?;
        ensure_length(&rep, &ids.edge, EDGE_LENGTH_UM, "edge line")?;
        ensure_length(&rep, &ids.rect, RECT_LENGTH_UM, "closed rectangle perimeter")?;
        ensure_length(&rep, &ids.arc, arc_length_um(), "90° arc length")?;
        ensure_area(&rep, &ids.rect, RECT_AREA_UM2, "closed rectangle area")?;
        ensure_area(&rep, &ids.circle, circle_area_um2(), "circle area")?;
        ensure(
            rep.length_of(&ids.text).is_none() && rep.area_of(&ids.text).is_none(),
            format!("text entity {} must not report length_um/area_um2", ids.text),
        )?;
        // Circle circumference must be reported as length_um (2*pi*r) and count
        // in DERIVED (gap-audit P2).
        let circ = rep.length_of(&ids.circle).ok_or_else(|| {
            format!(
                "report lacks `length_um {}` for circle circumference 2*pi*r = {:.3}",
                ids.circle,
                circle_circumference_um()
            )
        })?;
        ensure(
            (circ - circle_circumference_um()).abs() <= REPORT_TOL_LENGTH_UM,
            format!(
                "circle length_um = {:.3}, expected circumference 2*pi*r = {:.3} ± {:.2}",
                circ,
                circle_circumference_um(),
                REPORT_TOL_LENGTH_UM
            ),
        )?;
        expect_intersections(
            &rep,
            &[
                ExpectIntersection {
                    a: &ids.rail,
                    b: &ids.riser,
                    kind: "proper",
                    at: Some((60_000.0, 10_000.0)),
                },
                ExpectIntersection {
                    a: &ids.rail,
                    b: &ids.edge,
                    kind: "endpoint",
                    at: Some((110_000.0, 10_000.0)),
                },
            ],
        )?;
        check_intersection_kinds(&rep, 1, 1, 0)?;
        ensure(
            rep.register.derived >= 8,
            format!(
                "report DERIVED {} < 8 computed values (3 line lengths + polyline length + arc length + circle circumference + polyline area + circle area)",
                rep.register.derived
            ),
        )?;
        derived_before = rep.register.derived;
        ctx.note(format!(
            "dxf report: entities=7 intersections=2 (proper=1 endpoint=1) derived={} (incl. circle circumference {:.3} µm)",
            derived_before,
            circ
        ));
        Ok(())
    });

    // 7. add-line: new confirmed entity, prior entities untouched, .scarpa
    //    output byte-identical on re-run.
    ctx.run_step("loop.add_line", |ctx| {
        let before = parse_plan_checked(ctx, "confirmed.json")?;
        run_plan_verb(
            ctx,
            &[
                "add-line",
                "confirmed.scarpa",
                "WALLS",
                "10000",
                "50000",
                "110000",
                "50000",
                "added.scarpa",
            ],
            "added.scarpa",
            "added.rerun.scarpa",
        )?;
        let after = export_plan_json(ctx, "added.scarpa", "added.json")?;
        read_scarpa_checked(ctx, "added.scarpa")?;
        ensure(
            after.entities.len() == 8,
            format!(
                "expected 8 entities after add-line, got {}",
                after.entities.len()
            ),
        )?;
        new_line_id = check_add_line(
            &before,
            &after,
            "WALLS",
            pt(ADDED_LINE_A),
            pt(ADDED_LINE_B),
        )?;
        ctx.note(format!("dxf add-line: new confirmed entity {}", new_line_id));
        Ok(())
    });

    // 8. Report after add-line: counts, new length, intersections, DERIVED rises.
    ctx.run_step("loop.report_added", |ctx| {
        let added = parse_plan_checked(ctx, "added.json")?;
        let rep = report_of(ctx, "added.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &added)?;
        check_register_for_plan(&rep, 0)?;
        let e = &rep.entities;
        ensure(
            e.total == 8
                && e.confirmed == 8
                && e.proposed == 0
                && e.lines == 4
                && e.polylines == 1
                && e.arcs == 1
                && e.circles == 1
                && e.texts == 1,
            format!(
                "report after add-line counts mismatch: total={} confirmed={} proposed={} lines={} polylines={} arcs={} circles={} texts={}",
                e.total, e.confirmed, e.proposed, e.lines, e.polylines, e.arcs, e.circles, e.texts
            ),
        )?;
        ensure_length(&rep, &new_line_id, ADDED_LINE_LENGTH_UM, "added line")?;
        ensure(
            rep.register.derived > derived_before,
            format!(
                "DERIVED is not monotonic after add-line: before={} after={}",
                derived_before, rep.register.derived
            ),
        )?;
        let ids = fixture_ids(&added)?;
        expect_intersections(
            &rep,
            &[
                ExpectIntersection {
                    a: &ids.rail,
                    b: &ids.riser,
                    kind: "proper",
                    at: Some((60_000.0, 10_000.0)),
                },
                ExpectIntersection {
                    a: &ids.rail,
                    b: &ids.edge,
                    kind: "endpoint",
                    at: Some((110_000.0, 10_000.0)),
                },
                ExpectIntersection {
                    a: &new_line_id,
                    b: &ids.riser,
                    kind: "proper",
                    at: Some((60_000.0, 50_000.0)),
                },
            ],
        )?;
        check_intersection_kinds(&rep, 2, 1, 0)?;
        ctx.note(format!(
            "dxf report added: entities=8 lines=4 intersections=3 (proper=2 endpoint=1) derived={} (was {})",
            rep.register.derived, derived_before
        ));
        Ok(())
    });

    // 9. trim (v0.1 optional): verify if supported (incl. byte-identical
    //    .scarpa re-run), otherwise skip cleanly.
    ctx.run_step("loop.trim_optional", |ctx| {
        let before = parse_plan_checked(ctx, "added.json")?;
        let ids = fixture_ids(&before)?;
        let out = ctx.run_cli(
            Tool::Loop,
            &[
                "trim",
                "added.scarpa",
                &ids.rail,
                &ids.riser,
                "10000",
                "10000",
                "trimmed.scarpa",
            ],
        )?;
        if out.code == Some(0) {
            require_file(ctx, "trimmed.scarpa")?;
            // Re-run the same trim verb -> byte-identical .scarpa.
            let rerun = ctx.run_cli(
                Tool::Loop,
                &[
                    "trim",
                    "added.scarpa",
                    &ids.rail,
                    &ids.riser,
                    "10000",
                    "10000",
                    "trimmed.rerun.scarpa",
                ],
            )?;
            if !rerun.ok() {
                return Err(format!(
                    "re-running trim failed ({}); stderr: {}; stdout: {}",
                    rerun.exit_description(),
                    one_line_preview(&rerun.stderr),
                    one_line_preview(&rerun.stdout)
                ));
            }
            let first = read_scarpa_checked(ctx, "trimmed.scarpa")?;
            let second = read_scarpa_checked(ctx, "trimmed.rerun.scarpa")?;
            ensure(
                first == second,
                format!(
                    "re-running trim is not byte-identical: trimmed.scarpa {} bytes vs trimmed.rerun.scarpa {} bytes",
                    first.len(),
                    second.len()
                ),
            )?;
            let _ = fs::remove_file(ctx.path("trimmed.rerun.scarpa"));
            let after = export_plan_json(ctx, "trimmed.scarpa", "trimmed.json")?;
            ensure(
                after.entities.len() == 8,
                format!("trim changed entity count to {}", after.entities.len()),
            )?;
            for b in &before.entities {
                let a = after
                    .entity(&b.id)
                    .ok_or_else(|| format!("trim removed entity {}", b.id))?;
                if b.id == ids.rail {
                    ensure(
                        a.state == b.state && a.layer == b.layer && a.sensed_id == b.sensed_id,
                        "trim changed rail state/layer metadata",
                    )?;
                } else {
                    ensure(
                        a == b,
                        format!("trim changed non-target entity {}", b.id),
                    )?;
                }
            }
            let target = after
                .entity(&ids.rail)
                .ok_or_else(|| "trim removed target rail".to_string())?;
            let seg = target
                .line_seg()
                .ok_or_else(|| "trimmed rail has no endpoints".to_string())?;
            ensure(
                seg.endpoints_match(
                    PointUm::new(10_000.0, 10_000.0),
                    PointUm::new(60_000.0, 10_000.0),
                    EXACT_TOL_UM,
                ),
                format!(
                    "trim kept wrong side: rail is ({:.3},{:.3})->({:.3},{:.3}), expected (10000,10000)->(60000,10000)",
                    seg.a.x, seg.a.y, seg.b.x, seg.b.y
                ),
            )?;
            let rep = report_of(ctx, "trimmed.scarpa")?;
            crate::report::check_report_matches_plan(&rep, &after)?;
            check_register_for_plan(&rep, 0)?;
            ensure_length(&rep, &ids.rail, TRIMMED_RAIL_LENGTH_UM, "trimmed rail")?;
            expect_intersections(
                &rep,
                &[
                    ExpectIntersection {
                        a: &ids.rail,
                        b: &ids.riser,
                        kind: "endpoint",
                        at: Some((60_000.0, 10_000.0)),
                    },
                    ExpectIntersection {
                        a: &new_line_id,
                        b: &ids.riser,
                        kind: "proper",
                        at: Some((60_000.0, 50_000.0)),
                    },
                ],
            )?;
            check_intersection_kinds(&rep, 1, 1, 0)?;
            ctx.note(
                "dxf trim: supported; rail trimmed to (10000,10000)-(60000,10000) length 50000; re-run byte-identical",
            );
            Ok(())
        } else {
            let text = format!("{} {}", out.stdout, out.stderr).to_lowercase();
            let unsupported_markers = [
                "unknown",
                "usage",
                "unimplemented",
                "not implemented",
                "unsupported",
                "not supported",
                "not available",
                "not yet",
                "optional",
                "v0.1",
            ];
            if out.code == Some(2) || unsupported_markers.iter().any(|m| text.contains(m)) {
                ensure(
                    !ctx.path("trimmed.scarpa").exists(),
                    "unsupported trim left an output .scarpa file behind",
                )?;
                ensure(
                    !ctx.path("trimmed.rerun.scarpa").exists(),
                    "unsupported trim left a re-run output file behind",
                )?;
                ctx.note(format!(
                    "dxf trim: optional v0.1 verb not supported ({}); skipped",
                    out.exit_description()
                ));
                Ok(())
            } else {
                Err(format!(
                    "`scarpa-loop trim ...` failed unexpectedly ({}); stderr: {}; stdout: {}",
                    out.exit_description(),
                    one_line_preview(&out.stderr),
                    one_line_preview(&out.stdout)
                ))
            }
        }
    });

    // 10. Render confirmed+added plan: honesty markers.
    ctx.run_step("loop.render", |ctx| {
        ctx.run_cli_ok(Tool::Loop, &["render", "added.scarpa", "plan.svg"])?;
        let added = parse_plan_checked(ctx, "added.json")?;
        let svg = ctx.read_text("plan.svg")?;
        check_svg(
            &svg,
            &SvgExpectations {
                plan_name: &added.name,
                proposed_geometry: false,
            },
        )
    });

    // 11. Render byte determinism.
    ctx.run_step("loop.render_deterministic", |ctx| {
        ctx.run_cli_ok(Tool::Loop, &["render", "added.scarpa", "plan.rerun.svg"])?;
        let a = ctx.read_bytes("plan.svg")?;
        let b = ctx.read_bytes("plan.rerun.svg")?;
        ensure(
            a == b,
            format!(
                "render is not byte-deterministic: plan.svg {} bytes vs re-run {} bytes",
                a.len(),
                b.len()
            ),
        )?;
        let _ = fs::remove_file(ctx.path("plan.rerun.svg"));
        Ok(())
    });

    // 12. Full-turn DXF ARC (start == end) is sensed as a circle, imported,
    //     accepted and reported with circle circumference + area.
    ctx.run_step("sense.full_turn_arc", |ctx| {
        ctx.write_text(
            "fullturn.dxf",
            &crate::dxfgen::fixture_full_turn_arc_dxf(),
        )?;
        let out = ctx.run_cli_ok(
            Tool::Sense,
            &["dxf", "fullturn.dxf", "fullturn.sensed.json"],
        )?;
        ensure(
            out.stderr.trim().is_empty(),
            format!(
                "supported full-turn ARC fixture should not emit stderr warning, got {:?}",
                out.stderr
            ),
        )?;
        require_file(ctx, "fullturn.sensed.json")?;
        let sensed = parse_sensed_file(&ctx.path("fullturn.sensed.json"))?;
        validate_sensed_doc(&sensed)?;
        ensure(
            sensed.source_kind == "dxf",
            format!("full-turn ARC source.kind `{}` != dxf", sensed.source_kind),
        )?;
        check_full_turn_sensed(&sensed)?;
        ctx.note(
            "dxf full-turn ARC: sensed as circle (layer ARCS, center 150,120 mm, r=30 mm, residual 0, confidence 1)",
        );
        Ok(())
    });

    // 13. Full-turn ARC circle through import/accept/report on binary .scarpa.
    ctx.run_step("loop.full_turn_arc", |ctx| {
        run_plan_verb(
            ctx,
            &[
                "import-sensed",
                "fullturn.sensed.json",
                "fullturn.plan.scarpa",
            ],
            "fullturn.plan.scarpa",
            "fullturn.plan.rerun.scarpa",
        )?;
        let sensed = parse_sensed_file(&ctx.path("fullturn.sensed.json"))?;
        let plan = export_plan_json(ctx, "fullturn.plan.scarpa", "fullturn.plan.json")?;
        read_scarpa_checked(ctx, "fullturn.plan.scarpa")?;
        check_import_matches_sensed(&plan, &sensed)?;
        ensure(
            plan.entities.len() == 1
                && plan.entities[0].kind == "circle"
                && plan.entities[0].state == "proposed",
            format!(
                "full-turn ARC import should produce 1 proposed circle, got {:?}",
                plan.entities
                    .iter()
                    .map(|e| (e.id.as_str(), e.kind.as_str(), e.state.as_str()))
                    .collect::<Vec<_>>()
            ),
        )?;
        run_plan_verb(
            ctx,
            &[
                "accept",
                "fullturn.plan.scarpa",
                "--all",
                "fullturn.confirmed.scarpa",
            ],
            "fullturn.confirmed.scarpa",
            "fullturn.confirmed.rerun.scarpa",
        )?;
        let confirmed = export_plan_json(
            ctx,
            "fullturn.confirmed.scarpa",
            "fullturn.confirmed.json",
        )?;
        read_scarpa_checked(ctx, "fullturn.confirmed.scarpa")?;
        check_accept_only(&plan, &confirmed)?;
        ensure(
            confirmed.entities.len() == 1
                && confirmed.entities[0].kind == "circle"
                && confirmed.entities[0].state == "confirmed",
            "full-turn ARC accept did not confirm the single circle entity",
        )?;
        let id = confirmed.entities[0].id.clone();
        let rep = report_of(ctx, "fullturn.confirmed.scarpa")?;
        crate::report::check_report_matches_plan(&rep, &confirmed)?;
        check_register_for_plan(&rep, 0)?;
        let e = &rep.entities;
        ensure(
            e.total == 1
                && e.confirmed == 1
                && e.proposed == 0
                && e.circles == 1
                && e.arcs == 0,
            format!(
                "full-turn ARC report counts mismatch: total={} confirmed={} proposed={} circles={} arcs={}",
                e.total, e.confirmed, e.proposed, e.circles, e.arcs
            ),
        )?;
        ensure_length(
            &rep,
            &id,
            fullturn_circumference_um(),
            "full-turn ARC as circle circumference",
        )?;
        ensure_area(
            &rep,
            &id,
            fullturn_area_um2(),
            "full-turn ARC as circle area",
        )?;
        ensure(
            rep.register.derived >= 2,
            format!(
                "full-turn ARC circle DERIVED {} < 2 (circumference + area)",
                rep.register.derived
            ),
        )?;
        ctx.note(format!(
            "dxf full-turn ARC loop: {} circle length={:.3} area={:.3} derived={}",
            id,
            fullturn_circumference_um(),
            fullturn_area_um2(),
            rep.register.derived
        ));
        Ok(())
    });

    // 14. Bad input rejection: typed exit 1, no output file, stderr diagnostic;
    //     missing arguments exit 2. Covers malformed/missing sensed JSON,
    //     unknown id, JSON plan paths refused by report/render/accept,
    //     garbage file, and a corrupted .scarpa (byte flipped in a copy).
    ctx.run_step("loop.bad_input_rejection", |ctx| {
        // (a) Malformed sensed JSON.
        ctx.write_text(
            "malformed.json",
            "{ \"schema\": \"scarpa.sensed/1\", \"entities\": [ ",
        )?;
        let out = ctx.run_cli(
            Tool::Loop,
            &[
                "import-sensed",
                "malformed.json",
                "bad-malformed.scarpa",
            ],
        )?;
        check_typed_failure(
            &out,
            "scarpa-loop",
            "malformed.json",
            &ctx.path("bad-malformed.scarpa"),
        )?;

        // (b) Missing sensed input.
        let out = ctx.run_cli(
            Tool::Loop,
            &[
                "import-sensed",
                "does-not-exist.json",
                "bad-missing.scarpa",
            ],
        )?;
        check_typed_failure(
            &out,
            "scarpa-loop",
            "does-not-exist.json",
            &ctx.path("bad-missing.scarpa"),
        )?;

        // (c) Unknown entity id on move.
        let out = ctx.run_cli(
            Tool::Loop,
            &[
                "move",
                "confirmed.scarpa",
                "e999",
                "0",
                "0",
                "bad-unknown-id.scarpa",
            ],
        )?;
        check_typed_failure(
            &out,
            "scarpa-loop",
            "confirmed.scarpa",
            &ctx.path("bad-unknown-id.scarpa"),
        )?;

        // (d) Missing arguments are usage errors (exit 2).
        let out = ctx.run_cli(Tool::Loop, &["import-sensed"])?;
        ensure(
            out.code == Some(2),
            format!(
                "usage error (`scarpa-loop import-sensed` with missing args) should exit 2, got {}; stderr: {}; stdout: {}",
                out.exit_description(),
                one_line_preview(&out.stderr),
                one_line_preview(&out.stdout)
            ),
        )?;

        // (e) JSON plan paths are refused typed by report/render/accept:
        //     `confirmed.json` is a valid scarpa.plan/1 debug export, not a
        //     plan input. Exit 1, typed stderr, no output file.
        let out = ctx.run_cli(Tool::Loop, &["report", "confirmed.json"])?;
        check_typed_failure_reason(
            &out,
            "scarpa-loop",
            "confirmed.json",
            &ctx.path("bad-json-report.out"),
            "not a plan file",
        )?;
        let out = ctx.run_cli(
            Tool::Loop,
            &["render", "confirmed.json", "bad-json-render.svg"],
        )?;
        check_typed_failure_reason(
            &out,
            "scarpa-loop",
            "confirmed.json",
            &ctx.path("bad-json-render.svg"),
            "not a plan file",
        )?;
        let out = ctx.run_cli(
            Tool::Loop,
            &["accept", "confirmed.json", "--all", "bad-json-accept.scarpa"],
        )?;
        check_typed_failure_reason(
            &out,
            "scarpa-loop",
            "confirmed.json",
            &ctx.path("bad-json-accept.scarpa"),
            "not a plan file",
        )?;

        // (f) Garbage file (not SCMB, not JSON) is refused typed, no output.
        ctx.write_bytes(
            "garbage.scarpa",
            b"this is not a scarpa plan file\n\x00\x01garbage bytes",
        )?;
        let out = ctx.run_cli(Tool::Loop, &["report", "garbage.scarpa"])?;
        check_typed_failure_reason(
            &out,
            "scarpa-loop",
            "garbage.scarpa",
            &ctx.path("bad-garbage-report.out"),
            "not a plan file",
        )?;
        let out = ctx.run_cli(
            Tool::Loop,
            &["accept", "garbage.scarpa", "--all", "bad-garbage-accept.scarpa"],
        )?;
        check_typed_failure_reason(
            &out,
            "scarpa-loop",
            "garbage.scarpa",
            &ctx.path("bad-garbage-accept.scarpa"),
            "not a plan file",
        )?;

        // (g) Corrupted .scarpa: flip one byte in the middle of a copy of
        //     confirmed.scarpa; accept and report must refuse typed (exit 1)
        //     and produce no output file.
        let original = read_scarpa_checked(ctx, "confirmed.scarpa")?;
        ensure(
            original.len() >= 32,
            format!("confirmed.scarpa too short to corrupt ({} bytes)", original.len()),
        )?;
        let corrupted = flip_byte_copy(&original, original.len() / 2);
        ensure(
            corrupted != original && corrupted.len() == original.len(),
            "corruption helper did not flip exactly one byte",
        )?;
        ctx.write_bytes("corrupted.scarpa", &corrupted)?;
        let out = ctx.run_cli(
            Tool::Loop,
            &["accept", "corrupted.scarpa", "--all", "bad-corrupted.scarpa"],
        )?;
        check_typed_failure(
            &out,
            "scarpa-loop",
            "corrupted.scarpa",
            &ctx.path("bad-corrupted.scarpa"),
        )?;
        let out = ctx.run_cli(Tool::Loop, &["report", "corrupted.scarpa"])?;
        check_typed_failure(
            &out,
            "scarpa-loop",
            "corrupted.scarpa",
            &ctx.path("bad-corrupted-report.out"),
        )?;

        ctx.note(
            "dxf bad-input: malformed/missing sensed JSON, unknown id (exit 1 typed, no output); missing args (exit 2); JSON plan refused by report/render/accept (not a plan file, no output); garbage refused; corrupted .scarpa refused (exit 1, no output)",
        );
        Ok(())
    });
}
