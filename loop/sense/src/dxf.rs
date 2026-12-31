//! ASCII DXF reader producing `scarpa.sensed/1`.
//!
//! Supported entities in the `ENTITIES` section:
//! * `LINE` — codes 10/20, 11/21;
//! * `LWPOLYLINE` — 90 vertex count, 70 flags (bit 1 = closed), repeated 10/20 pairs and
//!   per-vertex 42 bulges (`θ = 4·atan(b)` → signed millidegrees, `|θ| < 360000`);
//! * `ARC` — 10/20 centre, 40 radius, 50 start angle, 51 end angle (degrees, CCW positive);
//!   a full-turn arc (start and end equal after normalisation, e.g. `45`/`45` or `450`/`90`)
//!   is emitted as a `circle`, never as an `arc` with `sweep_mdeg >= 360000`;
//! * `CIRCLE` — 10/20 centre, 40 radius;
//! * `ELLIPSE` — 10/20 centre, 11/21 major-axis endpoint vector (relative to centre),
//!   40 minor/major ratio, 41/42 start/end parameter (radians, CCW; default full ellipse);
//! * `SPLINE` — 70 flags (bit 1 closed), 71 degree, 72/73 knot/control counts, 40 knots,
//!   10/20 control points, 41 weights. A clamped uniform spline of degree 1..3 with unit
//!   weights is emitted as a `spline` entity with **`closed: false`** (the clamped curve over
//!   its control points; `scarpa.plan/1`'s `closed` means periodic control-polygon wrap, not a
//!   DXF closed flag). A DXF closed flag on clamped knots is therefore kept open and counted
//!   with a warning. Other splines of degree 1..8 (non-uniform knots, rational weights,
//!   degree 4..8) are flattened via de Boor to a polyline with a deterministic approximated
//!   warning; clamped closed curves are flattened open (never with a spurious closing chord).
//!   Control-point-free (fit-point) splines, degrees > 8, > 1024 control points and > 2048
//!   knots are skipped with deterministic warnings. Input bytes/pairs/entities are capped;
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
//! * unsupported entity types (e.g. `INSERT`, `HATCH`, `DIMENSION`) are skipped and counted
//!   per type in [`DxfReport::skipped`] (only entities inside the `ENTITIES` section are
//!   counted; the JSON schema is unchanged).

use std::collections::{BTreeMap, BTreeSet};

use crate::schema::{
    Calibration, Entity, Paper, SensedDrawing, Source, SourceKind,
};
use crate::{dxf_err, fmt_um_as_mm, sha256_hex, SenseError};

/// Default paper frame for DXF drawings: A3 landscape, 420×297 mm.
pub const DEFAULT_PAPER_UM: (i64, i64) = (420_000, 297_000);

/// Hostile-input caps for the ASCII DXF reader (typed refusals before unbounded work/memory).
pub const MAX_DXF_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_DXF_PAIRS: usize = 2_000_000;
pub const MAX_DXF_ENTITIES: usize = 200_000;

/// SPLINE limits. Direct import (clamped uniform, unit weights) accepts degree 1..3 and up
/// to 1024 control points/2048 knots, matching the plan spline contract. Degree 4..8 may be
/// flattened; degrees outside 1..8 and larger counts are skipped with a warning.
pub const MAX_SPLINE_DIRECT_DEGREE: i64 = 3;
pub const MAX_SPLINE_FLATTEN_DEGREE: i64 = 8;
pub const MAX_SPLINE_CONTROL_POINTS: usize = 1024;
pub const MAX_SPLINE_KNOTS: usize = 2048;
/// Hard cap on deterministic de Boor flatten samples per SPLINE.
pub const MAX_SPLINE_FLATTEN_SAMPLES: usize = 4096;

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

/// Report of what the DXF parser skipped, approximated or dropped.
///
/// * `skipped` maps the upper-case entity type to the number of unsupported entities found
///   in the `ENTITIES` section (sorted by type in stderr output and the warning line).
/// * `approximated` maps a deterministic reason (e.g. `"non-uniform knots"`) to the number
///   of `SPLINE` entities flattened to a polyline via de Boor.
/// * `skipped_splines` counts `SPLINE` entities carrying no control points (fit points only).
/// * `skipped_spline_reasons` counts `SPLINE` entities skipped for a named reason (e.g.
///   `"unsupported degree"`, `"too many control points"`, `"too many knots"`).
/// * `closed_clamped_splines` counts DXF SPLINE entities whose closed flag was cleared
///   because their knot vector is clamped (kept open, matching the plan spline semantics).
/// * `sanitised_layers` holds the distinct raw DXF layer names that were not valid ASCII
///   tokens and were deterministically mapped to one (invalid chars → `_`, max 64 chars).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DxfReport {
    pub skipped: BTreeMap<String, usize>,
    pub approximated: BTreeMap<String, usize>,
    pub skipped_splines: usize,
    pub skipped_spline_reasons: BTreeMap<String, usize>,
    pub closed_clamped_splines: usize,
    pub sanitised_layers: BTreeSet<String>,
}

