//! Integration tests for the ASCII DXF reader (`scarpa-sense dxf` core).

use scarpa_sense::dxf::{parse_dxf, parse_dxf_with_report, DxfOptions, DxfUnits};
use scarpa_sense::schema::{Calibration, EntityKind, SourceKind};
use scarpa_sense::SenseError;
use serde_json::{json, Value};

fn dxf_bytes(entities: &str) -> Vec<u8> {
    format!("0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n").into_bytes()
}

fn parse(entities: &str) -> scarpa_sense::schema::SensedDrawing {
    parse_dxf(&dxf_bytes(entities), "plan.dxf", &DxfOptions::default()).unwrap()
}

const ALL_ENTITIES: &str = "\
0
LINE
8
WALLS
10
0
20
0
11
100
21
50
0
LWPOLYLINE
8
0
90
4
70
1
10
0
20
0
10
10
20
0
10
10
20
10
10
0
20
10
0
ARC
8
DOORS
10
50
20
50
40
20
50
350
51
20
0
CIRCLE
8
FURNITURE
10
50
20
50
40
20
0
TEXT
8
NOTES
10
10
20
12
40
3.5
50
15
1
KITCHEN
0
MTEXT
8
NOTES
10
1
20
2
40
5
50
0
3
Hello 
3
World
1
!
";

#[test]
fn parses_all_supported_entities_with_layers() {
    let d = parse(ALL_ENTITIES);
    assert_eq!(d.schema, "scarpa.sensed/1");
    assert_eq!(d.source.kind, SourceKind::Dxf);
    assert_eq!(d.source.name, "plan.dxf");
    assert_eq!(d.source.sha256.len(), 64);
    assert_eq!(d.paper.width_um, 420_000);
    assert_eq!(d.paper.height_um, 297_000);
    assert_eq!(d.paper.calibration, Calibration::Known);
    assert!(d.paper.note.contains("drawing units declared mm"), "{}", d.paper.note);
    assert!(d.paper.note.contains("assumed"), "{}", d.paper.note);
    assert_eq!(d.entities.len(), 6);

    let ids: Vec<&str> = d.entities.iter().map(|e| e.sensed_id.as_str()).collect();
    assert_eq!(ids, ["s1", "s2", "s3", "s4", "s5", "s6"]);

    let line = &d.entities[0];
    assert_eq!(line.kind, EntityKind::Line);
    assert_eq!(line.layer, "WALLS");
    assert_eq!(line.a_um, Some([0, 0]));
    assert_eq!(line.b_um, Some([100_000, 50_000]));
    assert_eq!(line.residual_um, 0.0);
    assert_eq!(line.confidence, 1.0);
    assert_eq!(line.center_um, None);

    let pl = &d.entities[1];
    assert_eq!(pl.kind, EntityKind::Polyline);
    assert_eq!(pl.layer, "0");
    assert_eq!(pl.closed, Some(true));
    assert_eq!(pl.points_um.as_ref().unwrap().len(), 4);
    assert_eq!(pl.points_um.as_ref().unwrap()[2], [10_000, 10_000]);

    let arc = &d.entities[2];
    assert_eq!(arc.kind, EntityKind::Arc);
    assert_eq!(arc.layer, "DOORS");
    assert_eq!(arc.center_um, Some([50_000, 50_000]));
    assert_eq!(arc.radius_um, Some(20_000));
    // 350° → 20° wraps through 360°: sweep = 30°.
    assert_eq!(arc.start_mdeg, Some(350_000));
    assert_eq!(arc.sweep_mdeg, Some(30_000));

    let circle = &d.entities[3];
    assert_eq!(circle.kind, EntityKind::Circle);
    assert_eq!(circle.layer, "FURNITURE");
    assert_eq!(circle.center_um, Some([50_000, 50_000]));
    assert_eq!(circle.radius_um, Some(20_000));

    let text = &d.entities[4];
    assert_eq!(text.kind, EntityKind::Text);
    assert_eq!(text.layer, "NOTES");
    assert_eq!(text.position_um, Some([10_000, 12_000]));
    assert_eq!(text.height_um, Some(3_500));
    assert_eq!(text.rotation_mdeg, Some(15_000));
    assert_eq!(text.text.as_deref(), Some("KITCHEN"));

    let mtext = &d.entities[5];
    assert_eq!(mtext.kind, EntityKind::Text);
    assert_eq!(mtext.text.as_deref(), Some("Hello World!"));
    assert_eq!(mtext.height_um, Some(5_000));
    assert_eq!(mtext.rotation_mdeg, Some(0));

    // Wire JSON: common keys present on every entity, kind-specific keys only where relevant.
    let v: Value = serde_json::from_str(&d.to_json().unwrap()).unwrap();
    assert_eq!(v["schema"], json!("scarpa.sensed/1"));
    for ent in v["entities"].as_array().unwrap() {
        for key in ["sensed_id", "kind", "layer", "residual_um", "confidence"] {
            assert!(ent.get(key).is_some(), "missing common key {key} in {ent}");
        }
    }
    let line = &v["entities"][0];
    assert!(line.get("a_um").is_some() && line.get("b_um").is_some());
    assert!(line.get("points_um").is_none() && line.get("center_um").is_none());
    assert!(v["entities"][1].get("bulges_mdeg").is_none());
    assert!(v["entities"][2].get("start_mdeg").is_some());
    assert!(v["entities"][2].get("points_um").is_none());
    assert!(v["entities"][3].get("sweep_mdeg").is_none());
    assert!(v["entities"][4].get("text").is_some());
    assert!(v["entities"][4].get("radius_um").is_none());
}

