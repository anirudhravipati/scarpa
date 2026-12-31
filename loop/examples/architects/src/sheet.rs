//! Paper-space sheet model for the architect studies.
//!
//! All authoring is in paper millimetres with origin at the bottom-left of an
//! A3 sheet (420 x 297 mm), +X right, +Y up. Coordinates are converted to
//! integer micrometres on emission. Entities are bucketed by layer so the
//! sensed JSON always presents layers in one fixed order regardless of the
//! order the study draws them:
//! `walls, partitions, openings, water, furniture, grid, notes`.
//!
//! The SVG renderer paints its own title/register band across the bottom
//! 84 px (about 22.2 mm) of the page, so every authored sheet element sits
//! above y = 24 mm.

use serde_json::{json, Value};

pub const PAPER_W_UM: i64 = 420_000;
pub const PAPER_H_UM: i64 = 297_000;

/// Layer order used both for the sensed JSON and the layer legend.
pub const LAYERS: [&str; 7] = [
    "walls",
    "partitions",
    "openings",
    "water",
    "furniture",
    "grid",
    "notes",
];

pub const LAYER_ROLES: [(&str, &str); 7] = [
    ("walls", "walls, piers, kerbs, parapets"),
    ("partitions", "screens, pods, ramp, stage"),
    ("openings", "doors, glazing, portals, wells"),
    ("water", "pools, channels, basins"),
    ("furniture", "furniture, trees, benches"),
    ("grid", "setting-out axes, modules, pattern"),
    ("notes", "labels, title block, register"),
];

/// Millimetres to micrometres (integer, half-away rounding).
pub fn um(mm: f64) -> i64 {
    (mm * 1000.0).round() as i64
}

/// Degrees to millidegrees (integer, half-away rounding).
pub fn mdeg(deg: f64) -> i64 {
    (deg * 1000.0).round() as i64
}

/// Point at `r` mm from `origin`, `deg` degrees counter-clockwise from +X.
pub fn polar(origin: (f64, f64), r: f64, deg: f64) -> (f64, f64) {
    let a = deg.to_radians();
    (origin.0 + r * a.cos(), origin.1 + r * a.sin())
}

/// Rotate a point `deg` degrees counter-clockwise about `origin`.
pub fn rotate_about(p: (f64, f64), origin: (f64, f64), deg: f64) -> (f64, f64) {
    let a = deg.to_radians();
    let dx = p.0 - origin.0;
    let dy = p.1 - origin.1;
    (
        origin.0 + dx * a.cos() - dy * a.sin(),
        origin.1 + dx * a.sin() + dy * a.cos(),
    )
}

pub fn layer_index(layer: &str) -> usize {
    LAYERS
        .iter()
        .position(|l| *l == layer)
        .unwrap_or_else(|| panic!("unknown layer '{layer}'"))
}

fn pt(p: (f64, f64)) -> Vec<i64> {
    vec![um(p.0), um(p.1)]
}

/// Study metadata that fills the shared sheet furniture.
pub struct Meta<'a> {
    /// Two-digit study number, e.g. "01".
    pub number: &'a str,
    /// Plan slug, also the plan name and file stem.
    pub slug: &'a str,
    /// Architect surname + given name used in the honesty title.
    pub architect: &'a str,
    /// Short surname for the title block heading.
    pub short: &'a str,
    /// One-line theme placed under the title.
    pub theme: &'a str,
    /// Study-note lines for the right column (max 6, each <= 44 chars).
    pub notes: &'a [&'a str],
}

#[derive(Clone, Debug)]
pub struct Sheet {
    plan_name: String,
    buckets: Vec<Vec<Value>>,
    next_id: usize,
}

impl Sheet {
    pub fn new(plan_name: &str) -> Sheet {
        Sheet {
            plan_name: plan_name.to_string(),
            buckets: vec![Vec::new(); LAYERS.len()],
            next_id: 1,
        }
    }

    fn push(&mut self, layer: &str, entity: Value) -> &mut Sheet {
        let idx = layer_index(layer);
        self.buckets[idx].push(entity);
        self.next_id += 1;
        self
    }

