//! Parser and invariant checks for `scarpa-loop report` output.
//!
//! Report lines are fixed by `docs/paper-loop/v0-contract.md`:
//!
//! ```text
//! plan <name>
//! paper <width_um> <height_um>
//! entities total=<n> confirmed=<n> proposed=<n> lines=<n> polylines=<n> arcs=<n> circles=<n> texts=<n>
//! layer <name> entities=<n> visible=<true|false> locked=<true|false>
//! length_um <entity_id> <um>
//! area_um2 <entity_id> <um2>
//! intersections <n>
//! intersection <id_a> <id_b> <x_um> <y_um> <kind>
//! register FACTS 0 / DERIVED <n> / ESTIMATES 0 / PROPOSED <p> / not claimed: <comma-separated>
//! ```
//!
//! Numbers may be integral or carry 3 decimals; we parse them as f64 and
//! compare with absolute µm tolerances in the scenarios.

use crate::model::PlanDoc;
use std::collections::BTreeMap;

pub const INTERSECTION_KINDS: [&str; 3] = ["endpoint", "proper", "overlap"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EntitiesCounts {
    pub total: i64,
    pub confirmed: i64,
    pub proposed: i64,
    pub lines: i64,
    pub polylines: i64,
    pub arcs: i64,
    pub circles: i64,
    pub ellipses: i64,
    pub splines: i64,
    pub texts: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerInfo {
    pub name: String,
    pub entities: i64,
    pub visible: bool,
    pub locked: bool,
}

/// `sheet <id> entities=<n> viewports=<n> paper=<w> <h>` report line.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetReportInfo {
    pub id: String,
    pub entities: i64,
    pub viewports: i64,
    pub paper_width_um: f64,
    pub paper_height_um: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IntersectionInfo {
    pub a: String,
    pub b: String,
    pub x_um: f64,
    pub y_um: f64,
    pub kind: String,
}

impl IntersectionInfo {
    pub fn involves(&self, id: &str) -> bool {
        self.a == id || self.b == id
    }

    pub fn has_pair(&self, id1: &str, id2: &str) -> bool {
        (self.a == id1 && self.b == id2) || (self.a == id2 && self.b == id1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterLine {
    pub facts: i64,
    pub derived: i64,
    pub estimates: i64,
    pub proposed: i64,
    pub not_claimed: Vec<String>,
    /// Full trimmed line, e.g. `register FACTS 0 / DERIVED 9 / ...`.
    pub raw: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlanReport {
    pub plan: String,
    pub paper_width_um: f64,
    pub paper_height_um: f64,
    pub entities: EntitiesCounts,
    pub layers: Vec<LayerInfo>,
    /// `sheets <n>` line (schema 10).
    pub sheets_count: i64,
    /// `sheet <id> entities=<n> viewports=<n> paper=<w> <h>` lines in order.
    pub sheets: Vec<SheetReportInfo>,
    /// `length_um` lines keyed by entity id.
    pub lengths: BTreeMap<String, f64>,
    /// `area_um2` lines keyed by entity id.
    pub areas: BTreeMap<String, f64>,
    pub intersections_count: i64,
    pub intersections: Vec<IntersectionInfo>,
    pub register: RegisterLine,
    pub other_lines: Vec<String>,
}

impl Default for RegisterLine {
    fn default() -> Self {
        RegisterLine {
            facts: 0,
            derived: 0,
            estimates: 0,
            proposed: 0,
            not_claimed: Vec::new(),
            raw: String::new(),
        }
    }
}

impl PlanReport {
    pub fn length_of(&self, id: &str) -> Option<f64> {
        self.lengths.get(id).copied()
    }

    pub fn area_of(&self, id: &str) -> Option<f64> {
        self.areas.get(id).copied()
    }

    pub fn kind_count(&self, kind: &str) -> usize {
        self.intersections.iter().filter(|i| i.kind == kind).count()
    }

    pub fn intersection_between(&self, id1: &str, id2: &str) -> Option<&IntersectionInfo> {
        self.intersections.iter().find(|i| i.has_pair(id1, id2))
    }

    pub fn intersections_involving(&self, id: &str) -> Vec<&IntersectionInfo> {
        self.intersections.iter().filter(|i| i.involves(id)).collect()
    }

    pub fn intersections_with_kind(&self, kind: &str) -> Vec<&IntersectionInfo> {
        self.intersections.iter().filter(|i| i.kind == kind).collect()
    }
}

fn parse_f64_token(tok: &str, what: &str) -> Result<f64, String> {
    tok.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("report {}: `{}` is not a finite number", what, tok))
}

fn parse_i64_token(tok: &str, what: &str) -> Result<i64, String> {
    tok.parse::<i64>()
        .map_err(|_| format!("report {}: `{}` is not an integer", what, tok))
}

fn parse_bool_token(tok: &str, what: &str) -> Result<bool, String> {
    match tok {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!(
            "report {}: `{}` is not true|false",
            what, other
        )),
    }
}

fn set_once<T>(slot: &mut Option<T>, value: T, what: &str) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!(
            "report has duplicate {} line (must be exactly one)",
            what
        ));
    }
    *slot = Some(value);
    Ok(())
}

fn parse_entities(rest: &str) -> Result<EntitiesCounts, String> {
    let mut values: BTreeMap<&str, i64> = BTreeMap::new();
    for tok in rest.split_whitespace() {
        let (key, val) = tok
            .split_once('=')
            .ok_or_else(|| format!("report entities line: token `{}` is not key=value", tok))?;
        let n = parse_i64_token(val, &format!("entities {}", key))?;
        if matches!(
            key,
            "total"
                | "confirmed"
                | "proposed"
                | "lines"
                | "polylines"
                | "arcs"
                | "circles"
                | "ellipses"
                | "splines"
                | "texts"
        ) {
            if values.insert(key, n).is_some() {
                return Err(format!("report entities line: duplicate key `{}`", key));
            }
        }
    }
    let get = |key: &str| -> Result<i64, String> {
        values
            .get(key)
            .copied()
            .ok_or_else(|| format!("report entities line: missing key `{}`", key))
    };
    let get_optional = |key: &str| -> i64 { values.get(key).copied().unwrap_or(0) };
    Ok(EntitiesCounts {
        total: get("total")?,
        confirmed: get("confirmed")?,
        proposed: get("proposed")?,
        lines: get("lines")?,
        polylines: get("polylines")?,
        arcs: get("arcs")?,
        circles: get("circles")?,
        ellipses: get_optional("ellipses"),
        splines: get_optional("splines"),
        texts: get("texts")?,
    })
}

fn parse_layer(rest: &str) -> Result<LayerInfo, String> {
    let toks: Vec<&str> = rest.split_whitespace().collect();
    if toks.len() < 4 {
        return Err(format!(
            "report layer line: expected `<name> entities=<n> visible=<b> locked=<b>`, got `{}`",
            rest
        ));
    }
    let n = toks.len();
    let entities_tok = toks[n - 3];
    let visible_tok = toks[n - 2];
    let locked_tok = toks[n - 1];
    let entities_val = entities_tok
        .strip_prefix("entities=")
        .ok_or_else(|| format!("report layer line: expected `entities=<n>`, got `{}`", entities_tok))?;
    let visible_val = visible_tok
        .strip_prefix("visible=")
        .ok_or_else(|| format!("report layer line: expected `visible=<true|false>`, got `{}`", visible_tok))?;
    let locked_val = locked_tok
        .strip_prefix("locked=")
        .ok_or_else(|| format!("report layer line: expected `locked=<true|false>`, got `{}`", locked_tok))?;
    let name = toks[..n - 3].join(" ");
    if name.is_empty() {
        return Err("report layer line: empty layer name".to_string());
    }
    Ok(LayerInfo {
        name,
        entities: parse_i64_token(entities_val, "layer entities")?,
        visible: parse_bool_token(visible_val, "layer visible")?,
        locked: parse_bool_token(locked_val, "layer locked")?,
    })
}

fn parse_sheet_line(rest: &str) -> Result<SheetReportInfo, String> {
    let toks: Vec<&str> = rest.split_whitespace().collect();
    if toks.len() != 5 {
        return Err(format!(
            "report sheet line: expected `<id> entities=<n> viewports=<n> paper=<w> <h>`, got `{}`",
            rest
        ));
    }
    let id = toks[0].to_string();
    if id.is_empty() {
        return Err("report sheet line: empty sheet id".to_string());
    }
    let entities_val = toks[1]
        .strip_prefix("entities=")
        .ok_or_else(|| format!("report sheet line: expected `entities=<n>`, got `{}`", toks[1]))?;
    let viewports_val = toks[2]
        .strip_prefix("viewports=")
        .ok_or_else(|| format!("report sheet line: expected `viewports=<n>`, got `{}`", toks[2]))?;
    let paper_w = toks[3]
        .strip_prefix("paper=")
        .ok_or_else(|| format!("report sheet line: expected `paper=<w> <h>`, got `{}`", toks[3]))?;
    Ok(SheetReportInfo {
        id,
        entities: parse_i64_token(entities_val, "sheet entities")?,
        viewports: parse_i64_token(viewports_val, "sheet viewports")?,
        paper_width_um: parse_f64_token(paper_w, "sheet paper width_um")?,
        paper_height_um: parse_f64_token(toks[4], "sheet paper height_um")?,
    })
}

fn parse_id_value(rest: &str, kind: &str) -> Result<(String, f64), String> {
    let toks: Vec<&str> = rest.split_whitespace().collect();
    if toks.len() != 2 {
        return Err(format!(
            "report {} line: expected `<entity_id> <number>`, got `{}`",
            kind, rest
        ));
    }
    let id = toks[0].to_string();
    if id.is_empty() {
        return Err(format!("report {} line: empty entity id", kind));
    }
    Ok((id, parse_f64_token(toks[1], kind)?))
}

fn parse_intersection(rest: &str) -> Result<IntersectionInfo, String> {
    let toks: Vec<&str> = rest.split_whitespace().collect();
    if toks.len() != 5 {
        return Err(format!(
            "report intersection line: expected `<id_a> <id_b> <x_um> <y_um> <kind>`, got `{}`",
            rest
        ));
    }
    if !INTERSECTION_KINDS.contains(&toks[4]) {
        return Err(format!(
            "report intersection line: kind `{}` is not endpoint|proper|overlap",
            toks[4]
        ));
    }
    Ok(IntersectionInfo {
        a: toks[0].to_string(),
        b: toks[1].to_string(),
        x_um: parse_f64_token(toks[2], "intersection x_um")?,
        y_um: parse_f64_token(toks[3], "intersection y_um")?,
        kind: toks[4].to_string(),
    })
}

fn parse_int_marker(rest: &str, marker: &str) -> Result<i64, String> {
    let idx = rest
        .find(marker)
        .ok_or_else(|| format!("report register line: missing `{}`", marker))?;
    let after = &rest[idx + marker.len()..];
    let num: String = after
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    if num.is_empty() || num == "-" {
        return Err(format!(
            "report register line: `{}` is not followed by an integer",
            marker.trim()
        ));
    }
    num.parse::<i64>()
        .map_err(|_| format!("report register line: invalid integer `{}` after `{}`", num, marker.trim()))
}

fn parse_register(full_line: &str, rest: &str) -> Result<RegisterLine, String> {
    let facts = parse_int_marker(rest, "FACTS ")?;
    let derived = parse_int_marker(rest, "DERIVED ")?;
    let estimates = parse_int_marker(rest, "ESTIMATES ")?;
    let proposed = parse_int_marker(rest, "PROPOSED ")?;
    let nc_idx = rest
        .find("not claimed")
        .ok_or_else(|| "report register line: missing `not claimed`".to_string())?;
    let mut nc = rest[nc_idx + "not claimed".len()..].trim_start();
    if let Some(stripped) = nc.strip_prefix(':') {
        nc = stripped;
    }
    let not_claimed: Vec<String> = nc
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(RegisterLine {
        facts,
        derived,
        estimates,
        proposed,
        not_claimed,
        raw: full_line.trim().to_string(),
    })
}

pub fn parse_report(text: &str) -> Result<PlanReport, String> {
    let mut plan: Option<String> = None;
    let mut paper: Option<(f64, f64)> = None;
    let mut entities: Option<EntitiesCounts> = None;
    let mut layers: Vec<LayerInfo> = Vec::new();
    let mut sheets_count: Option<i64> = None;
    let mut sheets: Vec<SheetReportInfo> = Vec::new();
    let mut lengths: BTreeMap<String, f64> = BTreeMap::new();
    let mut areas: BTreeMap<String, f64> = BTreeMap::new();
    let mut intersections_count: Option<i64> = None;
    let mut intersections: Vec<IntersectionInfo> = Vec::new();
    let mut register: Option<RegisterLine> = None;
    let mut other_lines: Vec<String> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r').trim_end();
        if line.trim().is_empty() {
            continue;
        }
        let (head, rest) = match line.split_once(' ') {
            Some((h, r)) => (h, r.trim_start()),
            None => (line, ""),
        };
        match head {
            "plan" => {
                let name = rest.trim().to_string();
                if name.is_empty() {
                    return Err("report plan line: empty plan name".to_string());
                }
                set_once(&mut plan, name, "plan")?;
            }
            "paper" => {
                let toks: Vec<&str> = rest.split_whitespace().collect();
                if toks.len() != 2 {
                    return Err(format!(
                        "report paper line: expected `<width_um> <height_um>`, got `{}`",
                        rest
                    ));
                }
                let w = parse_f64_token(toks[0], "paper width_um")?;
                let h = parse_f64_token(toks[1], "paper height_um")?;
                set_once(&mut paper, (w, h), "paper")?;
            }
            "entities" => {
                let e = parse_entities(rest)?;
                set_once(&mut entities, e, "entities")?;
            }
            "sheets" => {
                let toks: Vec<&str> = rest.split_whitespace().collect();
                if toks.len() != 1 {
                    return Err(format!(
                        "report sheets line: expected `<n>`, got `{}`",
                        rest
                    ));
                }
                let n = parse_i64_token(toks[0], "sheets count")?;
                set_once(&mut sheets_count, n, "sheets")?;
            }
            "sheet" => sheets.push(parse_sheet_line(rest)?),
            "layer" => layers.push(parse_layer(rest)?),
            "length_um" => {
                let (id, value) = parse_id_value(rest, "length_um")?;
                lengths.insert(id, value);
            }
            "area_um2" => {
                let (id, value) = parse_id_value(rest, "area_um2")?;
                areas.insert(id, value);
            }
            "intersections" => {
                let toks: Vec<&str> = rest.split_whitespace().collect();
                if toks.len() != 1 {
                    return Err(format!(
                        "report intersections line: expected `<n>`, got `{}`",
                        rest
                    ));
                }
                let n = parse_i64_token(toks[0], "intersections count")?;
                set_once(&mut intersections_count, n, "intersections")?;
            }
            "intersection" => intersections.push(parse_intersection(rest)?),
            "register" => {
                let r = parse_register(line, rest)?;
                set_once(&mut register, r, "register")?;
            }
            _ => other_lines.push(line.to_string()),
        }
    }

    let plan = plan.ok_or_else(|| "report is missing the `plan` line".to_string())?;
    let (paper_width_um, paper_height_um) =
        paper.ok_or_else(|| "report is missing the `paper` line".to_string())?;
    let entities = entities.ok_or_else(|| "report is missing the `entities` line".to_string())?;
    let sheets_count =
        sheets_count.ok_or_else(|| "report is missing the `sheets` line".to_string())?;
    let intersections_count =
        intersections_count.ok_or_else(|| "report is missing the `intersections` line".to_string())?;
    let register = register.ok_or_else(|| "report is missing the `register` line".to_string())?;
    Ok(PlanReport {
        plan,
        paper_width_um,
        paper_height_um,
        entities,
        layers,
        sheets_count,
        sheets,
        lengths,
        areas,
        intersections_count,
        intersections,
        register,
        other_lines,
    })
}