#[test]
fn arc_sweeps_are_positive_ccw() {
    let cases = [
        ("0", "90", 0, 90_000),
        ("350", "20", 350_000, 30_000),
        ("-90", "0", 270_000, 90_000),
        ("45", "46", 45_000, 1_000),
        ("270", "90", 270_000, 180_000),
    ];
    for (start, end, want_start, want_sweep) in cases {
        let d = parse(&format!(
            "0\nARC\n10\n0\n20\n0\n40\n10\n50\n{start}\n51\n{end}\n"
        ));
        let arc = &d.entities[0];
        assert_eq!(arc.start_mdeg, Some(want_start), "start {start} end {end}");
        assert_eq!(arc.sweep_mdeg, Some(want_sweep), "start {start} end {end}");
        assert!(arc.sweep_mdeg.unwrap() > 0);
    }
}

#[test]
fn full_turn_arc_emits_circle_never_an_arc() {
    for (start, end) in [("0", "0"), ("45", "45"), ("450", "90"), ("360", "0"), ("180", "-180")] {
        let d = parse(&format!(
            "0\nARC\n8\nDOORS\n10\n10\n20\n20\n40\n15\n50\n{start}\n51\n{end}\n"
        ));
        assert_eq!(d.entities.len(), 1, "start {start} end {end}");
        let e = &d.entities[0];
        assert_eq!(e.kind, EntityKind::Circle, "start {start} end {end}");
        assert_eq!(e.layer, "DOORS");
        assert_eq!(e.center_um, Some([10_000, 20_000]));
        assert_eq!(e.radius_um, Some(15_000));
        assert_eq!(e.start_mdeg, None, "start {start} end {end}");
        assert_eq!(e.sweep_mdeg, None, "start {start} end {end}");

        let v: Value = serde_json::from_str(&d.to_json().unwrap()).unwrap();
        let ent = &v["entities"][0];
        assert_eq!(ent["kind"], json!("circle"));
        assert_eq!(ent["center_um"], json!([10_000, 20_000]));
        assert_eq!(ent["radius_um"], json!(15_000));
        assert!(ent.get("start_mdeg").is_none(), "{ent}");
        assert!(ent.get("sweep_mdeg").is_none(), "{ent}");
        let mut keys: Vec<&str> = ent.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        keys.sort();
        assert_eq!(
            keys,
            ["center_um", "confidence", "kind", "layer", "radius_um", "residual_um", "sensed_id"]
        );
    }
}