impl DxfReport {
    /// Total number of unsupported entities skipped.
    pub fn total_skipped(&self) -> usize {
        self.skipped.values().sum()
    }

    /// Total number of splines flattened to polylines.
    pub fn total_approximated(&self) -> usize {
        self.approximated.values().sum()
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

    /// Deterministic warnings for splines flattened to polylines, sorted by reason:
    /// `scarpa-sense: approximated SPLINE (non-uniform knots) as polyline`.
    pub fn approximated_warnings(&self) -> Vec<String> {
        self.approximated
            .iter()
            .map(|(reason, &count)| {
                if count == 1 {
                    format!("scarpa-sense: approximated SPLINE ({reason}) as polyline")
                } else {
                    format!("scarpa-sense: approximated {count} SPLINE entities ({reason}) as polyline")
                }
            })
            .collect()
    }

    /// Deterministic warning for splines skipped because they carry no control points.
    pub fn skipped_splines_warning(&self) -> Option<String> {
        match self.skipped_splines {
            0 => None,
            1 => Some("scarpa-sense: skipped SPLINE (no control points)".to_string()),
            n => Some(format!("scarpa-sense: skipped {n} SPLINE entities (no control points)")),
        }
    }

    /// Deterministic warnings for splines skipped for a named reason, sorted by reason:
    /// `scarpa-sense: skipped SPLINE (unsupported degree)`.
    pub fn skipped_spline_reason_warnings(&self) -> Vec<String> {
        self.skipped_spline_reasons
            .iter()
            .map(|(reason, &count)| {
                if count == 1 {
                    format!("scarpa-sense: skipped SPLINE ({reason})")
                } else {
                    format!("scarpa-sense: skipped {count} SPLINE entities ({reason})")
                }
            })
            .collect()
    }

    /// Deterministic warning for DXF layer names sanitised to plan-safe ASCII tokens.
    pub fn sanitised_layers_warning(&self) -> Option<String> {
        match self.sanitised_layers.len() {
            0 => None,
            1 => Some("scarpa-sense: sanitised 1 layer name to an ASCII token".to_string()),
            n => Some(format!("scarpa-sense: sanitised {n} layer names to ASCII tokens")),
        }
    }

    /// Deterministic warning for DXF closed splines with clamped knots kept open.
    pub fn closed_clamped_warning(&self) -> Option<String> {
        match self.closed_clamped_splines {
            0 => None,
            1 => Some(
                "scarpa-sense: imported SPLINE (closed clamped spline kept open)".to_string(),
            ),
            n => Some(format!(
                "scarpa-sense: imported {n} SPLINE entities (closed clamped spline kept open)"
            )),
        }
    }

    /// All deterministic warning lines in fixed order (unsupported entities, sanitised
    /// layers, skipped fit-point splines, skipped spline reasons, closed clamped splines
    /// kept open, approximated splines).
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(w) = self.skipped_warning() {
            out.push(w);
        }
        if let Some(w) = self.sanitised_layers_warning() {
            out.push(w);
        }
        if let Some(w) = self.skipped_splines_warning() {
            out.push(w);
        }
        out.extend(self.skipped_spline_reason_warnings());
        if let Some(w) = self.closed_clamped_warning() {
            out.push(w);
        }
        out.extend(self.approximated_warnings());
        out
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

/// Split on UTF-8 line endings (CRLF, LF or lone CR) into borrowed slices, dropping trailing
/// blank lines. No normalised copy of the whole input is made.
fn split_lines_borrowed(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut lines: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                lines.push(&text[start..i]);
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    i += 2;
                } else {
                    i += 1;
                }
                start = i;
            }
            b'\n' => {
                lines.push(&text[start..i]);
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    lines.push(&text[start..]);
    while let Some(last) = lines.last() {
        if last.trim().is_empty() {
            lines.pop();
        } else {
            break;
        }
    }
    lines
}

fn parse_pairs(text: &str) -> Result<Vec<Pair>, SenseError> {
    let lines = split_lines_borrowed(text);
    if lines.len() % 2 != 0 {
        return Err(dxf_err(format!(
            "truncated group/value pair: {} lines (a group code has no value line)",
            lines.len()
        )));
    }
    let pair_count = lines.len() / 2;
    if pair_count > MAX_DXF_PAIRS {
        return Err(dxf_err(format!(
            "DXF has too many group/value pairs ({pair_count}; limit {MAX_DXF_PAIRS})"
        )));
    }
    let mut pairs = Vec::with_capacity(pair_count);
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
    if bytes.len() > MAX_DXF_BYTES {
        return Err(dxf_err(format!(
            "DXF input is too large ({} bytes; limit {MAX_DXF_BYTES} bytes)",
            bytes.len()
        )));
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
                if raw.len() >= MAX_DXF_ENTITIES {
                    return Err(dxf_err(format!(
                        "line {}: too many entities in ENTITIES section (limit {MAX_DXF_ENTITIES})",
                        p.line
                    )));
                }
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
        match convert_entity(pairs, ent, opts.units, &mut report)? {
            ConvertOutcome::Entity(entity) => out.push(entity),
            ConvertOutcome::Unsupported => {
                *report.skipped.entry(ent.etype.clone()).or_insert(0) += 1;
            }
            ConvertOutcome::SkippedSplineNoControlPoints => {
                report.skipped_splines += 1;
            }
            // The spline converter recorded a named skip reason in the report.
            ConvertOutcome::SkippedSplineRecorded => {}
        }
    }
    Ok((out, report))
}

enum ConvertOutcome {
    Entity(Entity),
    Unsupported,
    SkippedSplineNoControlPoints,
    SkippedSplineRecorded,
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

/// Maximum byte length of a plan-safe layer token.
pub const MAX_LAYER_TOKEN_BYTES: usize = 64;

/// Deterministic mapping of an arbitrary DXF layer name to a plan-safe ASCII token
/// (`[A-Za-z0-9_\-.#]{1,64}`): every other character becomes `_`, truncated to 64 bytes,
/// empty -> `"0"`. Valid tokens are returned unchanged.
fn sanitize_layer_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if out.len() >= MAX_LAYER_TOKEN_BYTES {
            break;
        }
        let safe = ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '#');
        out.push(if safe { ch } else { '_' });
    }
    if out.is_empty() {
        "0".to_string()
    } else {
        out
    }
}

