//! Seeded property tests for `scarpa-sense` (`proptest`, deterministic bounded case counts):
//!
//! * `scarpa.sensed/1` JSON round-trip, byte-identical re-serialisation and old-style polyline
//!   JSON without `bulges_mdeg` for randomly generated valid entities of every kind;
//! * ASCII DXF LWPOLYLINE (vertices, bulges incl. negative / +/-1 / huge, closed) and ELLIPSE
//!   (centre, major-axis vector, ratio, start/end) mapping, repeated-parse determinism;
//! * malformed / arbitrary-byte / arbitrary-string DXF input returns typed `Dxf` errors and
//!   never panics;
//! * geometry helper invariants: homography maps four corners / inverts, RDP preserves
//!   endpoints and the epsilon deviation bound, convex hull contains every input point.

use proptest::prelude::*;
use serde_json::{json, Value};

use scarpa_sense::dxf::{parse_dxf, DxfOptions};
use scarpa_sense::geom::{
    convex_hull, dist, homography_apply, homography_from_quads, homography_invert,
    point_line_distance, point_segment_distance, rdp, signed_area, Pt,
};
use scarpa_sense::schema::{
    Calibration, Entity, EntityKind, Paper, SensedDrawing, Source, SourceKind,
};
use scarpa_sense::SenseError;

fn cfg(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x5CA12A_9001),
        ..ProptestConfig::default()
    }
}

// ---------------------------------------------------------------------------------------
// Schema / JSON strategies
// ---------------------------------------------------------------------------------------

fn coord() -> impl Strategy<Value = i64> {
    prop_oneof![
        8 => -500_000_000i64..=500_000_000i64,
        1 => Just(0i64),
        1 => Just(-1_000_000_000_000_000i64),
        1 => Just(1_000_000_000_000_000i64),
    ]
}

fn point() -> impl Strategy<Value = [i64; 2]> {
    (coord(), coord()).prop_map(|(x, y)| [x, y])
}

fn layer() -> impl Strategy<Value = String> {
    (
        0u32..100_000,
        prop::sample::select(vec!["0", "L", "WALLS", "notes.1", "a_b-c#d"]),
    )
        .prop_map(|(n, prefix)| format!("{prefix}{n}"))
}

/// Sensor measurements as emitted on the wire: `residual_um` rounded to 0.1 um and
/// `confidence` rounded to 4 decimals in `[0, 1]` (vector input 0.0 / 1.0).
fn measurement() -> impl Strategy<Value = (f64, f64)> {
    prop_oneof![
        1 => Just((0.0, 1.0)),
        4 => (
            (0i64..=100_000i64).prop_map(|tenths_um| tenths_um as f64 / 10.0),
            (0i64..=10_000i64).prop_map(|ten_thousandths| ten_thousandths as f64 / 10_000.0),
        ),
    ]
}

fn text_value() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            4 => proptest::char::range('A', 'Z'),
            4 => proptest::char::range('a', 'z'),
            2 => proptest::char::range('0', '9'),
            1 => Just(' '),
            1 => Just('.'),
            1 => Just('_'),
            1 => Just('-'),
            1 => Just('/'),
            1 => Just('#'),
        ],
        0..=16,
    )
    .prop_map(|chars| chars.into_iter().collect())
}

fn distinct_points() -> impl Strategy<Value = ([i64; 2], [i64; 2])> {
    (point(), point()).prop_filter("line endpoints must differ", |(a, b)| a != b)
}

prop_compose! {
    fn line_entity()(
        layer in layer(),
        (a, b) in distinct_points(),
        (residual, confidence) in measurement(),
    ) -> Entity {
        Entity::line(&layer, a, b).with_measurement(residual, confidence)
    }
}

prop_compose! {
    fn arc_entity()(
        layer in layer(),
        center in point(),
        radius in 1i64..=1_000_000_000i64,
        start_mdeg in 0i64..360_000i64,
        sweep_mag in 1i64..=359_999i64,
        negative in any::<bool>(),
        (residual, confidence) in measurement(),
    ) -> Entity {
        let sweep = if negative { -sweep_mag } else { sweep_mag };
        Entity::arc(&layer, center, radius, start_mdeg, sweep)
            .with_measurement(residual, confidence)
    }
}

prop_compose! {
    fn circle_entity()(
        layer in layer(),
        center in point(),
        radius in 1i64..=1_000_000_000i64,
        (residual, confidence) in measurement(),
    ) -> Entity {
        Entity::circle(&layer, center, radius).with_measurement(residual, confidence)
    }
}

/// `(points, closed, bulges)` where `bulges` is either empty (all straight / omitted) or has
/// one valid signed angle per vertex (`|angle| < 360000`).
fn polyline_parts() -> impl Strategy<Value = (Vec<[i64; 2]>, bool, Vec<i64>)> {
    (2usize..=8, any::<bool>(), any::<bool>()).prop_flat_map(
        |(n, closed, with_bulges)| {
            let points = prop::collection::vec(point(), n..=n);
            let bulges = if with_bulges {
                prop_oneof![
                    1 => Just(Vec::new()).boxed(),
                    3 => prop::collection::vec(-359_999i64..=359_999i64, n..=n).boxed(),
                ]
                .boxed()
            } else {
                Just(Vec::new()).boxed()
            };
            (points, bulges, Just(closed))
        },
    )
    .prop_filter_map(
        "closed polylines need >= 3 distinct consecutive vertices",
        |(pts, bulges, closed)| {
            if closed && pts.len() < 3 {
                return None;
            }
            let n = pts.len();
            for i in 0..n {
                let next = (i + 1) % n;
                if (i + 1 < n || closed) && pts[i] == pts[next] {
                    return None;
                }
            }
            if !bulges.is_empty() && bulges.len() != n {
                return None;
            }
            Some((pts, closed, bulges))
        },
    )
}