#[test]
fn units_and_paper_override() {
    let body = "0\nLINE\n10\n1\n20\n2\n11\n3\n21\n4\n";
    let cm = parse_dxf(
        &dxf_bytes(body),
        "cm.dxf",
        &DxfOptions { units: DxfUnits::Cm, paper_um: Some((297_000, 210_000)) },
    )
    .unwrap();
    assert_eq!(cm.entities[0].a_um, Some([10_000, 20_000]));
    assert_eq!(cm.entities[0].b_um, Some([30_000, 40_000]));
    assert_eq!(cm.paper.width_um, 297_000);
    assert_eq!(cm.paper.height_um, 210_000);
    assert!(cm.paper.note.contains("drawing units declared cm"));
    assert!(cm.paper.note.contains("297x210 mm declared by caller"), "{}", cm.paper.note);

    let m = parse_dxf(
        &dxf_bytes(body),
        "m.dxf",
        &DxfOptions { units: DxfUnits::M, paper_um: None },
    )
    .unwrap();
    assert_eq!(m.entities[0].a_um, Some([1_000_000, 2_000_000]));
    assert_eq!(m.entities[0].b_um, Some([3_000_000, 4_000_000]));
    assert!(m.paper.note.contains("drawing units declared m"));
}

#[test]
fn handles_crlf_bom_and_odd_spacing() {
    let text = "\u{feff}  0 \r\nSECTION\r\n 2\r\nENTITIES\r\n0\r\nLINE\r\n  8 \r\n  WALLS \r\n 10 \r\n 0 \r\n20\r\n0\r\n11\r\n1e2\r\n21\r\n-2.5e1\r\n0\r\nENDSEC\r\n0\r\nEOF\r\n\r\n";
    let d = parse_dxf(text.as_bytes(), "crlf.dxf", &DxfOptions::default()).unwrap();
    assert_eq!(d.entities.len(), 1);
    assert_eq!(d.entities[0].layer, "WALLS");
    assert_eq!(d.entities[0].a_um, Some([0, 0]));
    assert_eq!(d.entities[0].b_um, Some([100_000, -25_000]));
}

#[test]
fn sections_outside_entities_are_skipped_and_unknown_entities_ignored() {
    let text = "\
0
SECTION
2
HEADER
9
$ACADVER
1
AC1015
0
ENDSEC
0
SECTION
2
ENTITIES
0
INSERT
8
BLOCK
2
DOOR
10
5
20
5
0
LINE
8
0
10
0
20
0
11
10
21
0
0
POINT
10
1
20
2
0
ENDSEC
0
EOF
";
    let d = parse_dxf(text.as_bytes(), "mixed.dxf", &DxfOptions::default()).unwrap();
    assert_eq!(d.entities.len(), 1);
    assert_eq!(d.entities[0].kind, EntityKind::Line);

    // Only ENTITIES-section unsupported types are counted (INSERT=1, POINT=1).
    let (d2, report) =
        parse_dxf_with_report(text.as_bytes(), "mixed.dxf", &DxfOptions::default()).unwrap();
    assert_eq!(d2, d);
    assert_eq!(report.skipped.get("INSERT"), Some(&1));
    assert_eq!(report.skipped.get("POINT"), Some(&1));
    assert_eq!(report.total_skipped(), 2);
    assert_eq!(
        report.skipped_warning().as_deref(),
        Some("scarpa-sense: skipped 2 unsupported entities (INSERT=1, POINT=1)")
    );
}

#[test]
fn skipped_entity_report_is_sorted_and_ignores_other_sections() {
    let text = "\
0
SECTION
2
BLOCKS
0
HATCH
8
0
0
ENDSEC
0
SECTION
2
ENTITIES
0
HATCH
8
0
0
INSERT
8
0
2
A
0
HATCH
8
0
0
LINE
8
0
10
0
20
0
11
10
21
0
0
ENDSEC
0
EOF
";
    let (d, report) =
        parse_dxf_with_report(text.as_bytes(), "mixed.dxf", &DxfOptions::default()).unwrap();
    assert_eq!(d.entities.len(), 1);
    assert_eq!(d.entities[0].kind, EntityKind::Line);
    assert_eq!(report.skipped.get("HATCH"), Some(&2));
    assert_eq!(report.skipped.get("INSERT"), Some(&1));
    assert_eq!(report.total_skipped(), 3);
    assert_eq!(
        report.skipped_warning().as_deref(),
        Some("scarpa-sense: skipped 3 unsupported entities (HATCH=2, INSERT=1)")
    );
    // The report does not alter the emitted scarpa.sensed/1 drawing or JSON.
    let plain = parse_dxf(text.as_bytes(), "mixed.dxf", &DxfOptions::default()).unwrap();
    assert_eq!(plain.to_json().unwrap(), d.to_json().unwrap());

    let (_, clean) =
        parse_dxf_with_report(&dxf_bytes(ALL_ENTITIES), "clean.dxf", &DxfOptions::default())
            .unwrap();
    assert!(clean.skipped.is_empty());
    assert_eq!(clean.total_skipped(), 0);
    assert_eq!(clean.skipped_warning(), None);
}