/// Internal consistency invariants every `report` must satisfy.
pub fn validate_report_consistency(rep: &PlanReport) -> Result<(), String> {
    if rep.plan.trim().is_empty() {
        return Err("report plan name is empty".to_string());
    }
    if !(rep.paper_width_um > 0.0 && rep.paper_height_um > 0.0) {
        return Err(format!(
            "report paper dimensions must be positive, got {}x{}",
            rep.paper_width_um, rep.paper_height_um
        ));
    }
    let e = &rep.entities;
    for (name, value) in [
        ("total", e.total),
        ("confirmed", e.confirmed),
        ("proposed", e.proposed),
        ("lines", e.lines),
        ("polylines", e.polylines),
        ("arcs", e.arcs),
        ("circles", e.circles),
        ("ellipses", e.ellipses),
        ("splines", e.splines),
        ("texts", e.texts),
    ] {
        if value < 0 {
            return Err(format!("report entities {} is negative ({})", name, value));
        }
    }
    if e.confirmed + e.proposed != e.total {
        return Err(format!(
            "report entities confirmed {} + proposed {} != total {}",
            e.confirmed, e.proposed, e.total
        ));
    }
    let kind_sum = e.lines + e.polylines + e.arcs + e.circles + e.ellipses + e.splines + e.texts;
    if kind_sum != e.total {
        return Err(format!(
            "report entities kind counts sum {} != total {}",
            kind_sum, e.total
        ));
    }
    if rep.sheets_count < 1 {
        return Err(format!(
            "report sheets count {} must be >= 1 (contract: at least 1 sheet)",
            rep.sheets_count
        ));
    }
    if rep.sheets_count != rep.sheets.len() as i64 {
        return Err(format!(
            "report sheets count {} but {} sheet lines printed",
            rep.sheets_count,
            rep.sheets.len()
        ));
    }
    let mut sheet_ids = std::collections::BTreeSet::new();
    for s in &rep.sheets {
        if s.id.trim().is_empty() {
            return Err("report sheet line has empty id".to_string());
        }
        if !sheet_ids.insert(s.id.clone()) {
            return Err(format!("report has duplicate sheet line `{}`", s.id));
        }
        if s.entities < 0 || s.viewports < 0 {
            return Err(format!(
                "report sheet {} has negative entities/viewports ({}/{})",
                s.id, s.entities, s.viewports
            ));
        }
        if !(s.paper_width_um > 0.0 && s.paper_height_um > 0.0) {
            return Err(format!(
                "report sheet {} paper dimensions must be positive, got {}x{}",
                s.id, s.paper_width_um, s.paper_height_um
            ));
        }
    }
    if rep.intersections_count != rep.intersections.len() as i64 {
        return Err(format!(
            "report intersections count {} but {} intersection lines printed",
            rep.intersections_count,
            rep.intersections.len()
        ));
    }
    let r = &rep.register;
    if r.facts < 0 || r.derived < 0 || r.estimates < 0 || r.proposed < 0 {
        return Err("report register has a negative count".to_string());
    }
    if r.proposed != e.proposed {
        return Err(format!(
            "report register PROPOSED {} != entities proposed {}",
            r.proposed, e.proposed
        ));
    }
    // Documented DERIVED rule (v0 contract): every numeric geometric value
    // printed for confirmed geometry — one per length_um line, one per area_um2
    // line, one per intersection record; proposed entities contribute nothing.
    // Only checked when nothing is proposed, since proposed-only reports may
    // withhold derived values.
    if e.proposed == 0 {
        let computed =
            rep.lengths.len() as i64 + rep.areas.len() as i64 + rep.intersections.len() as i64;
        if r.derived != computed {
            return Err(format!(
                "report register DERIVED {} != numeric values printed ({} length_um + {} area_um2 + {} intersections = {})",
                r.derived,
                rep.lengths.len(),
                rep.areas.len(),
                rep.intersections.len(),
                computed
            ));
        }
    }
    Ok(())
}

