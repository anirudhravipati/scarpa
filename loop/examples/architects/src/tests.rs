//! Unit checks for the six studies: determinism, sheet bounds, layer use,
//! entity kinds, mandatory honesty labels and basic geometry validity.

use crate::sheet::{Sheet, LAYERS};
use crate::{studies, SENSED_NOTE};
use serde_json::Value;

const MIN_X: i64 = 8_000;
const MAX_X: i64 = 412_000;
const MIN_Y: i64 = 24_500;
const MAX_Y: i64 = 290_000;

fn build_json(slug: &str, derived: u64) -> Value {
    let study = studies()
        .into_iter()
        .find(|s| s.slug == slug)
        .unwrap_or_else(|| panic!("unknown study {slug}"));
    (study.build)(Some(derived)).to_sensed_json(SENSED_NOTE)
}

fn as_i64(v: &Value, key: &str) -> i64 {
    v.get(key)
        .and_then(|x| x.as_i64())
        .unwrap_or_else(|| panic!("missing integer key {key} in {v}"))
}

fn point(v: &Value, key: &str) -> (i64, i64) {
    let arr = v
        .get(key)
        .and_then(|x| x.as_array())
        .unwrap_or_else(|| panic!("missing point key {key} in {v}"));
    assert_eq!(arr.len(), 2, "{key} must be 2D");
    (
        arr[0].as_i64().expect("x integer"),
        arr[1].as_i64().expect("y integer"),
    )
}

fn check_inside(p: (i64, i64), what: &str) {
    assert!(
        p.0 >= MIN_X && p.0 <= MAX_X && p.1 >= MIN_Y && p.1 <= MAX_Y,
        "{what} point {p:?} is outside the sheet frame"
    );
}

#[test]
fn six_studies_with_distinct_slugs_and_architects() {
    let list = studies();
    assert_eq!(list.len(), 6);
    for (i, a) in list.iter().enumerate() {
        for b in list.iter().skip(i + 1) {
            assert_ne!(a.slug, b.slug);
            assert_ne!(a.architect, b.architect);
        }
    }
    let slugs: Vec<&str> = list.iter().map(|s| s.slug).collect();
    assert_eq!(
        slugs,
        vec![
            "scarpa-jointed-threshold",
            "wright-hearth-court",
            "kahn-served-servant-square",
            "lecorbusier-free-plan-ramp",
            "aalto-fan-courtyard",
            "utzon-additive-courtyard",
        ]
    );
}