#[test]
fn lwpolyline_open_flag_and_repeated_closing_vertex() {
    let open = parse("0\nLWPOLYLINE\n70\n0\n10\n0\n20\n0\n10\n10\n20\n10\n");
    assert_eq!(open.entities[0].closed, Some(false));
    assert_eq!(open.entities[0].points_um.as_ref().unwrap().len(), 2);

    let closed = parse(
        "0\nLWPOLYLINE\n90\n4\n70\n129\n10\n0\n20\n0\n10\n10\n20\n0\n10\n10\n20\n10\n10\n0\n20\n0\n",
    );
    assert_eq!(closed.entities[0].closed, Some(true));
    // repeated first vertex is dropped
    assert_eq!(closed.entities[0].points_um.as_ref().unwrap().len(), 3);
}

#[test]
fn empty_entities_section_is_valid() {
    let d = parse("");
    assert!(d.entities.is_empty());
    assert_eq!(d.paper.calibration, Calibration::Known);
}

#[test]
fn binary_dxf_is_a_typed_error() {
    let mut bytes = b"AutoCAD Binary DXF\r\n\x1a\0".to_vec();
    bytes.extend_from_slice(&[0u8; 32]);
    let err = parse_dxf(&bytes, "bin.dxf", &DxfOptions::default()).unwrap_err();
    assert!(matches!(err, SenseError::Dxf(_)), "{err:?}");
    assert!(err.to_string().contains("binary DXF"), "{err}");
    assert_eq!(err.exit_code(), 1);
}

#[test]
fn malformed_inputs_are_typed_errors() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("missing ENTITIES", b"0\nSECTION\n2\nHEADER\n0\nENDSEC\n0\nEOF\n".to_vec()),
        ("truncated pair", b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n".to_vec()),
        ("bad group code", b"0\nSECTION\n2\nENTITIES\nX\nLINE\n0\nENDSEC\n".to_vec()),
        (
            "non-numeric coordinate",
            dxf_bytes("0\nLINE\n10\nabc\n20\n0\n11\n1\n21\n1\n"),
        ),
        ("missing coordinate", dxf_bytes("0\nLINE\n10\n0\n20\n0\n11\n1\n")),
        ("zero-length line", dxf_bytes("0\nLINE\n10\n5\n20\n5\n11\n5\n21\n5\n")),
        (
            "negative radius circle",
            dxf_bytes("0\nCIRCLE\n10\n0\n20\n0\n40\n-3\n"),
        ),
        (
            "zero radius arc",
            dxf_bytes("0\nARC\n10\n0\n20\n0\n40\n0\n50\n0\n51\n90\n"),
        ),
        (
            "declared vertex count mismatch",
            dxf_bytes("0\nLWPOLYLINE\n90\n3\n10\n0\n20\n0\n10\n1\n20\n1\n"),
        ),
        (
            "bulge before any vertex",
            dxf_bytes("0\nLWPOLYLINE\n90\n2\n42\n0.5\n10\n0\n20\n0\n10\n1\n20\n1\n"),
        ),
        (
            "ellipse zero major axis",
            dxf_bytes("0\nELLIPSE\n10\n0\n20\n0\n11\n0\n21\n0\n40\n0.5\n"),
        ),
        (
            "ellipse ratio out of range",
            dxf_bytes("0\nELLIPSE\n10\n0\n20\n0\n11\n10\n21\n0\n40\n1.5\n"),
        ),
        (
            "ellipse ratio zero",
            dxf_bytes("0\nELLIPSE\n10\n0\n20\n0\n11\n10\n21\n0\n40\n0\n"),
        ),
        (
            "spline degree too high for control points",
            dxf_bytes(
                "0\nSPLINE\n71\n3\n72\n4\n73\n2\n40\n0\n40\n0\n40\n1\n40\n1\n10\n0\n20\n0\n10\n1\n20\n1\n",
            ),
        ),
        (
            "spline knot count mismatch",
            dxf_bytes(
                "0\nSPLINE\n71\n1\n72\n5\n73\n2\n40\n0\n40\n0\n40\n1\n40\n1\n10\n0\n20\n0\n10\n1\n20\n1\n",
            ),
        ),
        (
            "polyline too short",
            dxf_bytes("0\nLWPOLYLINE\n90\n1\n10\n0\n20\n0\n"),
        ),
        (
            "text missing content",
            dxf_bytes("0\nTEXT\n10\n0\n20\n0\n40\n2.5\n"),
        ),
        (
            "missing ENDSEC",
            b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n1\n21\n1\n0\nEOF\n".to_vec(),
        ),
        ("not utf-8", vec![0x80, 0xff, 0x00, 0x01]),
    ];
    for (name, bytes) in cases {
        let err = parse_dxf(&bytes, "bad.dxf", &DxfOptions::default())
            .err()
            .unwrap_or_else(|| panic!("case {name}: expected an error"));
        assert!(matches!(err, SenseError::Dxf(_)), "case {name}: {err:?}");
        assert_eq!(err.exit_code(), 1, "case {name}");
    }
}