fn polyline_entity() -> impl Strategy<Value = Entity> {
    (
        layer(),
        polyline_parts(),
        measurement(),
    )
        .prop_map(|(layer, (pts, closed, bulges), (residual, confidence))| {
            Entity::polyline_with_bulges(&layer, pts, closed, bulges)
                .with_measurement(residual, confidence)
        })
}

fn ellipse_parts() -> impl Strategy<Value = ([i64; 2], i64, i64, i64, i64, i64)> {
    (point(), 1i64..=1_000_000_000i64).prop_flat_map(|(center, major)| {
        (
            Just(center),
            Just(major),
            1i64..=major,
            -180_000i64..=180_000i64,
            0i64..360_000i64,
            prop_oneof![
                1 => Just(360_000i64),
                2 => 1i64..=359_999i64,
                2 => -359_999i64..=-1i64,
            ],
        )
    })
}

fn ellipse_entity() -> impl Strategy<Value = Entity> {
    (layer(), ellipse_parts(), measurement()).prop_map(
        |(layer, (center, major, minor, rotation, start, sweep), (residual, confidence))| {
            Entity::ellipse(&layer, center, major, minor, rotation, start, sweep)
                .with_measurement(residual, confidence)
        },
    )
}

fn spline_parts() -> impl Strategy<Value = (Vec<[i64; 2]>, i64, bool)> {
    (2usize..=10, any::<bool>())
        .prop_flat_map(|(n, closed)| {
            let points = prop::collection::vec(point(), n..=n);
            let degree = 1i64..=(std::cmp::min(3, (n - 1) as i64));
            (points, degree, Just(closed))
        })
        .prop_filter("closed spline needs >= 3 control points", |(pts, _, closed)| {
            !*closed || pts.len() >= 3
        })
}

fn spline_entity() -> impl Strategy<Value = Entity> {
    (layer(), spline_parts(), measurement()).prop_map(
        |(layer, (points, degree, closed), (residual, confidence))| {
            Entity::spline(&layer, points, degree, closed).with_measurement(residual, confidence)
        },
    )
}

prop_compose! {
    fn text_entity()(
        layer in layer(),
        position in point(),
        height in 1i64..=1_000_000i64,
        rotation_mdeg in -360_000i64..=360_000i64,
        text in text_value(),
        (residual, confidence) in measurement(),
    ) -> Entity {
        Entity::text(&layer, position, height, rotation_mdeg, text)
            .with_measurement(residual, confidence)
    }
}

fn any_entity() -> impl Strategy<Value = Entity> {
    prop_oneof![
        3 => line_entity(),
        4 => polyline_entity(),
        2 => arc_entity(),
        2 => circle_entity(),
        4 => ellipse_entity(),
        3 => spline_entity(),
        2 => text_entity(),
    ]
}

fn source() -> impl Strategy<Value = Source> {
    (
        prop_oneof![
            Just(SourceKind::Dxf),
            Just(SourceKind::Image),
            Just(SourceKind::Synthetic),
        ],
        (0u32..10_000, prop::sample::select(vec!["dxf", "png", "bin"])),
        prop::collection::vec(prop::sample::select(vec![
            '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
        ]), 0..=64),
    )
        .prop_map(|(kind, (n, ext), hex)| Source {
            kind,
            name: format!("source-{n}.{ext}"),
            sha256: hex.into_iter().collect(),
        })
}

fn paper() -> impl Strategy<Value = Paper> {
    (
        1i64..=5_000_000i64,
        1i64..=5_000_000i64,
        prop_oneof![Just(Calibration::Known), Just(Calibration::Unclaimed)],
        text_value(),
    )
        .prop_map(|(w, h, cal, note)| Paper::new(w, h, cal, note))
}

fn drawing() -> impl Strategy<Value = SensedDrawing> {
    (source(), paper(), prop::collection::vec(any_entity(), 1..=10))
        .prop_map(|(src, paper, entities)| SensedDrawing::new(src, paper, entities))
}

fn source_fixed() -> Source {
    Source {
        kind: SourceKind::Dxf,
        name: "prop.dxf".to_string(),
        sha256: String::new(),
    }
}

fn paper_fixed() -> Paper {
    Paper::new(420_000, 297_000, Calibration::Known, "property test")
}

// ---------------------------------------------------------------------------------------
// Schema properties
// ---------------------------------------------------------------------------------------