#[test]
fn builds_are_deterministic_and_honest() {
    for study in studies() {
        let a = (study.build)(Some(1234)).to_sensed_json(SENSED_NOTE);
        let b = (study.build)(Some(1234)).to_sensed_json(SENSED_NOTE);
        let ta = serde_json::to_string(&a).expect("serialize");
        let tb = serde_json::to_string(&b).expect("serialize");
        assert_eq!(ta, tb, "{} build is not deterministic", study.slug);

        // Asking for a different derived count must change only the register
        // text, never the entity count.
        let c = build_json(study.slug, 99);
        let count = |v: &Value| v["entities"].as_array().unwrap().len();
        assert_eq!(count(&a), count(&c), "{} entity count moved", study.slug);
        assert_ne!(ta, serde_json::to_string(&c).unwrap());

        assert_eq!(a["schema"], "scarpa.sensed/1");
        assert_eq!(a["source"]["name"], study.slug);
        assert_eq!(a["paper"]["width_um"], 420_000);
        assert_eq!(a["paper"]["height_um"], 297_000);
        let title = Sheet::honesty_title(study.architect);
        let texts: Vec<String> = a["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "text")
            .map(|e| e["text"].as_str().unwrap().to_string())
            .collect();
        assert!(
            texts.iter().any(|t| *t == title),
            "{} is missing the honesty title",
            study.slug
        );
        assert!(
            texts.iter().any(|t| t
                == "REGISTER  FACTS 0 / DERIVED 1234 / ESTIMATES 0 / PROPOSED 0"),
            "{} is missing the exact register line",
            study.slug
        );
        assert!(
            texts
                .iter()
                .any(|t| t.contains("A3 420x297 mm") && t.contains("paper-space study 1:100")),
            "{} is missing the paper-size / scale note",
            study.slug
        );
        assert!(
            texts.iter().any(|t| t.contains("1 mm paper = 100 mm real")),
            "{} is missing the 1:100 explanation",
            study.slug
        );
        assert!(
            texts.iter().any(|t| t.contains("not a survey")),
            "{} is missing the survey disclaimer",
            study.slug
        );
        assert!(
            texts.iter().any(|t| t.contains("not the architect's drawing")),
            "{} is missing the drawing disclaimer",
            study.slug
        );
        // Nothing may sit in the renderer's bottom title band.
        for t in &texts {
            assert!(!t.contains('\n') && !t.contains('\r'));
        }
    }
}

#[test]
fn entities_are_well_formed_and_inside_the_sheet() {
    for study in studies() {
        let doc = build_json(study.slug, 4321);
        let ents = doc["entities"].as_array().expect("entities array");
        assert!(ents.len() >= 120, "{} has only {} entities", study.slug, ents.len());

        let mut ids = std::collections::BTreeSet::new();
        let mut kinds = std::collections::BTreeSet::new();
        for e in ents {
            let id = e["sensed_id"].as_str().expect("sensed_id");
            assert!(ids.insert(id.to_string()), "duplicate sensed_id {id}");
            let kind = e["kind"].as_str().expect("kind");
            kinds.insert(kind.to_string());
            let layer = e["layer"].as_str().expect("layer");
            assert!(LAYERS.contains(&layer), "unknown layer {layer}");
            assert_eq!(e["residual_um"], 0.0);
            assert_eq!(e["confidence"], 1.0);
            match kind {
                "line" => {
                    let a = point(e, "a_um");
                    let b = point(e, "b_um");
                    check_inside(a, "line a");
                    check_inside(b, "line b");
                    assert_ne!(a, b, "{} has a degenerate line {id}", study.slug);
                }
                "polyline" => {
                    let pts = e["points_um"].as_array().expect("points_um");
                    assert!(pts.len() >= 2, "polyline needs 2+ points");
                    let closed = e["closed"].as_bool().expect("closed bool");
                    if closed {
                        assert!(pts.len() >= 3, "closed polyline needs 3+ points");
                        // non-zero area (shoelace) for every closed polyline
                        let mut area2: i128 = 0;
                        let xy: Vec<(i64, i64)> = pts
                            .iter()
                            .map(|p| (p[0].as_i64().unwrap(), p[1].as_i64().unwrap()))
                            .collect();
                        for i in 0..xy.len() {
                            let j = (i + 1) % xy.len();
                            area2 += xy[i].0 as i128 * xy[j].1 as i128
                                - xy[j].0 as i128 * xy[i].1 as i128;
                        }
                        assert_ne!(area2, 0, "{} has a zero-area closed polyline {id}", study.slug);
                    }
                    for p in pts {
                        check_inside(
                            (p[0].as_i64().unwrap(), p[1].as_i64().unwrap()),
                            "polyline point",
                        );
                    }
                }
                "arc" => {
                    let c = point(e, "center_um");
                    let r = as_i64(e, "radius_um");
                    assert!(r > 0);
                    let start = as_i64(e, "start_mdeg");
                    let sweep = as_i64(e, "sweep_mdeg");
                    assert!(sweep != 0 && sweep.abs() < 360_000);
                    // Sample the swept arc (not the whole support circle) and
                    // require every sampled point to lie inside the frame.
                    let steps = 72;
                    for i in 0..=steps {
                        let a = (start as f64 + sweep as f64 * i as f64 / steps as f64)
                            * std::f64::consts::PI
                            / 180_000.0;
                        let x = c.0 + (r as f64 * a.cos()).round() as i64;
                        let y = c.1 + (r as f64 * a.sin()).round() as i64;
                        check_inside((x, y), "arc sample");
                    }
                }
                "circle" => {
                    let c = point(e, "center_um");
                    let r = as_i64(e, "radius_um");
                    assert!(r > 0);
                    check_inside((c.0 - r, c.1 - r), "circle bbox min");
                    check_inside((c.0 + r, c.1 + r), "circle bbox max");
                }
                "text" => {
                    let p = point(e, "position_um");
                    check_inside(p, "text position");
                    let h = as_i64(e, "height_um");
                    assert!(h > 0);
                    let s = e["text"].as_str().expect("text");
                    assert!(!s.is_empty());
                    let estimated_right =
                        p.0 + (s.chars().count() as f64 * h as f64 * 0.62) as i64;
                    assert!(
                        estimated_right <= MAX_X,
                        "{} text overflows the frame on the right: {s}",
                        study.slug
                    );
                    assert!(p.1 + h <= MAX_Y + 1000, "{} text tops out: {s}", study.slug);
                }
                other => panic!("unexpected kind {other}"),
            }
        }
        for k in ["line", "polyline", "arc", "circle", "text"] {
            assert!(kinds.contains(k), "{} has no {k} entities", study.slug);
        }
        assert!(
            ents.iter().any(|e| e["kind"] == "polyline" && e["closed"] == true),
            "{} has no closed polylines",
            study.slug
        );
        // Every layer carries real content, not a token placeholder.
        let mut counts = std::collections::BTreeMap::new();
        for e in ents {
            *counts
                .entry(e["layer"].as_str().unwrap().to_string())
                .or_insert(0usize) += 1;
        }
        for layer in LAYERS {
            let n = counts.get(layer).copied().unwrap_or(0);
            assert!(n >= 3, "{} uses layer {layer} only {n} times", study.slug);
        }
    }
}

#[test]
fn studies_are_geometrically_distinct() {
    let docs: Vec<(String, String)> = studies()
        .iter()
        .map(|s| {
            (
                s.slug.to_string(),
                serde_json::to_string(&build_json(s.slug, 42)).unwrap(),
            )
        })
        .collect();
    for (i, a) in docs.iter().enumerate() {
        for b in docs.iter().skip(i + 1) {
            assert_ne!(a.1, b.1, "{} and {} produced identical sheets", a.0, b.0);
        }
    }
}

#[test]
fn layer_order_is_canonical() {
    // Entities are emitted in the fixed layer order regardless of drawing
    // order, so the plan's layer list is stable.
    let doc = build_json("scarpa-jointed-threshold", 1);
    let mut last = 0usize;
    for e in doc["entities"].as_array().unwrap() {
        let layer = e["layer"].as_str().unwrap();
        let idx = LAYERS.iter().position(|l| *l == layer).unwrap();
        assert!(idx >= last, "layer order went backwards at {layer}");
        last = idx;
    }
    // And the rendered plan body must stay above the renderer's bottom band.
    for study in studies() {
        let sheet: Sheet = (study.build)(Some(0));
        let doc = sheet.to_sensed_json(SENSED_NOTE);
        for e in doc["entities"].as_array().unwrap() {
            if e["kind"] == "text" {
                let p = point(e, "position_um");
                assert!(p.1 >= 26_000, "{} text sits in the bottom band: {p:?}", study.slug);
            }
        }
    }
}

#[test]
fn text_width_estimate_is_conservative() {
    // The right-column notes are width-checked inside Sheet::finish, which
    // every study exercises above. Here we confirm the budget itself: the
    // longest study-note lines still leave a margin inside the 56 mm column.
    for line in [
        "Fan hall radiates from the entrance hub.",
        "Every added module shares one full side.",
        "Courtyard holds a curved reflecting pool.",
    ] {
        let w = Sheet::text_width_mm(2.25, line);
        assert!(w < 54.0, "note line too close to the column edge: {w} mm");
    }
}