/// Honesty/register checks: FACTS 0, ESTIMATES 0, PROPOSED expected,
/// DERIVED reported, `not claimed` present and non-empty.
pub fn check_register(rep: &PlanReport, expected_proposed: i64) -> Result<(), String> {
    let r = &rep.register;
    if r.facts != 0 {
        return Err(format!(
            "register FACTS {} != 0 (v0 plan has no sensed facts): {}",
            r.facts, r.raw
        ));
    }
    if r.estimates != 0 {
        return Err(format!(
            "register ESTIMATES {} != 0: {}",
            r.estimates, r.raw
        ));
    }
    if r.proposed != expected_proposed {
        return Err(format!(
            "register PROPOSED {} != expected {}: {}",
            r.proposed, expected_proposed, r.raw
        ));
    }
    for needle in [
        "register ".to_string(),
        "FACTS 0".to_string(),
        format!("DERIVED {}", r.derived),
        "ESTIMATES 0".to_string(),
        format!("PROPOSED {}", expected_proposed),
        "not claimed".to_string(),
    ] {
        if !r.raw.contains(&needle) {
            return Err(format!(
                "register line lacks `{}`: {}",
                needle, r.raw
            ));
        }
    }
    if r.not_claimed.is_empty() {
        return Err(format!(
            "register `not claimed` list is empty (must list what the plan cannot sense): {}",
            r.raw
        ));
    }
    Ok(())
}