proptest! {
    #![proptest_config(cfg(48))]

    #[test]
    fn sensed_drawing_json_roundtrip_and_deterministic_bytes(d in drawing()) {
        let pretty1 = d.to_json().unwrap();
        let back: SensedDrawing = serde_json::from_str(&pretty1).unwrap();
        prop_assert_eq!(&back, &d);

        // encode -> decode -> encode byte equality (pretty and compact)
        let pretty2 = back.to_json().unwrap();
        prop_assert_eq!(&pretty1, &pretty2);
        prop_assert_eq!(d.to_json().unwrap(), pretty1);

        let compact1 = serde_json::to_string(&d).unwrap();
        let cback: SensedDrawing = serde_json::from_str(&compact1).unwrap();
        prop_assert_eq!(&cback, &d);
        prop_assert_eq!(serde_json::to_string(&back).unwrap(), compact1);

        // every entity survives a round-trip through serde_json::Value as well
        let value = serde_json::to_value(&d).unwrap();
        let vback: SensedDrawing = serde_json::from_value(value).unwrap();
        prop_assert_eq!(&vback, &d);
    }

    #[test]
    fn entity_json_shape_and_roundtrip_every_kind(e in any_entity()) {
        let d = SensedDrawing::new(source_fixed(), paper_fixed(), vec![e.clone()]);
        prop_assert_eq!(d.entities.len(), 1);
        prop_assert_eq!(d.entities[0].kind, e.kind);
        prop_assert_eq!(d.entities[0].layer.as_str(), e.layer.as_str());
        let text = d.to_json().unwrap();
        let parsed: SensedDrawing = serde_json::from_str(&text).unwrap();
        prop_assert_eq!(&parsed, &d);
        prop_assert_eq!(parsed.entities.len(), 1);

        let v: Value = serde_json::from_str(&text).unwrap();
        let obj = v["entities"][0].as_object().unwrap();
        for key in ["sensed_id", "kind", "layer", "residual_um", "confidence"] {
            prop_assert!(obj.contains_key(key), "missing common key {key} in {v}");
        }
        let has = |key: &str| obj.contains_key(key);
        match e.kind {
            EntityKind::Line => {
                prop_assert!(has("a_um") && has("b_um"));
                prop_assert!(!has("points_um") && !has("center_um") && !has("control_points_um"));
            }
            EntityKind::Polyline => {
                prop_assert!(has("points_um") && has("closed"));
                prop_assert!(has("bulges_mdeg") == e.bulges_mdeg.as_ref().map_or(false, |b| !b.is_empty()));
                prop_assert!(!has("a_um") && !has("radius_um") && !has("text"));
            }
            EntityKind::Arc => {
                prop_assert!(has("center_um") && has("radius_um") && has("start_mdeg") && has("sweep_mdeg"));
                prop_assert!(!has("major_radius_um") && !has("closed"));
            }
            EntityKind::Circle => {
                prop_assert!(has("center_um") && has("radius_um"));
                prop_assert!(!has("start_mdeg") && !has("sweep_mdeg") && !has("closed"));
            }
            EntityKind::Ellipse => {
                prop_assert!(has("center_um") && has("major_radius_um") && has("minor_radius_um"));
                prop_assert!(has("rotation_mdeg") && has("start_mdeg") && has("sweep_mdeg"));
                prop_assert!(!has("radius_um") && !has("points_um") && !has("closed"));
            }
            EntityKind::Spline => {
                prop_assert!(has("control_points_um") && has("degree") && has("closed"));
                prop_assert!(!has("points_um") && !has("center_um") && !has("radius_um"));
            }
            EntityKind::Text => {
                prop_assert!(has("position_um") && has("height_um") && has("rotation_mdeg") && has("text"));
                prop_assert!(!has("center_um") && !has("a_um") && !has("sweep_mdeg"));
            }
        }
        let entity_back: Entity = serde_json::from_value(v["entities"][0].clone()).unwrap();
        prop_assert_eq!(&entity_back, &d.entities[0]);
    }

    /// Explicitly exercises both polyline bulge forms, ellipse full + arc, and spline
    /// open + closed variants in one generated drawing.
    #[test]
    fn curve_variant_roundtrips(
        layer in layer(),
        pts_plain in prop::collection::vec(point(), 3..=8),
        pts_bulged in prop::collection::vec(point(), 3..=8),
        bulges_raw in prop::collection::vec(-359_999i64..=359_999i64, 3..=8),
        closed in any::<bool>(),
        center in point(),
        radius_a in 1i64..=1_000_000_000i64,
        radius_b in 1i64..=1_000_000_000i64,
        rot in -180_000i64..=360_000i64,
        arc_start in -360_000i64..=360_000i64,
        arc_sweep_mag in 1i64..=359_999i64,
        arc_negative in any::<bool>(),
        scpts_open in prop::collection::vec(point(), 2..=8),
        scpts_closed in prop::collection::vec(point(), 3..=8),
    ) {
        let (major, minor) = (radius_a.max(radius_b), radius_a.min(radius_b));

        // polyline without bulges (key omitted) and with per-vertex bulges (key present)
        let plain = Entity::polyline(&layer, pts_plain.clone(), closed);
        let n = pts_bulged.len();
        let mut bulges: Vec<i64> = (0..n).map(|i| bulges_raw[i % bulges_raw.len()]).collect();
        if bulges.iter().all(|&b| b == 0) {
            bulges[0] = 90_000;
        }
        let bulged = Entity::polyline_with_bulges(&layer, pts_bulged.clone(), closed, bulges.clone());

        // full ellipse (start 0, sweep 360000) and partial elliptical arc
        let full = Entity::ellipse(&layer, center, major, minor, rot, 0, 360_000);
        let start = arc_start.rem_euclid(360_000);
        let sweep = if arc_negative { -arc_sweep_mag } else { arc_sweep_mag };
        let arc = Entity::ellipse(&layer, center, major, minor, rot, start, sweep);

        // open and closed clamped uniform B-splines with valid degree <= len-1
        let deg_open = std::cmp::min(3, scpts_open.len() as i64 - 1);
        let open = Entity::spline(&layer, scpts_open.clone(), deg_open, false);
        let deg_closed = std::cmp::min(3, scpts_closed.len() as i64 - 1);
        let closed_spline = Entity::spline(&layer, scpts_closed.clone(), deg_closed, true);

        let d = SensedDrawing::new(
            source_fixed(),
            paper_fixed(),
            vec![
                plain.clone(),
                bulged.clone(),
                full.clone(),
                arc.clone(),
                open.clone(),
                closed_spline.clone(),
            ],
        );
        let text = d.to_json().unwrap();
        let back: SensedDrawing = serde_json::from_str(&text).unwrap();
        prop_assert_eq!(&back, &d);
        prop_assert_eq!(back.to_json().unwrap(), text.clone());

        let v: Value = serde_json::from_str(&text).unwrap();
        prop_assert!(v["entities"][0].get("bulges_mdeg").is_none());
        prop_assert_eq!(&v["entities"][1]["bulges_mdeg"], &json!(bulges));
        prop_assert_eq!(&v["entities"][2]["sweep_mdeg"], &json!(360_000));
        prop_assert!(v["entities"][2].get("major_radius_um").is_some());
        prop_assert_eq!(&v["entities"][3]["start_mdeg"], &json!(start));
        prop_assert_eq!(&v["entities"][3]["sweep_mdeg"], &json!(sweep));
        prop_assert_eq!(&v["entities"][4]["closed"], &json!(false));
        prop_assert_eq!(&v["entities"][4]["degree"], &json!(deg_open));
        prop_assert_eq!(&v["entities"][5]["closed"], &json!(true));
        prop_assert_eq!(&v["entities"][5]["degree"], &json!(deg_closed));
    }

    #[test]
    fn old_style_polyline_json_without_bulges_parses(
        layer in layer(),
        pts in prop::collection::vec(point(), 2..=8),
        closed in any::<bool>(),
        residual_tenths_um in 0i64..=20_000i64,
        confidence_4dp in 0i64..=10_000i64,
        explicit_empty_bulges in any::<bool>(),
    ) {
        prop_assume!(!closed || pts.len() >= 3);
        let residual = residual_tenths_um as f64 / 10.0;
        let confidence = confidence_4dp as f64 / 10_000.0;
        let mut ent = json!({
            "sensed_id": "s1",
            "kind": "polyline",
            "layer": layer.clone(),
            "points_um": pts,
            "closed": closed,
            "residual_um": residual,
            "confidence": confidence,
        });
        if explicit_empty_bulges {
            ent["bulges_mdeg"] = json!([]);
        }
        let old = json!({
            "schema": "scarpa.sensed/1",
            "source": {"kind": "dxf", "name": "old.dxf", "sha256": "00"},
            "paper": {"width_um": 420000, "height_um": 297000, "calibration": "known", "note": "old"},
            "entities": [ent],
        });
        let parsed: SensedDrawing = serde_json::from_value(old).unwrap();
        prop_assert_eq!(parsed.schema.as_str(), "scarpa.sensed/1");
        prop_assert_eq!(parsed.entities.len(), 1);
        let e = &parsed.entities[0];
        prop_assert_eq!(e.kind, EntityKind::Polyline);
        prop_assert_eq!(e.layer.as_str(), layer.as_str());
        prop_assert_eq!(e.points_um.as_ref(), Some(&pts));
        prop_assert_eq!(e.closed, Some(closed));
        let no_bulges = match &e.bulges_mdeg {
            None => true,
            Some(v) => v.is_empty(),
        };
        prop_assert!(no_bulges);
        prop_assert_eq!(e.a_um, None);
        prop_assert_eq!(e.center_um, None);

        // re-serialising omits an empty/absent bulges array and is a byte fixpoint; the
        // absent-key form round-trips identically (explicit [] normalises to absent on output).
        let out = parsed.to_json().unwrap();
        prop_assert!(!out.contains("bulges_mdeg"), "unexpected bulges key in {out}");
        let back: SensedDrawing = serde_json::from_str(&out).unwrap();
        prop_assert!(back.entities[0].bulges_mdeg.is_none());
        prop_assert_eq!(back.entities[0].points_um.as_ref(), Some(&pts));
        prop_assert_eq!(back.entities[0].closed, Some(closed));
        prop_assert_eq!(back.entities[0].layer.as_str(), layer.as_str());
        prop_assert_eq!(back.to_json().unwrap(), out.clone());
        if !explicit_empty_bulges {
            prop_assert_eq!(&back, &parsed);
        }
    }
}