fn layer_of(pairs: &[Pair], ent: &RawEntity) -> (String, Option<String>) {
    match field(pairs, ent, 8) {
        Some(s) if !s.trim().is_empty() => {
            let trimmed = s.trim();
            let clean = sanitize_layer_name(trimmed);
            if clean == trimmed {
                (clean, None)
            } else {
                (clean, Some(trimmed.to_string()))
            }
        }
        _ => ("0".to_string(), None),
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

/// Convert an AutoCAD LWPOLYLINE bulge `b = tan(θ/4)` to signed millidegrees:
/// `θ = 4·atan(b)`, rounded to the nearest millidegree. A saturated/full-turn angle is
/// clamped just inside the contract's `|θ| < 360000` bound; `b = ±1` is exactly `±180000`.
pub fn bulge_to_mdeg(bulge: f64) -> i64 {
    if bulge == 0.0 {
        return 0;
    }
    if bulge == 1.0 {
        return 180_000;
    }
    if bulge == -1.0 {
        return -180_000;
    }
    let mdeg = (4.0 * bulge.atan()).to_degrees() * 1000.0;
    let mut rounded = mdeg.round() as i64;
    if rounded >= 360_000 {
        rounded = 359_999;
    }
    if rounded <= -360_000 {
        rounded = -359_999;
    }
    rounded
}

fn radians_to_mdeg_raw(rad: f64) -> i64 {
    (rad * (180.0 / std::f64::consts::PI) * 1000.0).round() as i64
}

fn angle_mdeg_from_deg(deg: f64) -> i64 {
    normalize_mdeg((deg * 1000.0).round() as i64)
}

/// `ELLIPSE` start/sweep from parametric angles in radians. Parameters are CCW; an end
/// before the start wraps by +360°, and equal parameters (including the DXF full ellipse
/// `0..2π`) give a full 360000 mdeg sweep.
pub fn ellipse_sweep_mdeg(start_rad: f64, end_rad: f64) -> (i64, i64) {
    let start = normalize_mdeg(radians_to_mdeg_raw(start_rad));
    let end = normalize_mdeg(radians_to_mdeg_raw(end_rad));
    let mut sweep = end - start;
    if sweep <= 0 {
        sweep += 360_000;
    }
    (start, sweep)
}

fn units_to_um(v_units: f64, scale: f64, ent: &RawEntity, what: &str) -> Result<i64, SenseError> {
    let v = v_units * scale;
    if !v.is_finite() || v.abs() > 1e15 {
        return Err(dxf_err(format!(
            "line {}: {}: {what} {} is out of range",
            ent.line, ent.etype, v_units
        )));
    }
    Ok(v.round() as i64)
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

fn convert_entity(
    pairs: &[Pair],
    ent: &RawEntity,
    units: DxfUnits,
    report: &mut DxfReport,
) -> Result<ConvertOutcome, SenseError> {
    let scale = units.um_per_unit();
    if !matches!(
        ent.etype.as_str(),
        "LINE" | "LWPOLYLINE" | "ARC" | "CIRCLE" | "ELLIPSE" | "SPLINE" | "TEXT" | "MTEXT"
    ) {
        return Ok(ConvertOutcome::Unsupported);
    }
    let (layer, sanitised_raw_layer) = layer_of(pairs, ent);
    if let Some(raw) = sanitised_raw_layer {
        report.sanitised_layers.insert(raw);
    }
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
            Ok(ConvertOutcome::Entity(Entity::line(&layer, a, b)))
        }
        "LWPOLYLINE" => {
            let flags = num(pairs, ent, 70)?.unwrap_or(0.0).round() as i64;
            let closed = flags & 1 != 0;
            let declared = num(pairs, ent, 90)?.map(|v| v.round() as i64);
            let mut pts: Vec<[i64; 2]> = Vec::new();
            let mut bulges: Vec<Option<f64>> = Vec::new();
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
                        bulges.push(None);
                    }
                    42 => {
                        let bulge = parse_f64_value(ent, pair)?;
                        let slot = bulges.last_mut().ok_or_else(|| {
                            dxf_err(format!(
                                "line {}: LWPOLYLINE: group 42 bulge appears before any vertex",
                                pair.line
                            ))
                        })?;
                        *slot = Some(bulge);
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
                bulges.pop();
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
            let mdeg: Vec<i64> = bulges
                .iter()
                .map(|b| bulge_to_mdeg(b.unwrap_or(0.0)))
                .collect();
            let pts_len = pts.len();
            let bulges_mdeg = if mdeg.iter().all(|&v| v == 0) { Vec::new() } else { mdeg };
            debug_assert!(bulges_mdeg.is_empty() || bulges_mdeg.len() == pts_len);
            Ok(ConvertOutcome::Entity(Entity::polyline_with_bulges(
                &layer,
                pts,
                closed,
                bulges_mdeg,
            )))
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
                Ok(ConvertOutcome::Entity(Entity::circle(&layer, center, radius)))
            } else {
                Ok(ConvertOutcome::Entity(Entity::arc(&layer, center, radius, start_mdeg, sweep_mdeg)))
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
            Ok(ConvertOutcome::Entity(Entity::circle(&layer, center, radius)))
        }
        "ELLIPSE" => {
            let center = point_um(pairs, ent, 10, 20, scale, "centre")?;
            let mx_units = req_num(pairs, ent, 11, "major-axis endpoint x")?;
            let my_units = req_num(pairs, ent, 21, "major-axis endpoint y")?;
            let major_len_units = mx_units.hypot(my_units);
            if !(major_len_units > 0.0) {
                return Err(dxf_err(format!(
                    "line {}: ELLIPSE: major-axis vector has zero length",
                    ent.line
                )));
            }
            let major_radius_um = units_to_um(major_len_units, scale, ent, "major radius")?;
            if major_radius_um <= 0 {
                return Err(dxf_err(format!(
                    "line {}: ELLIPSE: major radius must round to a positive integer of um, got {}",
                    ent.line, major_radius_um
                )));
            }
            let ratio = req_num(pairs, ent, 40, "minor/major axis ratio")?;
            if !(ratio > 0.0 && ratio <= 1.0) {
                return Err(dxf_err(format!(
                    "line {}: ELLIPSE: group 40 ratio must be in (0, 1], got {}",
                    ent.line, ratio
                )));
            }
            let minor_radius_um = ((major_radius_um as f64) * ratio).round() as i64;
            if minor_radius_um <= 0 {
                return Err(dxf_err(format!(
                    "line {}: ELLIPSE: minor radius must be positive (major {} um × ratio {}), got {} um",
                    ent.line, major_radius_um, ratio, minor_radius_um
                )));
            }
            let minor_radius_um = minor_radius_um.min(major_radius_um);
            let rotation_mdeg = angle_mdeg_from_deg(my_units.atan2(mx_units).to_degrees());
            // DXF defaults are start 0 and end 2π (full ellipse).
            let start_rad = num(pairs, ent, 41)?.unwrap_or(0.0);
            let end_rad = num(pairs, ent, 42)?.unwrap_or(2.0 * std::f64::consts::PI);
            let (start_mdeg, sweep_mdeg) = ellipse_sweep_mdeg(start_rad, end_rad);
            Ok(ConvertOutcome::Entity(Entity::ellipse(
                &layer,
                center,
                major_radius_um,
                minor_radius_um,
                rotation_mdeg,
                start_mdeg,
                sweep_mdeg,
            )))
        }
        "SPLINE" => convert_spline(pairs, ent, scale, &layer, report),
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
            Ok(ConvertOutcome::Entity(Entity::text(&layer, position, height_um, rotation_mdeg, text)))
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
            Ok(ConvertOutcome::Entity(Entity::text(&layer, position, height_um, rotation_mdeg, text)))
        }
        // Unknown entity types (INSERT, HATCH, DIMENSION, …) are skipped, never guessed.
        _ => Ok(ConvertOutcome::Unsupported),
    }
}