#[test]
fn lwpolyline_bulges_convert_to_signed_mdeg() {
    let body = "\
0
LWPOLYLINE
8
CURVES
90
4
70
0
10
0
20
0
42
1
10
10
20
0
10
10
20
10
42
-1
10
20
20
10
";
    let d = parse(body);
    assert_eq!(d.entities.len(), 1);
    let pl = &d.entities[0];
    assert_eq!(pl.kind, EntityKind::Polyline);
    assert_eq!(pl.layer, "CURVES");
    assert_eq!(pl.closed, Some(false));
    assert_eq!(
        pl.points_um,
        Some(vec![[0, 0], [10_000, 0], [10_000, 10_000], [20_000, 10_000]])
    );
    assert_eq!(pl.bulges_mdeg, Some(vec![180_000, 0, -180_000, 0]));
    assert_eq!(pl.residual_um, 0.0);
    assert_eq!(pl.confidence, 1.0);

    let v: Value = serde_json::from_str(&d.to_json().unwrap()).unwrap();
    let ent = &v["entities"][0];
    assert_eq!(ent["kind"], json!("polyline"));
    assert_eq!(ent["bulges_mdeg"], json!([180_000, 0, -180_000, 0]));
    assert_eq!(ent["points_um"], json!([[0, 0], [10_000, 0], [10_000, 10_000], [20_000, 10_000]]));
    assert!(ent.get("center_um").is_none());
}

#[test]
fn lwpolyline_bulge_rounding_closed_vertex_and_omission() {
    // 0.5 -> 4*atan(0.5) = 106.2602° -> 106260 mdeg; missing bulges are 0; closed with a
    // repeated closing vertex drops that vertex and its bulge; closing segment uses v3's 1.
    let closed = parse(
        "\
0
LWPOLYLINE
90
5
70
1
10
0
20
0
42
0.5
10
10
20
0
10
10
20
10
10
0
20
10
42
1
10
0
20
0
",
    );
    let pl = &closed.entities[0];
    assert_eq!(pl.closed, Some(true));
    assert_eq!(
        pl.points_um,
        Some(vec![[0, 0], [10_000, 0], [10_000, 10_000], [0, 10_000]])
    );
    assert_eq!(pl.bulges_mdeg, Some(vec![106_260, 0, 0, 180_000]));

    // All-straight polyline with explicit 42 0s omits the key.
    let straight = parse(
        "0\nLWPOLYLINE\n90\n2\n70\n0\n10\n0\n20\n0\n42\n0\n10\n10\n20\n0\n42\n0\n",
    );
    assert_eq!(straight.entities[0].bulges_mdeg, None);
    let v: Value = serde_json::from_str(&straight.to_json().unwrap()).unwrap();
    assert!(v["entities"][0].get("bulges_mdeg").is_none(), "{}", v["entities"][0]);

    let late_bulge = parse(
        "0\nLWPOLYLINE\n90\n2\n70\n0\n10\n0\n20\n0\n10\n10\n20\n0\n42\n2\n",
    );
    assert_eq!(late_bulge.entities[0].bulges_mdeg, Some(vec![0, 253_740]));
}

