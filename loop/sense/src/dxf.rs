//! ASCII DXF reader producing `scarpa.sensed/1`.
//!
//! Supported entities in the `ENTITIES` section:
//! * `LINE` — codes 10/20, 11/21;
//! * `LWPOLYLINE` — 90 vertex count, 70 flags (bit 1 = closed), repeated 10/20 pairs;
//! * `ARC` — 10/20 centre, 40 radius, 50 start angle, 51 end angle (degrees, CCW positive);
//!   a full-turn arc (start and end equal after normalisation, e.g. `45`/`45` or `450`/`90`)
//!   is emitted as a `circle`, never as an `arc` with `sweep_mdeg >= 360000`;
//! * `CIRCLE` — 10/20 centre, 40 radius;
//! * `TEXT` and `MTEXT` — 10/20 insertion, 40 height, 50 rotation, 1 text (MTEXT also joins
//!   leading code-3 chunks).
//!
//! Layer names come from group code 8 (default `"0"`). Coordinates are converted from the
//! declared drawing units (`--units mm|cm|m`, default mm) to integer micrometres.
//!
//! Honesty notes:
//! * the paper frame is *assumed* (default A3 landscape 420×297 mm) unless `--paper` is
//!   given; the note says so, while `calibration` is `"known"` because the drawing units are
//!   declared by the caller and vector input carries no measurement error;
//! * binary DXF is refused with a typed error;
//! * `LWPOLYLINE` bulges (code 42 ≠ 0) are refused rather than silently straightened;
//! * unsupported entity types (e.g. `INSERT`, `HATCH`, `DIMENSION`) are skipped and counted
//!   per type in [`DxfReport::skipped`] (only entities inside the `ENTITIES` section are
//!   counted; the JSON schema is unchanged).

use std::collections::BTreeMap;

use crate::schema::{
    Calibration, Entity, Paper, SensedDrawing, Source, SourceKind,
};
use crate::{dxf_err, fmt_um_as_mm, sha256_hex, SenseError};

/// Default paper frame for DXF drawings: A3 landscape, 420×297 mm.
pub const DEFAULT_PAPER_UM: (i64, i64) = (420_000, 297_000);

/// Declared drawing units of the DXF coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DxfUnits {
    Mm,
    Cm,
    M,
}

impl DxfUnits {
    /// Micrometres per drawing unit.
    pub fn um_per_unit(self) -> f64 {
        match self {
            DxfUnits::Mm => 1_000.0,
            DxfUnits::Cm => 10_000.0,
            DxfUnits::M => 1_000_000.0,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            DxfUnits::Mm => "mm",
            DxfUnits::Cm => "cm",
            DxfUnits::M => "m",
        }
    }
}

/// Options for [`parse_dxf`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DxfOptions {
    pub units: DxfUnits,
    /// Paper size in micrometres; `None` → assumed A3 landscape (420×297 mm).
    pub paper_um: Option<(i64, i64)>,
}

impl Default for DxfOptions {
    fn default() -> Self {
        Self { units: DxfUnits::Mm, paper_um: None }
    }
}

/// Report of what the DXF parser skipped. `skipped` maps the upper-case entity type to the
/// number of such entities found in the `ENTITIES` section (sorted by type in stderr output
/// and the warning line).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DxfReport {
    pub skipped: BTreeMap<String, usize>,
}

impl DxfReport {
    /// Total number of unsupported entities skipped.
    pub fn total_skipped(&self) -> usize {
        self.skipped.values().sum()
    }

    /// Deterministic one-line stderr warning for skipped entities, or `None` when clean:
    /// `scarpa-sense: skipped N unsupported entities (HATCH=2, INSERT=1)`.
    pub fn skipped_warning(&self) -> Option<String> {
        if self.skipped.is_empty() {
            return None;
        }
        let parts: Vec<String> = self
            .skipped
            .iter()
            .map(|(etype, count)| format!("{etype}={count}"))
            .collect();
        Some(format!(
            "scarpa-sense: skipped {} unsupported entities ({})",
            self.total_skipped(),
            parts.join(", ")
        ))
    }
}