fn convert_spline(
    pairs: &[Pair],
    ent: &RawEntity,
    scale: f64,
    layer: &str,
    report: &mut DxfReport,
) -> Result<ConvertOutcome, SenseError> {
    let flags = num(pairs, ent, 70)?.unwrap_or(0.0).round() as i64;
    let closed_flag = flags & 1 != 0;
    let degree = num(pairs, ent, 71)?.map(|v| v.round() as i64).unwrap_or(3);
    let declared_knots = num(pairs, ent, 72)?.map(|v| v.round() as i64);
    let declared_ctrl = num(pairs, ent, 73)?.map(|v| v.round() as i64);

    let mut knots: Vec<f64> = Vec::new();
    let mut ctrl_units: Vec<[f64; 2]> = Vec::new();
    let mut weights: Vec<f64> = Vec::new();
    let mut total_knots: usize = 0;
    let mut total_ctrl: usize = 0;
    let mut total_weights: usize = 0;
    let mut pending_x: Option<f64> = None;
    for &idx in &ent.fields {
        let pair = &pairs[idx];
        match pair.code {
            40 => {
                let k = parse_f64_value(ent, pair)?;
                total_knots = total_knots.saturating_add(1);
                if knots.len() < MAX_SPLINE_KNOTS {
                    knots.push(k);
                }
            }
            41 => {
                let w = parse_f64_value(ent, pair)?;
                if !(w > 0.0) {
                    return Err(dxf_err(format!(
                        "line {}: SPLINE: weight (group 41) must be positive, got {}",
                        pair.line, w
                    )));
                }
                total_weights = total_weights.saturating_add(1);
                if weights.len() < MAX_SPLINE_CONTROL_POINTS {
                    weights.push(w);
                }
            }
            10 => {
                if pending_x.is_some() {
                    return Err(dxf_err(format!(
                        "line {}: SPLINE: group 10 without a matching group 20",
                        pair.line
                    )));
                }
                pending_x = Some(parse_f64_value(ent, pair)?);
            }
            20 => {
                let y = parse_f64_value(ent, pair)?;
                let x = pending_x.take().ok_or_else(|| {
                    dxf_err(format!(
                        "line {}: SPLINE: group 20 without a preceding group 10",
                        pair.line
                    ))
                })?;
                total_ctrl = total_ctrl.saturating_add(1);
                if ctrl_units.len() < MAX_SPLINE_CONTROL_POINTS {
                    ctrl_units.push([x, y]);
                }
            }
            _ => {}
        }
    }
    if pending_x.is_some() {
        return Err(dxf_err(format!(
            "line {}: SPLINE: trailing group 10 without group 20",
            ent.line
        )));
    }
    if let Some(n) = declared_knots {
        if n != total_knots as i64 {
            return Err(dxf_err(format!(
                "line {}: SPLINE: group 72 declares {} knots but {} were read",
                ent.line, n, total_knots
            )));
        }
    }
    if let Some(n) = declared_ctrl {
        if n != total_ctrl as i64 {
            return Err(dxf_err(format!(
                "line {}: SPLINE: group 73 declares {} control points but {} were read",
                ent.line, n, total_ctrl
            )));
        }
    }
    if total_ctrl == 0 {
        // Fit-point-only spline: no control polygon to carry, never guessed.
        return Ok(ConvertOutcome::SkippedSplineNoControlPoints);
    }
    if total_ctrl > MAX_SPLINE_CONTROL_POINTS {
        *report
            .skipped_spline_reasons
            .entry("too many control points".to_string())
            .or_insert(0) += 1;
        return Ok(ConvertOutcome::SkippedSplineRecorded);
    }
    if total_knots > MAX_SPLINE_KNOTS {
        *report
            .skipped_spline_reasons
            .entry("too many knots".to_string())
            .or_insert(0) += 1;
        return Ok(ConvertOutcome::SkippedSplineRecorded);
    }
    if total_weights != 0 && total_weights != total_ctrl {
        return Err(dxf_err(format!(
            "line {}: SPLINE: {} weights (group 41) for {} control points",
            ent.line, total_weights, total_ctrl
        )));
    }
    if degree < 1 {
        return Err(dxf_err(format!(
            "line {}: SPLINE: degree must be at least 1, got {}",
            ent.line, degree
        )));
    }
    if degree > MAX_SPLINE_FLATTEN_DEGREE {
        *report
            .skipped_spline_reasons
            .entry("unsupported degree".to_string())
            .or_insert(0) += 1;
        return Ok(ConvertOutcome::SkippedSplineRecorded);
    }
    let n = total_ctrl;
    let p = degree as usize;
    if p > n - 1 {
        return Err(dxf_err(format!(
            "line {}: SPLINE: degree {} needs at least {} control points, got {}",
            ent.line,
            degree,
            degree + 1,
            n
        )));
    }
    let non_unit_weights = weights.iter().any(|w| (w - 1.0).abs() > 1e-9);
    let uniform = uniform_clamped_knots(&knots, n, p);
    if (1..=MAX_SPLINE_DIRECT_DEGREE).contains(&degree) && !non_unit_weights && uniform {
        let mut ctrl_um = Vec::with_capacity(n);
        for &[x, y] in &ctrl_units {
            ctrl_um.push([
                units_to_um(x, scale, ent, "control point x")?,
                units_to_um(y, scale, ent, "control point y")?,
            ]);
        }
        // A clamped knot vector defines the open clamped curve over its control points;
        // `closed` in scarpa.plan/1 means periodic control-polygon wrap, so a DXF closed
        // flag on clamped knots is kept open (exact clamped geometry, never rewritten).
        if closed_flag {
            report.closed_clamped_splines += 1;
        }
        return Ok(ConvertOutcome::Entity(Entity::spline(
            layer, ctrl_um, degree, false,
        )));
    }

    let expected_knots = n + p + 1;
    if total_knots != expected_knots {
        return Err(dxf_err(format!(
            "line {}: SPLINE: expected {} knots for {} control points of degree {}, got {}",
            ent.line, expected_knots, n, degree, total_knots
        )));
    }
    let reason = if !(1..=MAX_SPLINE_DIRECT_DEGREE).contains(&degree) {
        "unsupported degree"
    } else if !uniform {
        "non-uniform knots"
    } else {
        "rational weights"
    };
    let clamped = knots_are_clamped(&knots, n, p);
    let flatten_closed = if clamped {
        if closed_flag {
            report.closed_clamped_splines += 1;
        }
        false
    } else {
        closed_flag
    };
    let pts = flatten_spline(&knots, &ctrl_units, &weights, p, flatten_closed, scale, ent)?;
    *report.approximated.entry(reason.to_string()).or_insert(0) += 1;
    Ok(ConvertOutcome::Entity(Entity::polyline(
        layer,
        pts,
        flatten_closed,
    )))
}