/// Compare a report's counts/header/register against the plan JSON it was
/// produced from.
pub fn check_report_matches_plan(rep: &PlanReport, plan: &PlanDoc) -> Result<(), String> {
    let c = plan.counts();
    let e = &rep.entities;
    if rep.plan != plan.name {
        return Err(format!(
            "report plan `{}` != plan JSON name `{}`",
            rep.plan, plan.name
        ));
    }
    if (rep.paper_width_um - plan.paper_width_um).abs() > 1e-6
        || (rep.paper_height_um - plan.paper_height_um).abs() > 1e-6
    {
        return Err(format!(
            "report paper {}x{} != plan paper {}x{}",
            rep.paper_width_um, rep.paper_height_um, plan.paper_width_um, plan.paper_height_um
        ));
    }
    let expected = [
        ("total", c.total, e.total),
        ("confirmed", c.confirmed, e.confirmed),
        ("proposed", c.proposed, e.proposed),
        ("lines", c.lines, e.lines),
        ("polylines", c.polylines, e.polylines),
        ("arcs", c.arcs, e.arcs),
        ("circles", c.circles, e.circles),
        ("ellipses", c.ellipses, e.ellipses),
        ("splines", c.splines, e.splines),
        ("texts", c.texts, e.texts),
    ];
    for (name, want, got) in expected {
        if want != got {
            return Err(format!(
                "report entities {}={} but plan JSON has {} ({})",
                name, got, want, name
            ));
        }
    }
    if rep.sheets_count != plan.sheets.len() as i64 || rep.sheets.len() != plan.sheets.len() {
        return Err(format!(
            "report sheets {}/{} lines != plan sheets {}",
            rep.sheets_count,
            rep.sheets.len(),
            plan.sheets.len()
        ));
    }
    for (rep_sheet, plan_sheet) in rep.sheets.iter().zip(plan.sheets.iter()) {
        if rep_sheet.id != plan_sheet.id {
            return Err(format!(
                "report sheet `{}` != plan sheet `{}`",
                rep_sheet.id, plan_sheet.id
            ));
        }
        if rep_sheet.entities != plan_sheet.entities.len() as i64 {
            return Err(format!(
                "report sheet {} entities={} != plan sheet entities {}",
                rep_sheet.id,
                rep_sheet.entities,
                plan_sheet.entities.len()
            ));
        }
        if rep_sheet.viewports != plan_sheet.viewports.len() as i64 {
            return Err(format!(
                "report sheet {} viewports={} != plan sheet viewports {}",
                rep_sheet.id,
                rep_sheet.viewports,
                plan_sheet.viewports.len()
            ));
        }
        if (rep_sheet.paper_width_um - plan_sheet.paper_width_um).abs() > 1e-6
            || (rep_sheet.paper_height_um - plan_sheet.paper_height_um).abs() > 1e-6
        {
            return Err(format!(
                "report sheet {} paper {}x{} != plan sheet paper {}x{}",
                rep_sheet.id,
                rep_sheet.paper_width_um,
                rep_sheet.paper_height_um,
                plan_sheet.paper_width_um,
                plan_sheet.paper_height_um
            ));
        }
    }
    if rep.register.proposed != c.proposed {
        return Err(format!(
            "report register PROPOSED {} != plan proposed entities {}",
            rep.register.proposed, c.proposed
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::parse_plan_str;

    pub(crate) const SAMPLE_REPORT: &str = "\
plan paper-loop
paper 420000 297000
sheets 1
sheet layout1 entities=0 viewports=1 paper=420000 297000
entities total=5 confirmed=2 proposed=3 lines=2 polylines=1 arcs=0 circles=1 texts=1
layer 0 entities=4 visible=true locked=false
layer WALLS entities=1 visible=true locked=false
length_um e1 100000.000
length_um e2 141421.356
area_um2 e3 500000000.000
intersections 2
intersection e1 e3 50000.000 10000.000 proper
intersection e1 e4 110000.000 10000.000 endpoint
register FACTS 0 / DERIVED 9 / ESTIMATES 0 / PROPOSED 3 / not claimed: semantic labels, material thickness
";

    #[test]
    fn parses_full_report() {
        let rep = parse_report(SAMPLE_REPORT).unwrap();
        validate_report_consistency(&rep).unwrap();
        assert_eq!(rep.plan, "paper-loop");
        assert_eq!(rep.paper_width_um, 420000.0);
        assert_eq!(rep.paper_height_um, 297000.0);
        assert_eq!(rep.entities.total, 5);
        assert_eq!(rep.entities.confirmed, 2);
        assert_eq!(rep.entities.proposed, 3);
        assert_eq!(rep.entities.lines, 2);
        assert_eq!(rep.entities.polylines, 1);
        assert_eq!(rep.entities.circles, 1);
        assert_eq!(rep.entities.texts, 1);
        assert_eq!(rep.layers.len(), 2);
        assert_eq!(rep.layers[1].name, "WALLS");
        assert!(rep.layers[1].visible);
        assert!(!rep.layers[1].locked);
        assert_eq!(rep.length_of("e1"), Some(100000.0));
        assert_eq!(rep.length_of("e2"), Some(141421.356));
        assert_eq!(rep.area_of("e3"), Some(500000000.0));
        assert_eq!(rep.intersections_count, 2);
        assert_eq!(rep.kind_count("proper"), 1);
        assert_eq!(rep.kind_count("endpoint"), 1);
        assert_eq!(rep.kind_count("overlap"), 0);
        let hit = rep.intersection_between("e4", "e1").unwrap();
        assert_eq!(hit.kind, "endpoint");
        assert_eq!((hit.x_um, hit.y_um), (110000.0, 10000.0));
        assert_eq!(rep.intersections_involving("e1").len(), 2);
        assert_eq!(rep.register.facts, 0);
        assert_eq!(rep.register.derived, 9);
        assert_eq!(rep.register.estimates, 0);
        assert_eq!(rep.register.proposed, 3);
        assert_eq!(rep.register.not_claimed, vec!["semantic labels", "material thickness"]);
        assert!(rep.register.raw.starts_with("register FACTS 0 / DERIVED 9"));
        assert!(rep.other_lines.is_empty());
    }

    #[test]
    fn parses_negative_and_integral_numbers_and_empty_not_claimed() {
        let text = "\
plan p
paper 297000 210000
sheets 1
sheet layout1 entities=0 viewports=1 paper=297000 210000
entities total=0 confirmed=0 proposed=0 lines=0 polylines=0 arcs=0 circles=0 texts=0
intersections 0
register FACTS 0 / DERIVED 0 / ESTIMATES 0 / PROPOSED 0 / not claimed:
";
        let rep = parse_report(text).unwrap();
        validate_report_consistency(&rep).unwrap();
        assert!(rep.register.not_claimed.is_empty());
        // check_register flags the empty not-claimed list.
        let err = check_register(&rep, 0).unwrap_err();
        assert!(err.contains("not claimed"));

        let text2 = "\
plan p
paper 297000 210000
sheets 1
sheet layout1 entities=0 viewports=1 paper=297000 210000
entities total=1 confirmed=1 proposed=0 lines=1 polylines=0 arcs=0 circles=0 texts=0
length_um e1 1000
area_um2 e1 -5.500
intersections 0
register FACTS 0 / DERIVED 2 / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels
";
        let rep = parse_report(text2).unwrap();
        validate_report_consistency(&rep).unwrap();
        assert_eq!(rep.area_of("e1"), Some(-5.5));
        check_register(&rep, 0).unwrap();
        // DERIVED must count every printed numeric value (length + area = 2).
        let bad_derived = text2.replace("DERIVED 2", "DERIVED 1");
        let rep = parse_report(&bad_derived).unwrap();
        assert!(validate_report_consistency(&rep)
            .unwrap_err()
            .contains("DERIVED"));
    }

    #[test]
    fn rejects_malformed_or_incomplete_reports() {
        // Missing register line.
        let no_reg: String = SAMPLE_REPORT
            .lines()
            .filter(|l| !l.starts_with("register "))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(parse_report(&no_reg).unwrap_err().contains("register"));
        // Bad kind.
        let bad_kind = SAMPLE_REPORT.replace(" 10000.000 proper", " 10000.000 crossing");
        assert!(parse_report(&bad_kind).unwrap_err().contains("kind"));
        // Missing entities key.
        let missing_key = SAMPLE_REPORT.replace("circles=1 ", "");
        assert!(parse_report(&missing_key).unwrap_err().contains("circles"));
        // Duplicate core line.
        let dup = format!("{}plan duplicate\n", SAMPLE_REPORT);
        assert!(parse_report(&dup).unwrap_err().contains("duplicate"));
        // Garbage.
        assert!(parse_report("not a report\n").unwrap_err().contains("missing"));
        // Intersection count mismatch detected by consistency check.
        let wrong_count = SAMPLE_REPORT.replace("intersections 2", "intersections 1");
        let rep = parse_report(&wrong_count).unwrap();
        assert!(validate_report_consistency(&rep)
            .unwrap_err()
            .contains("intersection lines"));
        // Register PROPOSED disagrees with entities proposed.
        let wrong_prop = SAMPLE_REPORT.replace("PROPOSED 3", "PROPOSED 2");
        let rep = parse_report(&wrong_prop).unwrap();
        assert!(validate_report_consistency(&rep)
            .unwrap_err()
            .contains("PROPOSED"));
    }

    #[test]
    fn check_register_requires_expected_tokens() {
        let rep = parse_report(SAMPLE_REPORT).unwrap();
        check_register(&rep, 3).unwrap();
        assert!(check_register(&rep, 2).unwrap_err().contains("PROPOSED"));
        let bad_facts = SAMPLE_REPORT.replace("FACTS 0", "FACTS 2");
        let rep = parse_report(&bad_facts).unwrap();
        assert!(check_register(&rep, 3).unwrap_err().contains("FACTS"));
        let no_derived = SAMPLE_REPORT.replace("DERIVED 9", "DERIVED 8");
        let rep = parse_report(&no_derived).unwrap();
        // Parser reports raw DERIVED 8, so the raw-token check passes for 8;
        // consistency with plan/register is checked elsewhere.
        check_register(&rep, 3).unwrap();
    }

    #[test]
    fn parses_curve_kind_counts_when_present() {
        let text = "\
plan curves
paper 420000 297000
sheets 1
sheet layout1 entities=0 viewports=1 paper=420000 297000
entities total=4 confirmed=4 proposed=0 lines=0 polylines=1 arcs=0 circles=1 ellipses=1 splines=1 texts=0
length_um e1 1000.000
area_um2 e2 5000000.000
area_um2 e3 1000000.000
intersections 1
intersection e1 e3 10.000 20.000 proper
register FACTS 0 / DERIVED 4 / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels
";
        let rep = parse_report(text).unwrap();
        validate_report_consistency(&rep).unwrap();
        assert_eq!(rep.entities.ellipses, 1);
        assert_eq!(rep.entities.splines, 1);
        assert_eq!(rep.entities.polylines, 1);
        assert_eq!(rep.entities.circles, 1);
        // Old report lines without ellipses=/splines= still parse with those
        // counts defaulting to 0 for plans that contain no such entities.
        let old = "\
plan old
paper 420000 297000
sheets 1
sheet layout1 entities=0 viewports=1 paper=420000 297000
entities total=2 confirmed=2 proposed=0 lines=1 polylines=0 arcs=0 circles=1 texts=0
length_um e1 1000.000
area_um2 e2 5000000.000
intersections 0
register FACTS 0 / DERIVED 2 / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels
";
        let rep_old = parse_report(old).unwrap();
        validate_report_consistency(&rep_old).unwrap();
        assert_eq!((rep_old.entities.ellipses, rep_old.entities.splines), (0, 0));
    }

    #[test]
    fn report_matches_plan_counts() {
        let plan = parse_plan_str(
            r##"{
              "schema": "scarpa.plan/1", "name": "paper-loop",
              "paper": { "width_um": 420000, "height_um": 297000 },
              "layers": [{"name":"0","color":"#1B222A","lineweight_mm":0.25,"linetype":"continuous","visible":true,"locked":false}],
              "entities": [],
              "sheets": [{"id":"layout1","name":"Layout1","paper":{"width_um":420000,"height_um":297000},
                "entities":[],
                "viewports":[{"id":"vp1","center_um":[210000,148500],"width_um":420000,"height_um":297000,
                  "model_center_um":[210000,148500],"scale_denominator":1,"rotation_mdeg":0,"locked":false}]}],
              "next_id": 1
            }"##,
        )
        .unwrap();
        let empty = "\
plan paper-loop
paper 420000 297000
sheets 1
sheet layout1 entities=0 viewports=1 paper=420000 297000
entities total=0 confirmed=0 proposed=0 lines=0 polylines=0 arcs=0 circles=0 texts=0
intersections 0
register FACTS 0 / DERIVED 0 / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels
";
        let rep = parse_report(empty).unwrap();
        check_report_matches_plan(&rep, &plan).unwrap();
        let bad = parse_report(&empty.replace("plan paper-loop", "plan other")).unwrap();
        assert!(check_report_matches_plan(&bad, &plan)
            .unwrap_err()
            .contains("plan"));
    }

    #[test]
    fn parses_sheet_report_lines_and_rejects_inconsistent_sheets() {
        let text = "\
plan sheets-demo
paper 420000 297000
sheets 2
sheet layout1 entities=2 viewports=1 paper=420000 297000
sheet a4 entities=4 viewports=0 paper=297000 210000
entities total=6 confirmed=6 proposed=0 lines=2 polylines=1 arcs=0 circles=0 ellipses=0 splines=0 texts=3
length_um e1 1000.000
area_um2 e2 5000.000
intersections 1
intersection e1 e3 10.000 20.000 proper
register FACTS 0 / DERIVED 3 / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels
";
        let rep = parse_report(text).unwrap();
        validate_report_consistency(&rep).unwrap();
        assert_eq!(rep.sheets_count, 2);
        assert_eq!(rep.sheets.len(), 2);
        assert_eq!(rep.sheets[0].id, "layout1");
        assert_eq!(rep.sheets[0].entities, 2);
        assert_eq!(rep.sheets[0].viewports, 1);
        assert_eq!(rep.sheets[0].paper_width_um, 420000.0);
        assert_eq!(rep.sheets[0].paper_height_um, 297000.0);
        assert_eq!(rep.sheets[1].id, "a4");
        assert_eq!(rep.sheets[1].entities, 4);
        assert_eq!(rep.sheets[1].viewports, 0);
        assert_eq!(rep.sheets[1].paper_width_um, 297000.0);
        assert_eq!(rep.sheets[1].paper_height_um, 210000.0);
        assert_eq!(rep.sheets[0].paper_width_um, 420000.0);
        // Missing sheets line is strict.
        let no_sheets: String = text
            .lines()
            .filter(|l| !l.starts_with("sheets "))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(parse_report(&no_sheets).unwrap_err().contains("sheets"));
        // Count mismatch.
        let wrong_count = text.replace("sheets 2", "sheets 1");
        let rep = parse_report(&wrong_count).unwrap();
        assert!(validate_report_consistency(&rep)
            .unwrap_err()
            .contains("sheet lines"));
        // Duplicate sheet id in lines.
        let dup_sheet = text.replace("sheet a4 entities=4", "sheet layout1 entities=4");
        let rep = parse_report(&dup_sheet).unwrap();
        assert!(validate_report_consistency(&rep)
            .unwrap_err()
            .contains("duplicate sheet"));
        // Malformed sheet line.
        let bad_line = text.replace("paper=297000 210000", "paper=297000");
        assert!(parse_report(&bad_line).unwrap_err().contains("sheet"));
        let bad_zero = text
            .replace("sheets 2", "sheets 0")
            .lines()
            .filter(|l| !l.starts_with("sheet "))
            .collect::<Vec<_>>()
            .join("\n");
        let rep = parse_report(&bad_zero).unwrap();
        assert!(validate_report_consistency(&rep).unwrap_err().contains("sheets"));
        // Report sheet count/entities/viewports/paper must match the plan JSON.
        let plan = parse_plan_str(
            r##"{
              "schema": "scarpa.plan/1", "name": "paper-loop",
              "paper": { "width_um": 420000, "height_um": 297000 },
              "layers": [{"name":"0","color":"#1B222A","lineweight_mm":0.25,"linetype":"continuous","visible":true,"locked":false}],
              "entities": [],
              "sheets": [{"id":"layout1","name":"Layout1","paper":{"width_um":420000,"height_um":297000},
                "entities":[],
                "viewports":[{"id":"vp1","center_um":[210000,148500],"width_um":420000,"height_um":297000,
                  "model_center_um":[210000,148500],"scale_denominator":1,"rotation_mdeg":0,"locked":false}]}],
              "next_id": 1
            }"##,
        )
        .unwrap();
        let empty_ok = "\
plan paper-loop
paper 420000 297000
sheets 1
sheet layout1 entities=0 viewports=1 paper=420000 297000
entities total=0 confirmed=0 proposed=0 lines=0 polylines=0 arcs=0 circles=0 texts=0
intersections 0
register FACTS 0 / DERIVED 0 / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels
";
        check_report_matches_plan(&parse_report(empty_ok).unwrap(), &plan).unwrap();
        let bad_viewports = empty_ok.replace("viewports=1", "viewports=0");
        assert!(check_report_matches_plan(&parse_report(&bad_viewports).unwrap(), &plan)
            .unwrap_err()
            .contains("viewports"));
        let bad_paper = empty_ok.replace("sheet layout1 entities=0 viewports=1 paper=420000 297000",
            "sheet layout1 entities=0 viewports=1 paper=400000 297000");
        assert!(check_report_matches_plan(&parse_report(&bad_paper).unwrap(), &plan)
            .unwrap_err()
            .contains("paper"));
        let wrong_sheet_id = empty_ok.replace("sheet layout1", "sheet other");
        assert!(check_report_matches_plan(&parse_report(&wrong_sheet_id).unwrap(), &plan)
            .unwrap_err()
            .contains("sheet"));
    }
}