#[derive(Clone, Debug)]
struct Pair {
    code: i32,
    value: String,
    /// 1-based line number of the group-code line.
    line: usize,
}

#[derive(Clone, Debug)]
struct RawEntity {
    etype: String,
    line: usize,
    /// Indices into the pair vector.
    fields: Vec<usize>,
}

fn parse_pairs(text: &str) -> Result<Vec<Pair>, SenseError> {
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<&str> = norm.split('\n').collect();
    while let Some(last) = lines.last() {
        if last.trim().is_empty() {
            lines.pop();
        } else {
            break;
        }
    }
    if lines.len() % 2 != 0 {
        return Err(dxf_err(format!(
            "truncated group/value pair: {} lines (a group code has no value line)",
            lines.len()
        )));
    }
    let mut pairs = Vec::with_capacity(lines.len() / 2);
    let mut i = 0;
    while i < lines.len() {
        let code_str = lines[i].trim();
        let code: i32 = code_str.parse().map_err(|_| {
            dxf_err(format!(
                "line {}: group code is not an integer: {:?}",
                i + 1,
                code_str
            ))
        })?;
        // Value text is kept verbatim (MTEXT chunks may legitimately end in a space);
        // numeric and keyword consumers trim it themselves.
        let value = lines[i + 1].to_string();
        pairs.push(Pair { code, value, line: i + 1 });
        i += 2;
    }
    Ok(pairs)
}

/// Parse an ASCII DXF file into a `scarpa.sensed/1` drawing.
pub fn parse_dxf(bytes: &[u8], source_name: &str, opts: &DxfOptions) -> Result<SensedDrawing, SenseError> {
    Ok(parse_dxf_with_report(bytes, source_name, opts)?.0)
}

/// Parse an ASCII DXF file and also report unsupported entities skipped in `ENTITIES`.
pub fn parse_dxf_with_report(
    bytes: &[u8],
    source_name: &str,
    opts: &DxfOptions,
) -> Result<(SensedDrawing, DxfReport), SenseError> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(dxf_err("binary DXF is not supported; export an ASCII DXF"));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return Err(dxf_err("UTF-16 DXF is not supported; export an ASCII/UTF-8 DXF"));
    }
    let text = std::str::from_utf8(bytes).map_err(|e| {
        dxf_err(format!(
            "not valid UTF-8 text ({e}); binary DXF is not supported"
        ))
    })?;
    let pairs = parse_pairs(text)?;
    let (entities, report) = collect_entities(&pairs, opts)?;

    let (paper_w_um, paper_h_um) = opts.paper_um.unwrap_or(DEFAULT_PAPER_UM);
    if paper_w_um <= 0 || paper_h_um <= 0 {
        return Err(dxf_err(format!(
            "paper size must be positive, got {paper_w_um}x{paper_h_um} um"
        )));
    }
    let paper_basis = if opts.paper_um.is_some() {
        format!(
            "paper {}x{} mm declared by caller",
            fmt_um_as_mm(paper_w_um),
            fmt_um_as_mm(paper_h_um)
        )
    } else {
        format!(
            "paper {}x{} mm assumed (A3 landscape default, not measured)",
            fmt_um_as_mm(paper_w_um),
            fmt_um_as_mm(paper_h_um)
        )
    };
    let note = format!(
        "drawing units declared {} (multiplied by {} um per unit); {}",
        opts.units.as_str(),
        opts.units.um_per_unit() as i64,
        paper_basis
    );
    let paper = Paper::new(paper_w_um, paper_h_um, Calibration::Known, note);
    let source = Source {
        kind: SourceKind::Dxf,
        name: source_name.to_string(),
        sha256: sha256_hex(bytes),
    };
    Ok((SensedDrawing::new(source, paper, entities), report))
}