#[test]
fn bulge_conversion_unit_edges() {
    use scarpa_sense::dxf::bulge_to_mdeg;
    assert_eq!(bulge_to_mdeg(0.0), 0);
    assert_eq!(bulge_to_mdeg(1.0), 180_000);
    assert_eq!(bulge_to_mdeg(-1.0), -180_000);
    assert_eq!(bulge_to_mdeg(0.5), 106_260);
    assert_eq!(bulge_to_mdeg(-0.5), -106_260);
    assert_eq!(bulge_to_mdeg(2.0), 253_740);
    assert_eq!(bulge_to_mdeg(1e300), 359_999);
    assert_eq!(bulge_to_mdeg(-1e300), -359_999);
    for b in [-100.0, -1.5, -0.25, 0.25, 1.5, 100.0] {
        assert!(bulge_to_mdeg(b).abs() < 360_000, "bulge {b}");
    }
}

#[test]
fn ellipse_full_and_arc_with_rotation() {
    // Major-axis endpoint vector (30, 40) mm -> radius 50 mm, rotation 53.130102°.
    let full = parse("0\nELLIPSE\n8\nCURVES\n10\n50\n20\n50\n11\n30\n21\n40\n40\n0.5\n");
    assert_eq!(full.entities.len(), 1);
    let e = &full.entities[0];
    assert_eq!(e.kind, EntityKind::Ellipse);
    assert_eq!(e.layer, "CURVES");
    assert_eq!(e.center_um, Some([50_000, 50_000]));
    assert_eq!(e.major_radius_um, Some(50_000));
    assert_eq!(e.minor_radius_um, Some(25_000));
    assert_eq!(e.rotation_mdeg, Some(53_130));
    assert_eq!(e.start_mdeg, Some(0));
    assert_eq!(e.sweep_mdeg, Some(360_000));
    assert_eq!(e.residual_um, 0.0);
    assert_eq!(e.confidence, 1.0);

    let v: Value = serde_json::from_str(&full.to_json().unwrap()).unwrap();
    let je = &v["entities"][0];
    assert_eq!(je["kind"], json!("ellipse"));
    assert_eq!(je["center_um"], json!([50_000, 50_000]));
    assert_eq!(je["major_radius_um"], json!(50_000));
    assert_eq!(je["minor_radius_um"], json!(25_000));
    assert_eq!(je["rotation_mdeg"], json!(53_130));
    assert_eq!(je["start_mdeg"], json!(0));
    assert_eq!(je["sweep_mdeg"], json!(360_000));
    assert!(je.get("radius_um").is_none());
    assert!(je.get("closed").is_none());

    // Explicit 0..2π is a full ellipse.
    let explicit_full = parse(
        "0\nELLIPSE\n10\n0\n20\n0\n11\n10\n21\n0\n40\n1\n41\n0\n42\n6.283185307179586\n",
    );
    assert_eq!(explicit_full.entities[0].sweep_mdeg, Some(360_000));
    assert_eq!(explicit_full.entities[0].start_mdeg, Some(0));
    assert_eq!(explicit_full.entities[0].minor_radius_um, Some(10_000));

    // Rotated elliptical arc: major axis along +Y (90°), start 0, end π/2 -> sweep 90°.
    let arc = parse(
        "0\nELLIPSE\n10\n0\n20\n0\n11\n0\n21\n20\n40\n0.25\n41\n0\n42\n1.5707963267948966\n",
    );
    let a = &arc.entities[0];
    assert_eq!(a.kind, EntityKind::Ellipse);
    assert_eq!(a.major_radius_um, Some(20_000));
    assert_eq!(a.minor_radius_um, Some(5_000));
    assert_eq!(a.rotation_mdeg, Some(90_000));
    assert_eq!(a.start_mdeg, Some(0));
    assert_eq!(a.sweep_mdeg, Some(90_000));

    // End parameter before start wraps CCW by +2π: 3π/2 -> π/2 is a 180° sweep from 270°.
    let wrap = parse(
        "0\nELLIPSE\n10\n0\n20\n0\n11\n10\n21\n0\n40\n0.5\n41\n4.71238898038469\n42\n1.5707963267948966\n",
    );
    assert_eq!(wrap.entities[0].start_mdeg, Some(270_000));
    assert_eq!(wrap.entities[0].sweep_mdeg, Some(180_000));

    // Units scaling applies to centre, radii and major-axis vector.
    let cm = parse_dxf(
        &dxf_bytes("0\nELLIPSE\n10\n1\n20\n2\n11\n3\n21\n4\n40\n0.5\n"),
        "cm.dxf",
        &DxfOptions { units: DxfUnits::Cm, paper_um: None },
    )
    .unwrap();
    assert_eq!(cm.entities[0].center_um, Some([10_000, 20_000]));
    assert_eq!(cm.entities[0].major_radius_um, Some(50_000));
    assert_eq!(cm.entities[0].minor_radius_um, Some(25_000));
    assert_eq!(cm.entities[0].rotation_mdeg, Some(53_130));
}