    // ------------------------------------------------------- primitives ---

    pub fn line(&mut self, layer: &str, a: (f64, f64), b: (f64, f64)) -> &mut Sheet {
        let id = format!("s{}", self.next_id);
        self.push(
            layer,
            json!({
                "sensed_id": id,
                "kind": "line",
                "layer": layer,
                "a_um": pt(a),
                "b_um": pt(b),
                "residual_um": 0.0,
                "confidence": 1.0,
            }),
        )
    }

    pub fn poly(&mut self, layer: &str, points: &[(f64, f64)], closed: bool) -> &mut Sheet {
        let id = format!("s{}", self.next_id);
        let pts: Vec<Vec<i64>> = points.iter().map(|p| pt(*p)).collect();
        self.push(
            layer,
            json!({
                "sensed_id": id,
                "kind": "polyline",
                "layer": layer,
                "points_um": pts,
                "closed": closed,
                "residual_um": 0.0,
                "confidence": 1.0,
            }),
        )
    }

    /// Closed rectangular polyline.
    pub fn rect(&mut self, layer: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> &mut Sheet {
        self.poly(
            layer,
            &[(x1, y1), (x2, y1), (x2, y2), (x1, y2)],
            true,
        )
    }

    /// Closed polyline band of thickness `t` mm around the segment a -> b.
    pub fn band(&mut self, layer: &str, a: (f64, f64), b: (f64, f64), t: f64) -> &mut Sheet {
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let len = (dx * dx + dy * dy).sqrt();
        assert!(len > 0.0, "band needs a non-degenerate segment");
        let nx = -dy / len * (t / 2.0);
        let ny = dx / len * (t / 2.0);
        self.poly(
            layer,
            &[
                (a.0 + nx, a.1 + ny),
                (b.0 + nx, b.1 + ny),
                (b.0 - nx, b.1 - ny),
                (a.0 - nx, a.1 - ny),
            ],
            true,
        )
    }

    /// Horizontal wall band centred on y = yc, thickness t.
    pub fn hwall(&mut self, x1: f64, x2: f64, yc: f64, t: f64) -> &mut Sheet {
        self.band("walls", (x1, yc), (x2, yc), t)
    }

    /// Vertical wall band centred on x = xc, thickness t.
    pub fn vwall(&mut self, xc: f64, y1: f64, y2: f64, t: f64) -> &mut Sheet {
        self.band("walls", (xc, y1), (xc, y2), t)
    }

    pub fn arc(
        &mut self,
        layer: &str,
        center: (f64, f64),
        radius_mm: f64,
        start_deg: f64,
        sweep_deg: f64,
    ) -> &mut Sheet {
        assert!(radius_mm > 0.0, "arc radius must be positive");
        assert!(
            sweep_deg != 0.0 && sweep_deg.abs() < 360.0,
            "arc sweep must be nonzero and under a full turn"
        );
        let id = format!("s{}", self.next_id);
        self.push(
            layer,
            json!({
                "sensed_id": id,
                "kind": "arc",
                "layer": layer,
                "center_um": pt(center),
                "radius_um": um(radius_mm),
                "start_mdeg": mdeg(start_deg),
                "sweep_mdeg": mdeg(sweep_deg),
                "residual_um": 0.0,
                "confidence": 1.0,
            }),
        )
    }

    pub fn circle(&mut self, layer: &str, center: (f64, f64), radius_mm: f64) -> &mut Sheet {
        assert!(radius_mm > 0.0, "circle radius must be positive");
        let id = format!("s{}", self.next_id);
        self.push(
            layer,
            json!({
                "sensed_id": id,
                "kind": "circle",
                "layer": layer,
                "center_um": pt(center),
                "radius_um": um(radius_mm),
                "residual_um": 0.0,
                "confidence": 1.0,
            }),
        )
    }

    /// Curved wall band between two concentric arcs plus radial end caps.
    pub fn arc_band(
        &mut self,
        layer: &str,
        center: (f64, f64),
        r_in: f64,
        r_out: f64,
        start_deg: f64,
        sweep_deg: f64,
    ) -> &mut Sheet {
        assert!(r_in > 0.0 && r_out > r_in, "arc band radii must be ordered");
        assert!(
            sweep_deg != 0.0 && sweep_deg.abs() < 360.0,
            "arc band sweep must be nonzero and under a full turn"
        );
        self.arc(layer, center, r_out, start_deg, sweep_deg);
        self.arc(layer, center, r_in, start_deg, sweep_deg);
        let s = polar(center, r_in, start_deg);
        let s2 = polar(center, r_out, start_deg);
        let e = polar(center, r_in, start_deg + sweep_deg);
        let e2 = polar(center, r_out, start_deg + sweep_deg);
        self.line(layer, s, s2);
        self.line(layer, e, e2);
        self
    }

    pub fn text(&mut self, layer: &str, pos: (f64, f64), height_mm: f64, s: &str) -> &mut Sheet {
        self.text_rot(layer, pos, height_mm, 0.0, s)
    }

    pub fn text_rot(
        &mut self,
        layer: &str,
        pos: (f64, f64),
        height_mm: f64,
        rotation_deg: f64,
        s: &str,
    ) -> &mut Sheet {
        assert!(height_mm > 0.0, "text height must be positive");
        assert!(!s.is_empty(), "text must be nonempty");
        let id = format!("s{}", self.next_id);
        self.push(
            layer,
            json!({
                "sensed_id": id,
                "kind": "text",
                "layer": layer,
                "position_um": pt(pos),
                "height_um": um(height_mm),
                "rotation_mdeg": mdeg(rotation_deg),
                "text": s,
                "residual_um": 0.0,
                "confidence": 1.0,
            }),
        )
    }

    /// Approximate text width in paper mm (sans-serif average advance).
    pub fn text_width_mm(height_mm: f64, s: &str) -> f64 {
        s.chars().count() as f64 * height_mm * 0.545
    }

    /// Text centred on `center` using the approximate sans-serif advance.
    pub fn text_c(&mut self, layer: &str, center: (f64, f64), height_mm: f64, s: &str) -> &mut Sheet {
        let w = Self::text_width_mm(height_mm, s);
        self.text(
            layer,
            (center.0 - w / 2.0, center.1 - height_mm * 0.35),
            height_mm,
            s,
        )
    }

    /// Text whose baseline starts at `start`, rotated by `rotation_deg`.
    pub fn text_rot_c(
        &mut self,
        layer: &str,
        start: (f64, f64),
        height_mm: f64,
        rotation_deg: f64,
        s: &str,
    ) -> &mut Sheet {
        self.text_rot(layer, start, height_mm, rotation_deg, s)
    }

    // ----------------------------------------------------- sheet furniture ---

    pub fn honesty_title(architect: &str) -> String {
        format!(
            "Nominal study in the manner of {architect} — original authored geometry, not a survey, not the architect's drawing"
        )
    }

    pub fn register_core(derived: u64) -> String {
        format!("FACTS 0 / DERIVED {derived} / ESTIMATES 0 / PROPOSED 0")
    }

    /// Add the shared sheet frame, honesty header, scale bar, title block,
    /// register and study notes. Called once at the end of each study build.
    pub fn finish(mut self, meta: &Meta, derived: u64) -> Sheet {
        let notes_h = 2.25_f64;
        let note_w = |h: f64, s: &str| Sheet::text_width_mm(h, s);

        // ---- sheet frame and header ----
        self.rect("notes", 8.0, 24.5, 412.0, 290.0);
        let title = Sheet::honesty_title(meta.architect);
        assert!(
            note_w(4.3, &title) < 392.0,
            "honesty title is too wide for the sheet: {} mm",
            note_w(4.3, &title)
        );
        self.text("notes", (14.0, 281.2), 4.3, &title);
        let subtitle = format!("STUDY {} / 06 · {} · {}", meta.number, meta.short, meta.theme);
        assert!(
            note_w(2.5, &subtitle) < 392.0,
            "subtitle is too wide for the sheet: {} mm",
            note_w(2.5, &subtitle)
        );
        self.text("notes", (14.0, 276.2), 2.5, &subtitle);
        self.line("notes", (14.0, 273.6), (406.0, 273.6));

        // ---- right column: study notes, layers, register limits, status ----
        let rx = 350.0;
        let rx2 = 406.0;
        let mut y = 268.2;
        self.text("notes", (rx, y), 3.0, "STUDY NOTES");
        self.line("notes", (rx, y - 1.8), (rx2, y - 1.8));
        y -= 6.4;
        for line in meta.notes {
            assert!(
                note_w(notes_h, line) < rx2 - rx,
                "study note line too wide ({} mm): {line}",
                note_w(notes_h, line)
            );
            self.text("notes", (rx, y), notes_h, line);
            y -= 4.35;
        }

        // layers key
        y = 231.6;
        self.text("notes", (rx, y), 3.0, "LAYERS");
        self.line("notes", (rx, y - 1.8), (rx2, y - 1.8));
        y -= 6.4;
        for (name, role) in LAYER_ROLES.iter() {
            let line = format!("{name} — {role}");
            assert!(
                note_w(2.2, &line) < rx2 - rx,
                "layer legend line too wide ({} mm): {line}",
                note_w(2.2, &line)
            );
            self.text("notes", (rx, y), 2.2, &line);
            y -= 4.0;
        }

        // register and claim limits
        y = 192.0;
        self.text("notes", (rx, y), 3.0, "REGISTER & CLAIM LIMITS");
        self.line("notes", (rx, y - 1.8), (rx2, y - 1.8));
        y -= 6.4;
        let reg_lines = [
            "FACTS 0: nothing measured or surveyed.".to_string(),
            format!("DERIVED {derived}: lengths, areas and hits."),
            "ESTIMATES 0: no fitted or fuzzy data.".to_string(),
            "PROPOSED 0: every entity is confirmed.".to_string(),
            "Not claimed: semantic labels, material".to_string(),
            "properties, code compliance, real sizes.".to_string(),
            "Scale 1:100 is the sheet's nominal".to_string(),
            "paper-space convention only.".to_string(),
        ];
        for line in &reg_lines {
            assert!(
                note_w(2.2, line) < rx2 - rx,
                "register line too wide ({} mm): {line}",
                note_w(2.2, line)
            );
            self.text("notes", (rx, y), 2.2, line);
            y -= 4.15;
        }

        // status block
        y = 146.0;
        self.text("notes", (rx, y), 3.0, "STATUS");
        self.line("notes", (rx, y - 1.8), (rx2, y - 1.8));
        y -= 6.4;
        let status_lines = [
            "Authored directly as paper geometry.",
            "Nominal 1:100 paper-space study.",
            "No real building is depicted and no",
            "dimensions were taken from one.",
            "Register and report come from the",
            "built scarpa-loop CLI, not by hand.",
            "Model space at true size comes later.",
        ];
        for line in status_lines {
            assert!(
                note_w(2.2, line) < rx2 - rx,
                "status line too wide ({} mm): {line}",
                note_w(2.2, line)
            );
            self.text("notes", (rx, y), 2.2, line);
            y -= 4.15;
        }

        // ---- bottom-left: scale bar and conventions ----
        self.text(
            "notes",
            (18.0, 49.6),
            2.3,
            "GRAPHIC SCALE 1:100 — 1 mm paper = 100 mm real (implied)",
        );
        // 50 mm bar = 5 m at 1:100; ticks every 5 mm (0.5 m)
        self.line("notes", (18.0, 42.0), (68.0, 42.0));
        for i in 0..=10 {
            let x = 18.0 + i as f64 * 5.0;
            let major = i % 2 == 0;
            let top = if major { 45.6 } else { 43.8 };
            self.line("notes", (x, 40.6), (x, top));
        }
        for m in 0..=5 {
            let x = 18.0 + m as f64 * 10.0;
            self.text_c("notes", (x, 37.6), 2.2, &format!("{m}"));
        }
        self.text("notes", (72.0, 37.6), 2.2, "metres (real, implied at 1:100)");
        let conventions = "CONVENTIONS: closed polyline bands = walls & kerbs · arcs = door swings, vaults & curved screens · circles = columns, basins, trees & bubbles · bubbles = setting-out grid";
        assert!(
            note_w(2.15, conventions) < 228.0,
            "conventions line too wide: {} mm",
            note_w(2.15, conventions)
        );
        self.text("notes", (18.0, 31.6), 2.15, conventions);

        // ---- title block, bottom right ----
        self.rect("notes", 250.0, 27.0, 406.0, 60.0);
        self.line("notes", (250.0, 47.4), (406.0, 47.4));
        self.line("notes", (250.0, 36.6), (406.0, 36.6));
        self.line("notes", (360.0, 27.0), (360.0, 60.0));

        let tb1 = format!("NOMINAL STUDY — {}", meta.short.to_uppercase());
        assert!(note_w(3.3, &tb1) < 102.0, "title block heading too wide");
        self.text("notes", (254.0, 54.8), 3.3, &tb1);
        let tb2 = "Original authored geometry · not a survey · not the architect's drawing";
        assert!(note_w(2.15, tb2) < 102.0, "title block line too wide");
        self.text("notes", (254.0, 50.2), 2.15, tb2);

        let tb3 = format!("PLAN {} · A3 420x297 mm · paper-space study 1:100", meta.slug);
        assert!(
            note_w(2.05, &tb3) < 102.0,
            "title block plan line too wide ({} mm)",
            note_w(2.05, &tb3)
        );
        self.text("notes", (254.0, 43.7), 2.05, &tb3);
        let reg = format!("REGISTER  {}", Sheet::register_core(derived));
        assert!(
            note_w(2.55, &reg) < 102.0,
            "title block register line too wide ({} mm)",
            note_w(2.55, &reg)
        );
        self.text("notes", (254.0, 39.2), 2.55, &reg);

        let tb5 = "1:100 at A3 — 1 mm paper = 100 mm real (implied; paper space only)";
        assert!(
            note_w(2.05, tb5) < 102.0,
            "title block scale line too wide ({} mm)",
            note_w(2.05, tb5)
        );
        self.text("notes", (254.0, 32.8), 2.05, tb5);
        let tb6 = "No model-space geometry yet · nominal study, not for construction";
        assert!(
            note_w(1.95, tb6) < 102.0,
            "title block footer line too wide ({} mm)",
            note_w(1.95, tb6)
        );
        self.text("notes", (254.0, 29.1), 1.95, tb6);

        self.text("notes", (364.0, 55.2), 2.6, &format!("SHEET A-{}", meta.number));
        self.text("notes", (364.0, 51.4), 2.2, &format!("STUDY {} / 06", meta.number));
        self.text("notes", (364.0, 44.6), 2.1, "SCARPA PAPER LOOP");
        self.text("notes", (364.0, 41.0), 2.1, "examples/architects");
        self.text("notes", (364.0, 33.2), 2.3, "NOT A SURVEY");
        self.text("notes", (364.0, 28.9), 2.3, "NOT A TRACE");

        self
    }

    // ---------------------------------------------------------- emission ---

    /// `scarpa.sensed/1` JSON document for the whole authored sheet.
    pub fn to_sensed_json(&self, note: &str) -> Value {
        let mut entities: Vec<Value> = Vec::new();
        for bucket in &self.buckets {
            for e in bucket {
                entities.push(e.clone());
            }
        }
        json!({
            "schema": "scarpa.sensed/1",
            "source": {
                "kind": "synthetic",
                "name": self.plan_name,
                "sha256": ""
            },
            "paper": {
                "width_um": PAPER_W_UM,
                "height_um": PAPER_H_UM,
                "calibration": "known",
                "note": note
            },
            "entities": entities
        })
    }

    pub fn layer_count(&self, layer: &str) -> usize {
        self.buckets[layer_index(layer)].len()
    }

    pub fn entity_count(&self) -> usize {
        self.buckets.iter().map(|b| b.len()).sum()
    }

    pub fn all_entities(&self) -> Vec<&Value> {
        self.buckets.iter().flat_map(|b| b.iter()).collect()
    }
}