fn collect_entities(
    pairs: &[Pair],
    opts: &DxfOptions,
) -> Result<(Vec<Entity>, DxfReport), SenseError> {
    // First pass over sections: collect the raw entity records of the ENTITIES section.
    let mut raw: Vec<RawEntity> = Vec::new();
    let mut found_entities = false;
    let mut in_entities = false;
    let mut closed_entities = false;
    let mut i = 0usize;
    while i < pairs.len() {
        let p = &pairs[i];
        if p.code == 0 && p.value.trim().eq_ignore_ascii_case("SECTION") {
            if in_entities {
                return Err(dxf_err(format!(
                    "line {}: new SECTION before ENDSEC of ENTITIES",
                    p.line
                )));
            }
            let name_pair = pairs.get(i + 1).filter(|q| q.code == 2).ok_or_else(|| {
                dxf_err(format!(
                    "line {}: SECTION is not followed by a group 2 section name",
                    p.line
                ))
            })?;
            let name = name_pair.value.trim().to_ascii_uppercase();
            i += 2;
            if name == "ENTITIES" {
                if found_entities {
                    return Err(dxf_err(format!(
                        "line {}: duplicate ENTITIES section",
                        p.line
                    )));
                }
                found_entities = true;
                in_entities = true;
            }
            continue;
        }
        if in_entities {
            if p.code == 0 && p.value.trim().eq_ignore_ascii_case("ENDSEC") {
                in_entities = false;
                closed_entities = true;
                i += 1;
                continue;
            }
            if p.code == 0 && p.value.trim().eq_ignore_ascii_case("EOF") {
                if !closed_entities {
                    return Err(dxf_err(format!(
                        "line {}: EOF inside the ENTITIES section (missing ENDSEC)",
                        p.line
                    )));
                }
                break;
            }
            if p.code == 0 {
                let etype = p.value.trim().to_ascii_uppercase();
                let line = p.line;
                i += 1;
                let mut fields = Vec::new();
                while i < pairs.len() && pairs[i].code != 0 {
                    fields.push(i);
                    i += 1;
                }
                raw.push(RawEntity { etype, line, fields });
                continue;
            }
            return Err(dxf_err(format!(
                "line {}: group code {} appears outside an entity in the ENTITIES section",
                p.line, p.code
            )));
        }
        i += 1;
    }
    if !found_entities {
        return Err(dxf_err("no ENTITIES section found"));
    }
    if in_entities && !closed_entities {
        return Err(dxf_err("unexpected end of file inside the ENTITIES section"));
    }

    let mut out = Vec::with_capacity(raw.len());
    let mut report = DxfReport::default();
    for ent in &raw {
        if let Some(entity) = convert_entity(pairs, ent, opts.units)? {
            out.push(entity);
        } else {
            *report.skipped.entry(ent.etype.clone()).or_insert(0) += 1;
        }
    }
    Ok((out, report))
}

fn field<'a>(pairs: &'a [Pair], ent: &RawEntity, code: i32) -> Option<&'a str> {
    ent.fields
        .iter()
        .find(|&&i| pairs[i].code == code)
        .map(|&i| pairs[i].value.as_str())
}

fn parse_f64_value(ent: &RawEntity, pair: &Pair) -> Result<f64, SenseError> {
    let v: f64 = pair.value.trim().parse().map_err(|_| {
        dxf_err(format!(
            "line {}: {}: group {} value is not a number: {:?}",
            pair.line, ent.etype, pair.code, pair.value
        ))
    })?;
    if !v.is_finite() {
        return Err(dxf_err(format!(
            "line {}: {}: group {} value is not finite: {:?}",
            pair.line, ent.etype, pair.code, pair.value
        )));
    }
    Ok(v)
}

fn num(pairs: &[Pair], ent: &RawEntity, code: i32) -> Result<Option<f64>, SenseError> {
    match ent.fields.iter().find(|&&i| pairs[i].code == code) {
        Some(&i) => Ok(Some(parse_f64_value(ent, &pairs[i])?)),
        None => Ok(None),
    }
}

fn req_num(pairs: &[Pair], ent: &RawEntity, code: i32, what: &str) -> Result<f64, SenseError> {
    num(pairs, ent, code)?.ok_or_else(|| {
        dxf_err(format!(
            "line {}: {}: missing group code {} ({})",
            ent.line, ent.etype, code, what
        ))
    })
}