// ---------------------------------------------------------------------------------------
// DXF strategies and properties
// ---------------------------------------------------------------------------------------

fn mm_f64_from_um(um: i64) -> String {
    let sign = if um < 0 { "-" } else { "" };
    let abs = um.abs();
    format!("{sign}{}.{:03}", abs / 1000, abs % 1000)
}

fn dxf_um_point() -> impl Strategy<Value = [i64; 2]> {
    (-500_000i64..=500_000i64, -500_000i64..=500_000i64).prop_map(|(x, y)| [x, y])
}

fn dxf_bulge_value() -> impl Strategy<Value = f64> {
    prop_oneof![
        1 => Just(0.0f64),
        1 => Just(1.0f64),
        1 => Just(-1.0f64),
        1 => Just(2.0f64),
        1 => Just(-2.0f64),
        1 => Just(10.0f64),
        1 => Just(-10.0f64),
        1 => Just(1.0e12f64),
        1 => Just(-1.0e12f64),
        4 => -5.0f64..=5.0f64,
        2 => -0.05f64..=0.05f64,
    ]
}

fn dxf_bulge_opt() -> impl Strategy<Value = Option<f64>> {
    prop::option::weighted(0.2, dxf_bulge_value())
}

#[derive(Clone, Debug)]
struct GenPolyline {
    layer: String,
    points_um: Vec<[i64; 2]>,
    bulges: Vec<Option<f64>>,
    closed: bool,
}