/// True when the knot vector has `p+1` equal end knots at both ends (within tolerance),
/// i.e. a clamped (open-curve) B-spline rather than a periodic/non-clamped one.
fn knots_are_clamped(knots: &[f64], n: usize, p: usize) -> bool {
    if p == 0 || n <= p {
        return false;
    }
    let Some(expected_len) = n.checked_add(p).and_then(|v| v.checked_add(1)) else {
        return false;
    };
    if knots.len() != expected_len || !knots.iter().all(|k| k.is_finite()) {
        return false;
    }
    let min = knots[0];
    let max = knots[n + p];
    let Some(span) = (max > min).then_some(max - min) else {
        return false;
    };
    if !span.is_finite() {
        return false;
    }
    let tol = 1e-6 * span;
    (0..=p).all(|i| (knots[i] - min).abs() <= tol)
        && (n..=n + p).all(|i| (knots[i] - max).abs() <= tol)
}

/// Clamped uniform knot vector check up to a positive affine rescaling of the parameter:
/// `p+1` equal end knots, `p+1` equal end knots and evenly spaced interior knots. Returns
/// false for non-finite knots, overflowed domains and degenerate (zero-width) spans.
fn uniform_clamped_knots(knots: &[f64], n: usize, p: usize) -> bool {
    if n <= p {
        return false;
    }
    let Some(expected_len) = n.checked_add(p).and_then(|v| v.checked_add(1)) else {
        return false;
    };
    if knots.len() != expected_len || !knots.iter().all(|k| k.is_finite()) {
        return false;
    }
    let min = knots[0];
    let max = knots[n + p];
    if !(max > min) {
        return false;
    }
    let span = max - min;
    if !span.is_finite() || span <= 0.0 {
        return false;
    }
    let tol = 1e-6 * span;
    if !tol.is_finite() || tol <= 0.0 {
        return false;
    }
    for i in 0..=p {
        if (knots[i] - min).abs() > tol {
            return false;
        }
    }
    for i in n..=n + p {
        if (knots[i] - max).abs() > tol {
            return false;
        }
    }
    let segments = (n - p) as f64;
    for i in (p + 1)..n {
        let expected = min + span * ((i - p) as f64) / segments;
        if !expected.is_finite() || (knots[i] - expected).abs() > tol {
            return false;
        }
    }
    true
}