fn layer_of(pairs: &[Pair], ent: &RawEntity) -> String {
    match field(pairs, ent, 8) {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => "0".to_string(),
    }
}

fn to_um(units: f64, pair: &Pair, ent: &RawEntity, scale: f64) -> Result<i64, SenseError> {
    let v = units * scale;
    if !v.is_finite() || v.abs() > 1e15 {
        return Err(dxf_err(format!(
            "line {}: {}: coordinate {} is out of range",
            pair.line, ent.etype, units
        )));
    }
    Ok(v.round() as i64)
}

fn coord_um(pairs: &[Pair], ent: &RawEntity, code: i32, scale: f64, what: &str) -> Result<i64, SenseError> {
    let idx = ent
        .fields
        .iter()
        .find(|&&i| pairs[i].code == code)
        .ok_or_else(|| {
            dxf_err(format!(
                "line {}: {}: missing group code {} ({})",
                ent.line, ent.etype, code, what
            ))
        })?;
    let pair = &pairs[*idx];
    let v = parse_f64_value(ent, pair)?;
    to_um(v, pair, ent, scale)
}

fn point_um(pairs: &[Pair], ent: &RawEntity, cx: i32, cy: i32, scale: f64, what: &str) -> Result<[i64; 2], SenseError> {
    Ok([
        coord_um(pairs, ent, cx, scale, what)?,
        coord_um(pairs, ent, cy, scale, what)?,
    ])
}

fn degrees_to_mdeg(deg: f64) -> i64 {
    (deg * 1000.0).round() as i64
}

fn normalize_mdeg(mdeg: i64) -> i64 {
    mdeg.rem_euclid(360_000)
}

/// Positive CCW sweep for an arc from `start_deg` to `end_deg`: an end before the start is
/// normalised by +360°; equal angles after normalisation mean a full turn (360000 mdeg),
/// which `convert_entity` emits as a `circle`.
pub fn arc_sweep_mdeg(start_deg: f64, end_deg: f64) -> (i64, i64) {
    let start = normalize_mdeg(degrees_to_mdeg(start_deg));
    let end = normalize_mdeg(degrees_to_mdeg(end_deg));
    let mut sweep = end - start;
    if sweep <= 0 {
        sweep += 360_000;
    }
    (start, sweep)
}