#[derive(Clone, Debug)]
struct GenEllipse {
    layer: String,
    center_um: [i64; 2],
    major_vec_um: [i64; 2],
    ratio: f64,
    /// `None` omits DXF codes 41/42 (DXF defaults: start 0, end 2*pi -> full ellipse).
    start_end_rad: Option<(f64, f64)>,
}

#[derive(Clone, Debug)]
enum GenItem {
    Poly(GenPolyline),
    Ell(GenEllipse),
}

fn gen_polyline() -> impl Strategy<Value = GenPolyline> {
    (layer(), 2usize..=8, any::<bool>())
        .prop_flat_map(|(layer, n, closed)| {
            let pts = prop::collection::vec(dxf_um_point(), n..=n);
            let bulges = prop::collection::vec(dxf_bulge_opt(), n..=n);
            (pts, bulges, Just(layer), Just(closed))
        })
        .prop_filter_map(
            "DXF LWPOLYLINE needs distinct consecutive vertices and >= 3 when closed",
            |(points_um, bulges, layer, closed)| {
                if closed && points_um.len() < 3 {
                    return None;
                }
                let n = points_um.len();
                for i in 0..n {
                    if i + 1 < n && points_um[i] == points_um[i + 1] {
                        return None;
                    }
                    if closed && i + 1 == n && points_um[i] == points_um[0] {
                        return None;
                    }
                }
                Some(GenPolyline {
                    layer,
                    points_um,
                    bulges,
                    closed,
                })
            },
        )
}

fn gen_ellipse() -> impl Strategy<Value = GenEllipse> {
    (
        layer(),
        dxf_um_point(),
        (-200_000i64..=200_000i64, -200_000i64..=200_000i64),
        prop_oneof![Just(1.0f64), 0.2f64..=1.0f64],
        prop_oneof![
            3 => Just(None),
            1 => Just(Some((0.0f64, 0.0f64))),
            1 => Just(Some((0.0f64, std::f64::consts::TAU))),
            6 => (-6.0f64..=6.0f64, -6.0f64..=6.0f64).prop_map(Some),
        ],
    )
    .prop_filter_map(
        "non-zero major-axis vector with major radius >= 1 mm",
        |(layer, center_um, major_vec_um, ratio, start_end_rad)| {
            let major_vec_um = [major_vec_um.0, major_vec_um.1];
            let len = (major_vec_um[0] as f64).hypot(major_vec_um[1] as f64);
            if len < 1000.0 {
                return None;
            }
            Some(GenEllipse {
                layer,
                center_um,
                major_vec_um,
                ratio,
                start_end_rad,
            })
        },
    )
}

fn gen_item() -> impl Strategy<Value = GenItem> {
    prop_oneof![
        3 => gen_polyline().prop_map(GenItem::Poly),
        2 => gen_ellipse().prop_map(GenItem::Ell),
    ]
}

fn render_dxf_item(item: &GenItem) -> String {
    match item {
        GenItem::Poly(p) => {
            let mut s = format!(
                "0\nLWPOLYLINE\n8\n{}\n90\n{}\n70\n{}\n",
                p.layer,
                p.points_um.len(),
                if p.closed { 1 } else { 0 }
            );
            for (pt, bulge) in p.points_um.iter().zip(p.bulges.iter()) {
                s.push_str(&format!(
                    "10\n{}\n20\n{}\n",
                    mm_f64_from_um(pt[0]),
                    mm_f64_from_um(pt[1])
                ));
                if let Some(b) = bulge {
                    s.push_str(&format!("42\n{b}\n"));
                }
            }
            s
        }
        GenItem::Ell(e) => {
            let mut s = format!(
                "0\nELLIPSE\n8\n{}\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n40\n{}",
                e.layer,
                mm_f64_from_um(e.center_um[0]),
                mm_f64_from_um(e.center_um[1]),
                mm_f64_from_um(e.major_vec_um[0]),
                mm_f64_from_um(e.major_vec_um[1]),
                e.ratio
            );
            if let Some((start, end)) = e.start_end_rad {
                s.push_str(&format!("\n41\n{start}\n42\n{end}"));
            }
            s.push('\n');
            s
        }
    }
}

fn wrap_dxf(body: &str) -> Vec<u8> {
    format!("0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n").into_bytes()
}

/// Contract: theta = 4*atan(b) in millidegrees, rounded; `|theta| < 360000` (saturated values
/// clamp to +/-359999).
fn expected_bulge_mdeg(b: f64) -> i64 {
    if b == 0.0 {
        return 0;
    }
    let mdeg = (4.0 * b.atan()).to_degrees() * 1000.0;
    (mdeg.round() as i64).clamp(-359_999, 359_999)
}

fn angle_diff_mdeg(a: i64, b: i64, period: i64) -> i64 {
    let d = (a - b).rem_euclid(period);
    d.min(period - d)
}

/// Contract: ELLIPSE 41/42 are CCW parametric radians; end <= start wraps by +360 degrees;
/// equal parameters (including DXF's 0..2pi full ellipse) give a full sweep 360000.
fn expected_ellipse_angles(start_rad: f64, end_rad: f64) -> (i64, i64) {
    let to_mdeg = |r: f64| -> i64 {
        let raw = (r * (180.0 / std::f64::consts::PI) * 1000.0).round() as i64;
        raw.rem_euclid(360_000)
    };
    let start = to_mdeg(start_rad);
    let end = to_mdeg(end_rad);
    let mut sweep = end - start;
    if sweep <= 0 {
        sweep += 360_000;
    }
    (start, sweep)
}