#[test]
fn ellipse_sweep_edges() {
    use scarpa_sense::dxf::ellipse_sweep_mdeg;
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    assert_eq!(ellipse_sweep_mdeg(0.0, TAU), (0, 360_000));
    assert_eq!(ellipse_sweep_mdeg(0.0, 0.0), (0, 360_000));
    assert_eq!(ellipse_sweep_mdeg(FRAC_PI_2, FRAC_PI_2), (90_000, 360_000));
    assert_eq!(ellipse_sweep_mdeg(0.0, PI), (0, 180_000));
    assert_eq!(ellipse_sweep_mdeg(3.0 * FRAC_PI_2, FRAC_PI_2), (270_000, 180_000));
    assert_eq!(ellipse_sweep_mdeg(-FRAC_PI_2, 0.0), (270_000, 90_000));
}

const UNIFORM_CUBIC_SPLINE: &str = "\
0
SPLINE
8
CURVES
70
0
71
3
72
8
73
4
40
0
40
0
40
0
40
0
40
1
40
1
40
1
40
1
10
0
20
0
10
10
20
10
10
20
20
0
10
30
20
10
";

const UNIFORM_CLOSED_SPLINE: &str = "\
0
SPLINE
8
CURVES
70
1
71
3
72
8
73
4
40
0
40
0
40
0
40
0
40
1
40
1
40
1
40
1
10
0
20
0
10
10
20
0
10
10
20
10
10
0
20
10
";

#[test]
fn spline_uniform_clamped_open_and_closed() {
    let (open, report) =
        parse_dxf_with_report(&dxf_bytes(UNIFORM_CUBIC_SPLINE), "spline.dxf", &DxfOptions::default())
            .unwrap();
    assert_eq!(open.entities.len(), 1);
    let s = &open.entities[0];
    assert_eq!(s.kind, EntityKind::Spline);
    assert_eq!(s.layer, "CURVES");
    assert_eq!(
        s.control_points_um,
        Some(vec![[0, 0], [10_000, 10_000], [20_000, 0], [30_000, 10_000]])
    );
    assert_eq!(s.degree, Some(3));
    assert_eq!(s.closed, Some(false));
    assert_eq!(s.residual_um, 0.0);
    assert_eq!(s.confidence, 1.0);
    assert!(report.skipped.is_empty());
    assert!(report.approximated.is_empty());
    assert_eq!(report.skipped_splines, 0);
    assert!(report.warnings().is_empty());

    let v: Value = serde_json::from_str(&open.to_json().unwrap()).unwrap();
    let js = &v["entities"][0];
    assert_eq!(js["kind"], json!("spline"));
    assert_eq!(
        js["control_points_um"],
        json!([[0, 0], [10_000, 10_000], [20_000, 0], [30_000, 10_000]])
    );
    assert_eq!(js["degree"], json!(3));
    assert_eq!(js["closed"], json!(false));
    assert!(js.get("points_um").is_none());

    let (closed, creport) = parse_dxf_with_report(
        &dxf_bytes(UNIFORM_CLOSED_SPLINE),
        "closed.dxf",
        &DxfOptions::default(),
    )
    .unwrap();
    let c = &closed.entities[0];
    assert_eq!(c.kind, EntityKind::Spline);
    assert_eq!(c.closed, Some(true));
    assert_eq!(c.degree, Some(3));
    assert_eq!(
        c.control_points_um,
        Some(vec![[0, 0], [10_000, 0], [10_000, 10_000], [0, 10_000]])
    );
    assert!(creport.warnings().is_empty());
}