fn convert_entity(pairs: &[Pair], ent: &RawEntity, units: DxfUnits) -> Result<Option<Entity>, SenseError> {
    let scale = units.um_per_unit();
    let layer = layer_of(pairs, ent);
    match ent.etype.as_str() {
        "LINE" => {
            let a = point_um(pairs, ent, 10, 20, scale, "start point")?;
            let b = point_um(pairs, ent, 11, 21, scale, "end point")?;
            if a == b {
                return Err(dxf_err(format!(
                    "line {}: LINE has zero length at [{}, {}] um",
                    ent.line, a[0], a[1]
                )));
            }
            Ok(Some(Entity::line(&layer, a, b)))
        }
        "LWPOLYLINE" => {
            let flags = num(pairs, ent, 70)?.unwrap_or(0.0).round() as i64;
            let closed = flags & 1 != 0;
            let declared = num(pairs, ent, 90)?.map(|v| v.round() as i64);
            let mut pts: Vec<[i64; 2]> = Vec::new();
            let mut pending_x: Option<f64> = None;
            for &idx in &ent.fields {
                let pair = &pairs[idx];
                match pair.code {
                    10 => {
                        if pending_x.is_some() {
                            return Err(dxf_err(format!(
                                "line {}: LWPOLYLINE: group 10 without a matching group 20",
                                pair.line
                            )));
                        }
                        pending_x = Some(parse_f64_value(ent, pair)?);
                    }
                    20 => {
                        let y = parse_f64_value(ent, pair)?;
                        let x = pending_x.take().ok_or_else(|| {
                            dxf_err(format!(
                                "line {}: LWPOLYLINE: group 20 without a preceding group 10",
                                pair.line
                            ))
                        })?;
                        let px = to_um(x, pair, ent, scale)?;
                        let py = to_um(y, pair, ent, scale)?;
                        pts.push([px, py]);
                    }
                    42 => {
                        let bulge = parse_f64_value(ent, pair)?;
                        if bulge != 0.0 {
                            return Err(dxf_err(format!(
                                "line {}: LWPOLYLINE: arc bulge (group 42 = {}) is not supported; explode the polyline to LINE/ARC",
                                pair.line, bulge
                            )));
                        }
                    }
                    _ => {}
                }
            }
            if pending_x.is_some() {
                return Err(dxf_err(format!(
                    "line {}: LWPOLYLINE: trailing group 10 without group 20",
                    ent.line
                )));
            }
            if let Some(n) = declared {
                if n != pts.len() as i64 {
                    return Err(dxf_err(format!(
                        "line {}: LWPOLYLINE: group 90 declares {} vertices but {} were read",
                        ent.line,
                        n,
                        pts.len()
                    )));
                }
            }
            if closed && pts.len() >= 2 && pts.first() == pts.last() {
                pts.pop();
            }
            if pts.len() < 2 {
                return Err(dxf_err(format!(
                    "line {}: LWPOLYLINE: needs at least 2 distinct vertices, got {}",
                    ent.line,
                    pts.len()
                )));
            }
            if pts.windows(2).any(|w| w[0] == w[1]) {
                return Err(dxf_err(format!(
                    "line {}: LWPOLYLINE: consecutive duplicate vertices (zero-length segment)",
                    ent.line
                )));
            }
            Ok(Some(Entity::polyline(&layer, pts, closed)))
        }
        "ARC" => {
            let center = point_um(pairs, ent, 10, 20, scale, "centre")?;
            let r_idx = ent
                .fields
                .iter()
                .find(|&&i| pairs[i].code == 40)
                .ok_or_else(|| dxf_err(format!("line {}: ARC: missing group code 40 (radius)", ent.line)))?;
            let radius_f = parse_f64_value(ent, &pairs[*r_idx])?;
            let radius = to_um(radius_f, &pairs[*r_idx], ent, scale)?;
            if radius <= 0 {
                return Err(dxf_err(format!(
                    "line {}: ARC: radius must be positive, got {} um",
                    ent.line, radius
                )));
            }
            let start_deg = req_num(pairs, ent, 50, "start angle")?;
            let end_deg = req_num(pairs, ent, 51, "end angle")?;
            let (start_mdeg, sweep_mdeg) = arc_sweep_mdeg(start_deg, end_deg);
            if sweep_mdeg >= 360_000 {
                // A full-turn ARC cannot be represented as an arc by the plan contract
                // (0 < |sweep_mdeg| < 360000); emit the equivalent circle.
                Ok(Some(Entity::circle(&layer, center, radius)))
            } else {
                Ok(Some(Entity::arc(&layer, center, radius, start_mdeg, sweep_mdeg)))
            }
        }
        "CIRCLE" => {
            let center = point_um(pairs, ent, 10, 20, scale, "centre")?;
            let r_idx = ent
                .fields
                .iter()
                .find(|&&i| pairs[i].code == 40)
                .ok_or_else(|| dxf_err(format!("line {}: CIRCLE: missing group code 40 (radius)", ent.line)))?;
            let radius_f = parse_f64_value(ent, &pairs[*r_idx])?;
            let radius = to_um(radius_f, &pairs[*r_idx], ent, scale)?;
            if radius <= 0 {
                return Err(dxf_err(format!(
                    "line {}: CIRCLE: radius must be positive, got {} um",
                    ent.line, radius
                )));
            }
            Ok(Some(Entity::circle(&layer, center, radius)))
        }
        "TEXT" => {
            let position = point_um(pairs, ent, 10, 20, scale, "insertion point")?;
            let h_idx = ent
                .fields
                .iter()
                .find(|&&i| pairs[i].code == 40)
                .ok_or_else(|| dxf_err(format!("line {}: TEXT: missing group code 40 (height)", ent.line)))?;
            let height_f = parse_f64_value(ent, &pairs[*h_idx])?;
            let height_um = to_um(height_f, &pairs[*h_idx], ent, scale)?;
            if height_um <= 0 {
                return Err(dxf_err(format!(
                    "line {}: TEXT: height must be positive, got {} um",
                    ent.line, height_um
                )));
            }
            let rotation_mdeg = degrees_to_mdeg(num(pairs, ent, 50)?.unwrap_or(0.0));
            let text = field(pairs, ent, 1).ok_or_else(|| {
                dxf_err(format!("line {}: TEXT: missing group code 1 (text)", ent.line))
            })?;
            Ok(Some(Entity::text(&layer, position, height_um, rotation_mdeg, text)))
        }
        "MTEXT" => {
            let position = point_um(pairs, ent, 10, 20, scale, "insertion point")?;
            let h_idx = ent
                .fields
                .iter()
                .find(|&&i| pairs[i].code == 40)
                .ok_or_else(|| dxf_err(format!("line {}: MTEXT: missing group code 40 (height)", ent.line)))?;
            let height_f = parse_f64_value(ent, &pairs[*h_idx])?;
            let height_um = to_um(height_f, &pairs[*h_idx], ent, scale)?;
            if height_um <= 0 {
                return Err(dxf_err(format!(
                    "line {}: MTEXT: height must be positive, got {} um",
                    ent.line, height_um
                )));
            }
            let rotation_mdeg = degrees_to_mdeg(num(pairs, ent, 50)?.unwrap_or(0.0));
            // Leading code-3 chunks plus the final code-1 chunk form the text.
            let mut text = String::new();
            let mut saw_chunk = false;
            for &idx in &ent.fields {
                let pair = &pairs[idx];
                match pair.code {
                    3 => {
                        text.push_str(&pair.value);
                        saw_chunk = true;
                    }
                    1 => {
                        text.push_str(&pair.value);
                        saw_chunk = true;
                    }
                    _ => {}
                }
            }
            if !saw_chunk {
                return Err(dxf_err(format!(
                    "line {}: MTEXT: missing group code 1/3 (text)",
                    ent.line
                )));
            }
            Ok(Some(Entity::text(&layer, position, height_um, rotation_mdeg, text)))
        }
        // Unknown entity types (INSERT, HATCH, DIMENSION, …) are skipped, never guessed.
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_sweep_positive_ccw() {
        assert_eq!(arc_sweep_mdeg(0.0, 90.0), (0, 90_000));
        assert_eq!(arc_sweep_mdeg(350.0, 20.0), (350_000, 30_000));
        assert_eq!(arc_sweep_mdeg(-90.0, 0.0), (270_000, 90_000));
        assert_eq!(arc_sweep_mdeg(450.0, 90.0), (90_000, 360_000));
        assert_eq!(arc_sweep_mdeg(30.0, 60.0), (30_000, 30_000));
        assert_eq!(arc_sweep_mdeg(0.5, 1.25), (500, 750));
    }

    #[test]
    fn full_turn_arc_sweep_is_360000() {
        assert_eq!(arc_sweep_mdeg(0.0, 0.0), (0, 360_000));
        assert_eq!(arc_sweep_mdeg(45.0, 45.0), (45_000, 360_000));
        assert_eq!(arc_sweep_mdeg(450.0, 90.0), (90_000, 360_000));
        assert_eq!(arc_sweep_mdeg(360.0, 0.0), (0, 360_000));
        assert_eq!(arc_sweep_mdeg(180.0, -180.0), (180_000, 360_000));
    }

    #[test]
    fn pairs_accept_odd_spacing() {
        let pairs = parse_pairs("  0 \r\nSECTION\r\n  2\r\nENTITIES\r\n").unwrap();
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0].code, 0);
        assert_eq!(pairs[0].value, "SECTION");
        assert_eq!(pairs[1].code, 2);
        assert_eq!(pairs[1].value, "ENTITIES");
    }
}