fn expected_rotation_mdeg(major_vec_um: [i64; 2]) -> i64 {
    let deg = (major_vec_um[1] as f64)
        .atan2(major_vec_um[0] as f64)
        .to_degrees();
    ((deg * 1000.0).round() as i64).rem_euclid(360_000)
}

fn assert_typed_dxf_error(bytes: &[u8]) -> Result<(), TestCaseError> {
    match parse_dxf(bytes, "malformed.dxf", &DxfOptions::default()) {
        Err(SenseError::Dxf(msg)) => {
            prop_assert!(!msg.is_empty(), "typed DXF error should carry a reason");
            Ok(())
        }
        other => Err(TestCaseError::fail(format!(
            "expected typed Dxf error, got {:?}",
            other
        ))),
    }
}

proptest! {
    #![proptest_config(cfg(40))]

    #[test]
    fn dxf_random_lwpolyline_and_ellipse_mapping(items in prop::collection::vec(gen_item(), 1..=4)) {
        let mut body = String::new();
        for item in &items {
            body.push_str(&render_dxf_item(item));
        }
        let bytes = wrap_dxf(&body);
        let opts = DxfOptions::default(); // mm -> *1000 um

        let d1 = parse_dxf(&bytes, "prop.dxf", &opts).unwrap();
        let d2 = parse_dxf(&bytes, "prop.dxf", &opts).unwrap();
        prop_assert_eq!(&d1, &d2);
        prop_assert_eq!(d1.to_json().unwrap(), d2.to_json().unwrap());
        prop_assert_eq!(d1.schema.as_str(), "scarpa.sensed/1");
        prop_assert_eq!(d1.source.kind, SourceKind::Dxf);
        prop_assert_eq!(d1.entities.len(), items.len(), "entity count");

        for (idx, (ent, item)) in d1.entities.iter().zip(items.iter()).enumerate() {
            prop_assert_eq!(ent.sensed_id.as_str(), format!("s{}", idx + 1));
            match item {
                GenItem::Poly(p) => {
                    prop_assert_eq!(ent.kind, EntityKind::Polyline);
                    prop_assert_eq!(ent.layer.as_str(), p.layer.as_str());
                    prop_assert_eq!(ent.closed, Some(p.closed));
                    prop_assert_eq!(ent.points_um.as_ref(), Some(&p.points_um));
                    prop_assert!(ent.a_um.is_none() && ent.center_um.is_none() && ent.control_points_um.is_none());

                    let expected: Vec<i64> = p
                        .bulges
                        .iter()
                        .map(|b| expected_bulge_mdeg(b.unwrap_or(0.0)))
                        .collect();
                    prop_assert!(expected.iter().all(|v| v.abs() < 360_000));
                    if expected.iter().all(|&v| v == 0) {
                        prop_assert!(ent.bulges_mdeg.is_none(), "all-straight polyline must omit bulges_mdeg");
                    } else {
                        let got = ent
                            .bulges_mdeg
                            .as_ref()
                            .ok_or_else(|| TestCaseError::fail("expected bulges_mdeg on curved polyline"))?;
                        prop_assert_eq!(got.len(), p.points_um.len());
                        for ((b, g), e) in p.bulges.iter().zip(got.iter()).zip(expected.iter()) {
                            prop_assert!(g.abs() < 360_000, "bulge {g} violates |angle| < 360000");
                            prop_assert!(
                                (g - e).abs() <= 1,
                                "bulge {:?}: got {g} mdeg, expected {e} +/- 1",
                                b
                            );
                            match b {
                                Some(v) if *v == 1.0 => prop_assert_eq!(*g, 180_000),
                                Some(v) if *v == -1.0 => prop_assert_eq!(*g, -180_000),
                                Some(v) if *v == 0.0 => prop_assert_eq!(*g, 0),
                                _ => {}
                            }
                        }
                    }
                    prop_assert_eq!(ent.residual_um, 0.0);
                    prop_assert_eq!(ent.confidence, 1.0);
                }
                GenItem::Ell(e) => {
                    prop_assert_eq!(ent.kind, EntityKind::Ellipse);
                    prop_assert_eq!(ent.layer.as_str(), e.layer.as_str());
                    prop_assert_eq!(ent.center_um, Some(e.center_um));

                    let major_exp = ((e.major_vec_um[0] as f64).hypot(e.major_vec_um[1] as f64)).round() as i64;
                    let major = ent.major_radius_um.expect("major_radius_um present");
                    prop_assert!((major - major_exp).abs() <= 1, "major radius {major} vs expected {major_exp}");
                    prop_assert!(major > 0);

                    let minor = ent.minor_radius_um.expect("minor_radius_um present");
                    let minor_exp = ((major_exp as f64) * e.ratio).round() as i64;
                    prop_assert!((minor - minor_exp).abs() <= 2, "minor radius {minor} vs expected {minor_exp}");
                    prop_assert!(minor > 0, "minor radius must be positive");
                    prop_assert!(minor <= major, "minor radius {minor} exceeds major {major}");

                    let rot = ent.rotation_mdeg.expect("rotation_mdeg present");
                    prop_assert!((0..360_000).contains(&rot), "rotation {rot} not normalised");
                    let rot_exp = expected_rotation_mdeg(e.major_vec_um);
                    prop_assert!(
                        angle_diff_mdeg(rot, rot_exp, 360_000) <= 2,
                        "rotation {rot} vs expected {rot_exp} (major vector {:?})",
                        e.major_vec_um
                    );

                    let start = ent.start_mdeg.expect("start_mdeg present");
                    let sweep = ent.sweep_mdeg.expect("sweep_mdeg present");
                    let (start_exp, sweep_exp) = match e.start_end_rad {
                        Some((s, en)) => expected_ellipse_angles(s, en),
                        None => (0, 360_000),
                    };
                    prop_assert!((0..360_000).contains(&start), "start {start} not normalised");
                    prop_assert!(sweep > 0 && sweep <= 360_000, "sweep {sweep} out of contract range");
                    prop_assert!(
                        angle_diff_mdeg(start, start_exp, 360_000) <= 2,
                        "start {start} vs expected {start_exp}"
                    );
                    prop_assert!(
                        (sweep - sweep_exp).abs() <= 2,
                        "sweep {sweep} vs expected {sweep_exp} (params {:?})",
                        e.start_end_rad
                    );
                    if sweep_exp == 360_000 {
                        prop_assert_eq!(sweep, 360_000, "full ellipse sweep must be exactly 360000");
                    }
                    prop_assert_eq!(ent.residual_um, 0.0);
                    prop_assert_eq!(ent.confidence, 1.0);
                }
            }
        }
    }

    #[test]
    fn arbitrary_bytes_garbage_returns_typed_dxf_error(bytes in prop::collection::vec(any::<u8>(), 0..256)) {
        assert_typed_dxf_error(&bytes)?;
    }

    #[test]
    fn arbitrary_string_garbage_returns_typed_dxf_error(
        chars in prop::collection::vec(any::<char>(), 0..96)
    ) {
        let text: String = chars.into_iter().collect();
        assert_typed_dxf_error(text.as_bytes())?;
    }

    #[test]
    fn malformed_dxf_returns_typed_dxf_error(
        mutation in 0u8..12,
        x in -50_000i64..=50_000i64,
        y in -50_000i64..=50_000i64,
    ) {
        let xmm = mm_f64_from_um(x);
        let ymm = mm_f64_from_um(y);
        let bytes: Vec<u8> = match mutation {
            // odd number of group/value lines (dropped the EOF value line)
            0 => {
                let mut s = String::from_utf8(wrap_dxf(&format!(
                    "0\nLINE\n10\n{xmm}\n20\n{ymm}\n11\n1\n21\n1\n"
                ))).unwrap();
                s.truncate(s.len() - 4);
                s.into_bytes()
            }
            // non-integer group code
            1 => wrap_dxf("notacode\nSECTION\n2\nENTITIES\n"),
            // non-numeric coordinate
            2 => wrap_dxf(&format!(
                "0\nLINE\n10\nnot-a-number\n20\n{ymm}\n11\n1\n21\n1\n"
            )),
            // LWPOLYLINE declared count mismatch
            3 => wrap_dxf(&format!(
                "0\nLWPOLYLINE\n90\n3\n70\n0\n10\n{xmm}\n20\n{ymm}\n10\n1\n20\n1\n"
            )),
            // LWPOLYLINE single vertex
            4 => wrap_dxf(&format!("0\nLWPOLYLINE\n90\n1\n70\n0\n10\n{xmm}\n20\n{ymm}\n")),
            // LWPOLYLINE consecutive duplicate vertices
            5 => wrap_dxf(&format!(
                "0\nLWPOLYLINE\n90\n2\n70\n0\n10\n{xmm}\n20\n{ymm}\n10\n{xmm}\n20\n{ymm}\n"
            )),
            // zero-length LINE
            6 => wrap_dxf(&format!(
                "0\nLINE\n10\n{xmm}\n20\n{ymm}\n11\n{xmm}\n21\n{ymm}\n"
            )),
            // CIRCLE with zero radius
            7 => wrap_dxf(&format!("0\nCIRCLE\n10\n{xmm}\n20\n{ymm}\n40\n0\n")),
            // ELLIPSE ratio outside (0, 1]
            8 => wrap_dxf(&format!(
                "0\nELLIPSE\n10\n{xmm}\n20\n{ymm}\n11\n10\n21\n0\n40\n1.5\n"
            )),
            // ELLIPSE with zero major-axis vector
            9 => wrap_dxf(&format!(
                "0\nELLIPSE\n10\n{xmm}\n20\n{ymm}\n11\n0\n21\n0\n40\n0.5\n"
            )),
            // EOF inside ENTITIES (missing ENDSEC)
            10 => format!(
                "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n{xmm}\n20\n{ymm}\n11\n1\n21\n1\n0\nEOF\n"
            )
            .into_bytes(),
            // binary DXF / UTF-16 prefixes are refused
            _ => {
                if x.rem_euclid(2) == 0 {
                    b"AutoCAD Binary DXF\r\n\x1a\x00garbage".to_vec()
                } else {
                    vec![0xFF, 0xFE, b'0', 0, b'\n', 0, b'X', 0]
                }
            }
        };
        assert_typed_dxf_error(&bytes)?;
    }
}