/// Deterministic de Boor evaluation on a (possibly non-uniform) B-spline with optional
/// rational weights; returns the curve point in drawing units.
fn de_boor_homogeneous(
    knots: &[f64],
    ctrl: &[[f64; 2]],
    weights: &[f64],
    p: usize,
    t: f64,
) -> [f64; 2] {
    let n = ctrl.len();
    // Caller guarantees n > p and knots.len() == n + p + 1; stay defensive regardless.
    if n == 0 || p >= n || knots.len() < n + p + 1 || ctrl.len() != n {
        return [f64::NAN, f64::NAN];
    }
    // Span k in [p, n-1] with knots[k] <= t < knots[k+1], or k = n-1 at t = knots[n].
    let k = if !t.is_finite() || t >= knots[n] {
        n - 1
    } else {
        let mut lo = p;
        let mut hi = n;
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if knots[mid] <= t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo.min(n - 1)
    };
    let weight_at = |idx: usize| -> f64 {
        if weights.is_empty() {
            1.0
        } else {
            let w = weights[idx];
            if w.is_finite() && w > 0.0 {
                w
            } else {
                1.0
            }
        }
    };
    let mut d: Vec<[f64; 3]> = (0..=p)
        .map(|j| {
            let idx = k + j - p;
            let w = weight_at(idx);
            [ctrl[idx][0] * w, ctrl[idx][1] * w, w]
        })
        .collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = k + j - p;
            let denom = knots[i + p + 1 - r] - knots[i];
            let alpha = if !denom.is_finite() || denom == 0.0 {
                0.0
            } else {
                let a = (t - knots[i]) / denom;
                if a.is_finite() {
                    a
                } else {
                    0.0
                }
            };
            let (a, b) = (d[j - 1], d[j]);
            d[j] = [
                a[0] + (b[0] - a[0]) * alpha,
                a[1] + (b[1] - a[1]) * alpha,
                a[2] + (b[2] - a[2]) * alpha,
            ];
        }
    }
    let w = d[p][2];
    if !w.is_finite() || w.abs() < 1e-12 {
        [d[p][0], d[p][1]]
    } else {
        [d[p][0] / w, d[p][1] / w]
    }
}