#[test]
fn spline_non_uniform_flattens_to_polyline_with_warning() {
    // 5 control points, cubic, interior knot 0.3 instead of 0.5 (non-uniform).
    let body = "\
0
SPLINE
8
CURVES
70
0
71
3
72
9
73
5
40
0
40
0
40
0
40
0
40
0.3
40
1
40
1
40
1
40
1
10
0
20
0
10
10
20
10
10
20
20
0
10
30
20
10
10
40
20
0
";
    let (d, report) =
        parse_dxf_with_report(&dxf_bytes(body), "nonuniform.dxf", &DxfOptions::default()).unwrap();
    assert_eq!(d.entities.len(), 1);
    let e = &d.entities[0];
    assert_eq!(e.kind, EntityKind::Polyline);
    assert_eq!(e.layer, "CURVES");
    assert_eq!(e.closed, Some(false));
    assert_eq!(e.bulges_mdeg, None);
    assert_eq!(e.residual_um, 0.0);
    assert_eq!(e.confidence, 1.0);
    let pts = e.points_um.as_ref().unwrap();
    assert!(pts.len() > 10, "flattened polyline should be densely sampled, got {}", pts.len());
    assert_eq!(pts.first(), Some(&[0, 0]));
    assert_eq!(pts.last(), Some(&[40_000, 0]));
    assert!(pts.windows(2).all(|w| w[0] != w[1]), "no consecutive duplicates");

    assert!(report.skipped.is_empty());
    assert_eq!(report.approximated.get("non-uniform knots"), Some(&1));
    assert_eq!(report.total_approximated(), 1);
    assert_eq!(report.skipped_splines, 0);
    assert_eq!(
        report.approximated_warnings(),
        vec!["scarpa-sense: approximated SPLINE (non-uniform knots) as polyline".to_string()]
    );
    assert_eq!(
        report.warnings(),
        vec!["scarpa-sense: approximated SPLINE (non-uniform knots) as polyline".to_string()]
    );

    let json1 = d.to_json().unwrap();
    let (d2, report2) =
        parse_dxf_with_report(&dxf_bytes(body), "nonuniform.dxf", &DxfOptions::default()).unwrap();
    assert_eq!(d2.to_json().unwrap(), json1);
    assert_eq!(report2, report);
}

#[test]
fn spline_rational_weights_flatten_to_polyline() {
    // Uniform clamped quadratic (degree 2, 4 control points) with non-unit weights.
    let body = "\
0
SPLINE
70
4
71
2
72
7
73
4
40
0
40
0
40
0
40
1
40
2
40
2
40
2
41
1
41
4
41
4
41
1
10
0
20
0
10
10
20
10
10
20
20
0
10
30
20
10
";
    let (d, report) =
        parse_dxf_with_report(&dxf_bytes(body), "rational.dxf", &DxfOptions::default()).unwrap();
    let e = &d.entities[0];
    assert_eq!(e.kind, EntityKind::Polyline);
    assert_eq!(report.approximated.get("rational weights"), Some(&1));
    assert_eq!(
        report.warnings(),
        vec!["scarpa-sense: approximated SPLINE (rational weights) as polyline".to_string()]
    );
    let pts = e.points_um.as_ref().unwrap();
    assert_eq!(pts.first(), Some(&[0, 0]));
    assert_eq!(pts.last(), Some(&[30_000, 10_000]));
}

#[test]
fn spline_fit_points_only_is_skipped_with_warning() {
    let body = "\
0
SPLINE
8
CURVES
70
0
71
3
72
0
73
0
74
3
11
0
21
0
11
10
21
10
11
20
21
0
0
LINE
10
0
20
0
11
10
21
0
";
    let (d, report) =
        parse_dxf_with_report(&dxf_bytes(body), "fitonly.dxf", &DxfOptions::default()).unwrap();
    assert_eq!(d.entities.len(), 1);
    assert_eq!(d.entities[0].kind, EntityKind::Line);
    assert!(report.skipped.is_empty());
    assert!(report.approximated.is_empty());
    assert_eq!(report.skipped_splines, 1);
    assert_eq!(
        report.warnings(),
        vec!["scarpa-sense: skipped SPLINE (no control points)".to_string()]
    );
}

#[test]
fn sha256_is_over_raw_file_bytes() {
    let bytes = dxf_bytes("0\nCIRCLE\n10\n0\n20\n0\n40\n1\n");
    let d = parse_dxf(&bytes, "c.dxf", &DxfOptions::default()).unwrap();
    assert_eq!(d.source.sha256, scarpa_sense::sha256_hex(&bytes));
    // deterministic
    let d2 = parse_dxf(&bytes, "c.dxf", &DxfOptions::default()).unwrap();
    assert_eq!(d.to_json().unwrap(), d2.to_json().unwrap());
}