// ---------------------------------------------------------------------------------------
// Geometry helper properties
// ---------------------------------------------------------------------------------------

fn convex_quad() -> impl Strategy<Value = [Pt; 4]> {
    (
        -800.0f64..=800.0,
        -800.0f64..=800.0,
        60.0f64..=400.0,
        prop::collection::vec(0.0f64..=std::f64::consts::TAU, 4..=4),
    )
        .prop_filter_map(
            "four well-separated angles form a convex quad",
            |(cx, cy, radius, mut angles)| {
                angles.sort_by(|a, b| a.partial_cmp(b).unwrap());
                for i in 0..4 {
                    let next = if i == 3 {
                        angles[0] + std::f64::consts::TAU
                    } else {
                        angles[i + 1]
                    };
                    if next - angles[i] < 0.25 {
                        return None;
                    }
                }
                Some(std::array::from_fn(|i| {
                    let a = angles[i];
                    Pt::new(cx + radius * a.cos(), cy + radius * a.sin())
                }))
            },
        )
}

fn float_points() -> impl Strategy<Value = Vec<Pt>> {
    prop::collection::vec(
        (-1000.0f64..=1000.0, -1000.0f64..=1000.0)
            .prop_map(|(x, y)| Pt::new(x, y)),
        2..=30,
    )
}