/// Flatten a spline to a deterministic integer-µm polyline (samples over the knot domain).
fn flatten_spline(
    knots: &[f64],
    ctrl: &[[f64; 2]],
    weights: &[f64],
    p: usize,
    closed: bool,
    scale: f64,
    ent: &RawEntity,
) -> Result<Vec<[i64; 2]>, SenseError> {
    let n = ctrl.len();
    let expected_knots = n
        .checked_add(p)
        .and_then(|v| v.checked_add(1))
        .unwrap_or(usize::MAX);
    if n == 0 || p >= n || knots.len() != expected_knots {
        return Err(dxf_err(format!(
            "line {}: SPLINE: invalid knot/control layout for de Boor ({} knots, {} points, degree {})",
            ent.line,
            knots.len(),
            n,
            p
        )));
    }
    let t0 = knots[p];
    let t1 = knots[n];
    let span = t1 - t0;
    if !t0.is_finite() || !t1.is_finite() || !span.is_finite() || !(span > 0.0) {
        return Err(dxf_err(format!(
            "line {}: SPLINE: degenerate or non-finite knot domain ({}..{})",
            ent.line, t0, t1
        )));
    }
    let steps = 32usize
        .saturating_mul(n.saturating_add(p))
        .clamp(64, MAX_SPLINE_FLATTEN_SAMPLES);
    let mut pts: Vec<[i64; 2]> = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = if i == 0 {
            t0
        } else if i == steps {
            t1
        } else {
            t0 + span * (i as f64) / (steps as f64)
        };
        if !t.is_finite() {
            return Err(dxf_err(format!(
                "line {}: SPLINE: non-finite sample parameter while flattening",
                ent.line
            )));
        }
        let q = de_boor_homogeneous(knots, ctrl, weights, p, t);
        if !q[0].is_finite() || !q[1].is_finite() {
            return Err(dxf_err(format!(
                "line {}: SPLINE: non-finite point while flattening",
                ent.line
            )));
        }
        let x = units_to_um(q[0], scale, ent, "spline point x")?;
        let y = units_to_um(q[1], scale, ent, "spline point y")?;
        if pts.last() != Some(&[x, y]) {
            pts.push([x, y]);
        }
    }
    if closed && pts.len() >= 2 && pts.first() == pts.last() {
        pts.pop();
    }
    if pts.len() < 2 {
        return Err(dxf_err(format!(
            "line {}: SPLINE: flattened curve has fewer than 2 distinct points",
            ent.line
        )));
    }
    Ok(pts)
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
    fn bulge_and_ellipse_angle_helpers() {
        assert_eq!(bulge_to_mdeg(0.0), 0);
        assert_eq!(bulge_to_mdeg(1.0), 180_000);
        assert_eq!(bulge_to_mdeg(-1.0), -180_000);
        assert_eq!(bulge_to_mdeg(0.5), 106_260);
        assert_eq!(bulge_to_mdeg(-0.5), -106_260);
        assert_eq!(bulge_to_mdeg(2.0), 253_740);
        assert_eq!(bulge_to_mdeg(1e300), 359_999);
        assert_eq!(bulge_to_mdeg(-1e300), -359_999);
        assert_eq!(ellipse_sweep_mdeg(0.0, std::f64::consts::TAU), (0, 360_000));
        assert_eq!(ellipse_sweep_mdeg(0.0, 0.0), (0, 360_000));
        assert_eq!(
            ellipse_sweep_mdeg(
                3.0 * std::f64::consts::FRAC_PI_2,
                std::f64::consts::FRAC_PI_2
            ),
            (270_000, 180_000)
        );
    }

    #[test]
    fn uniform_clamped_knots_recognition() {
        // Cubic, 4 control points: 0,0,0,0,1,1,1,1.
        let k = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        assert!(uniform_clamped_knots(&k, 4, 3));
        // Affine rescale of the parameter domain is still clamped uniform.
        let scaled = [0.0, 0.0, 0.0, 0.0, 5.0, 5.0, 5.0, 5.0];
        assert!(uniform_clamped_knots(&scaled, 4, 3));
        // Quadratic, 5 control points: 0,0,0,1,2,3,3,3.
        let q = [0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0];
        assert!(uniform_clamped_knots(&q, 5, 2));
        // Non-uniform interior knot.
        let bad = [0.0, 0.0, 0.0, 1.0, 2.5, 3.0, 3.0, 3.0];
        assert!(!uniform_clamped_knots(&bad, 5, 2));
        // Not clamped.
        let unclamped = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
        assert!(!uniform_clamped_knots(&unclamped, 4, 3));
        // Wrong knot count.
        assert!(!uniform_clamped_knots(&k[..7], 4, 3));
    }

    #[test]
    fn de_boor_matches_known_cubic_bezier() {
        // Clamped cubic Bezier with control points (0,0), (0,10), (10,10), (10,0).
        let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let ctrl = [[0.0, 0.0], [0.0, 10.0], [10.0, 10.0], [10.0, 0.0]];
        assert_eq!(de_boor_homogeneous(&knots, &ctrl, &[], 3, 0.0), [0.0, 0.0]);
        assert_eq!(de_boor_homogeneous(&knots, &ctrl, &[], 3, 1.0), [10.0, 0.0]);
        let mid = de_boor_homogeneous(&knots, &ctrl, &[], 3, 0.5);
        assert!((mid[0] - 5.0).abs() < 1e-9, "{mid:?}");
        assert!((mid[1] - 7.5).abs() < 1e-9, "{mid:?}");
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