proptest! {
    #![proptest_config(cfg(48))]

    #[test]
    fn homography_maps_four_corners_and_inverts(
        w in 20.0f64..=300.0,
        h in 20.0f64..=300.0,
        dst in convex_quad(),
        t in 0.0f64..=1.0,
        u in 0.0f64..=1.0,
    ) {
        let src = [
            Pt::new(0.0, 0.0),
            Pt::new(w, 0.0),
            Pt::new(w, h),
            Pt::new(0.0, h),
        ];
        let scale = dst
            .iter()
            .map(|p| p.x.abs().max(p.y.abs()))
            .fold(1.0f64, f64::max);
        let tol = 1e-5 * scale;
        let hmat = homography_from_quads(src, dst)
            .ok_or_else(|| TestCaseError::fail(format!("valid quads should have a homography: {dst:?}")))?;
        for i in 0..4 {
            let q = homography_apply(&hmat, src[i])
                .ok_or_else(|| TestCaseError::fail(format!("corner {i} projected to infinity")))?;
            prop_assert!(
                dist(q, dst[i]) <= tol,
                "corner {i}: mapped to {q:?}, expected {:?} (dist {}, tol {})",
                dst[i],
                dist(q, dst[i]),
                tol
            );
        }
        let inv = homography_invert(&hmat)
            .ok_or_else(|| TestCaseError::fail("invertible homography had no inverse"))?;
        let p = Pt::new(t * w, u * h);
        let q = homography_apply(&hmat, p).unwrap();
        let r = homography_apply(&inv, q).unwrap();
        prop_assert!(
            dist(r, p) <= tol,
            "inverse round-trip: {p:?} -> {q:?} -> {r:?} (dist {}, tol {})",
            dist(r, p),
            tol
        );
    }

    #[test]
    fn rdp_preserves_endpoints_order_and_eps_bound(
        pts in float_points(),
        eps in 0.0f64..=50.0,
    ) {
        let simplified = rdp(&pts, eps);
        prop_assert!(simplified.len() >= 2 && simplified.len() <= pts.len());
        prop_assert_eq!(simplified.first(), pts.first());
        prop_assert_eq!(simplified.last(), pts.last());

        // Output is an ordered subsequence of the input.
        let mut cursor = 0usize;
        for q in &simplified {
            let pos = pts[cursor..]
                .iter()
                .position(|p| p == q)
                .ok_or_else(|| TestCaseError::fail(format!("{q:?} is not an ordered input point")))?;
            cursor += pos + 1;
        }

        // Every discarded point lies within eps of the simplified polyline.
        for p in &pts {
            let d = simplified
                .windows(2)
                .map(|w| point_segment_distance(*p, w[0], w[1]))
                .fold(f64::INFINITY, f64::min);
            prop_assert!(
                d <= eps + 1e-7,
                "point {p:?} is {d} from the simplified polyline (eps {eps})"
            );
        }
    }

    #[test]
    fn convex_hull_contains_all_points(pts in float_points()) {
        let hull = convex_hull(&pts);
        let scale = pts
            .iter()
            .map(|p| p.x.abs().max(p.y.abs()))
            .fold(1.0f64, f64::max);
        let tol = 1e-7 * scale;
        match hull.len() {
            0 => {
                // >= 3 distinct collinear input points: convex_hull returns empty.
                let a = pts[0];
                let b = *pts.last().unwrap();
                prop_assert!(a.x != b.x || a.y != b.y);
                for p in &pts {
                    prop_assert!(point_line_distance(*p, a, b) <= tol);
                }
            }
            1 => {
                for p in &pts {
                    prop_assert!(dist(*p, hull[0]) <= tol);
                }
            }
            2 => {
                for p in &pts {
                    prop_assert!(point_line_distance(*p, hull[0], hull[1]) <= tol);
                }
            }
            _ => {
                let area = signed_area(&hull);
                prop_assert!(area > 0.0, "convex hull should be CCW with positive area, got {area}");
                // Convex: every turn is non-negative.
                for i in 0..hull.len() {
                    let a = hull[i];
                    let b = hull[(i + 1) % hull.len()];
                    let c = hull[(i + 2) % hull.len()];
                    let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
                    prop_assert!(cross >= -1e-9 * scale * scale, "non-convex turn {cross} at hull vertex {i}");
                }
                // Every input point is inside or on the CCW boundary.
                for p in &pts {
                    for i in 0..hull.len() {
                        let a = hull[i];
                        let b = hull[(i + 1) % hull.len()];
                        let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
                        prop_assert!(
                            cross >= -tol * (dist(a, b) + 1.0),
                            "point {p:?} lies outside hull edge {a:?}-{b:?} (cross {cross})"
                        );
                    }
                }
                // Hull vertices come from the input set.
                for h in &hull {
                    prop_assert!(pts.iter().any(|p| p == h), "hull vertex {h:?} not in input");
                }
            }
        }
    }
}
