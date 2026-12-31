//! SVG text/probe helpers for render assertions.
//!
//! The contract does not fix SVG markup, only its content: root `<svg>`,
//! title/register block (`FACTS 0 / DERIVED n / ESTIMATES 0 / PROPOSED p`,
//! `not claimed`), proposed entities dashed in `#7C3AED` with a `PROPOSED`
//! marker, and byte-identical output on re-run. We check the rendered text
//! content (XML tags stripped) rather than a particular element structure.

/// Strip XML tags, keeping text nodes, so register/title text split across
/// `<tspan>`/`<text>` elements is still found as plain text.
pub fn svg_plain_text(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut in_tag = false;
    for ch in svg.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                // Separate text nodes so adjacent `<text>` elements do not
                // glue tokens together.
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Decode the few XML entities that could appear in register/title text.
pub fn xml_unescape_basic(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

pub struct SvgExpectations<'a> {
    /// Plan name expected in the title block (when non-empty).
    pub plan_name: &'a str,
    /// Whether the render includes proposed geometry, which must carry the
    /// `#7C3AED` ghost colour (case-insensitive hex check on raw markup).
    pub proposed_geometry: bool,
}

pub fn check_svg(svg: &str, exp: &SvgExpectations<'_>) -> Result<(), String> {
    if !svg.contains("<svg") {
        return Err("SVG output lacks an `<svg` root element".to_string());
    }
    let text = xml_unescape_basic(&svg_plain_text(svg));
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for (needle, label) in [
        ("PROPOSED", "`PROPOSED` marker/register"),
        ("FACTS 0", "register `FACTS 0`"),
        ("DERIVED", "register `DERIVED`"),
        ("ESTIMATES 0", "register `ESTIMATES 0`"),
        ("not claimed", "`not claimed` register note"),
    ] {
        if !compact.contains(needle) {
            return Err(format!("SVG title/register text lacks {}", label));
        }
    }
    if !exp.plan_name.trim().is_empty() && !compact.contains(exp.plan_name.trim()) {
        return Err(format!(
            "SVG title/register text lacks plan name `{}`",
            exp.plan_name
        ));
    }
    if exp.proposed_geometry {
        let lower = svg.to_ascii_lowercase();
        if !lower.contains("#7c3aed") {
            return Err(
                "SVG for proposed entities lacks the `#7C3AED` ghost colour required for PROPOSED"
                    .to_string(),
            );
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Schema-10 sheet/viewport SVG probes
// ---------------------------------------------------------------------------

use std::collections::BTreeMap;

/// Axis-aligned rectangle in SVG user units (px at 96 dpi).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SvgRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl SvgRect {
    pub fn matches(&self, other: &SvgRect, tol: f64) -> bool {
        (self.x - other.x).abs() <= tol
            && (self.y - other.y).abs() <= tol
            && (self.width - other.width).abs() <= tol
            && (self.height - other.height).abs() <= tol
    }
}

/// One scanned SVG element with its inherited clip-path/transform context.
#[derive(Debug, Clone)]
pub struct SvgElement {
    pub tag: String,
    pub attrs: BTreeMap<String, String>,
    /// All clip-path refs active on the element (ancestors + own).
    pub clip_refs: Vec<String>,
    /// Transform strings active on the element (ancestors + own, outer first).
    pub transforms: Vec<String>,
    pub in_defs: bool,
    pub in_clip_path: bool,
    pub clip_path_id: Option<String>,
}

#[derive(Debug, Clone)]
struct OpenFrame {
    tag: String,
    clip_refs: Vec<String>,
    transforms: Vec<String>,
    in_defs: bool,
    in_clip_path: bool,
    clip_path_id: Option<String>,
}

fn parse_attrs(tag_inner: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let bytes = tag_inner.as_bytes();
    let mut i = 0usize;
    // Skip tag name.
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = tag_inner[name_start..i].to_string();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1; // '='
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        if quote == b'"' || quote == b'\'' {
            i += 1;
            let val_start = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            let val = tag_inner[val_start..i].to_string();
            if i < bytes.len() {
                i += 1;
            }
            if !name.is_empty() {
                out.insert(name, val);
            }
        } else {
            let val_start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let val = tag_inner[val_start..i].to_string();
            if !name.is_empty() {
                out.insert(name, val);
            }
        }
    }
    out
}

fn url_ref(value: &str) -> Option<String> {
    let v = value.trim();
    let inner = v.strip_prefix("url(#")?.strip_suffix(')')?;
    Some(inner.trim().to_string())
}

fn is_void_svg_tag(tag: &str) -> bool {
    matches!(
        tag,
        "rect" | "line" | "circle" | "ellipse" | "path" | "polyline" | "polygon" | "stop"
            | "image" | "use" | "tspan"
    )
}

/// Scan SVG start/end tags into a flat element list with inherited clip refs
/// and transform chains. Comments, declarations and CDATA are skipped.
pub fn scan_svg_elements(svg: &str) -> Vec<SvgElement> {
    let bytes = svg.as_bytes();
    let mut out = Vec::new();
    let mut stack: Vec<OpenFrame> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &svg[i..];
        if rest.starts_with("<!--") {
            i += rest.find("-->").map(|p| p + 3).unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with("<?") {
            i += rest.find("?>").map(|p| p + 2).unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            i += rest.find("]]>").map(|p| p + 3).unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with("</") {
            if let Some(end) = rest.find('>') {
                let tag = rest[2..end].trim().to_string();
                if let Some(pos) = stack.iter().rposition(|f| f.tag == tag) {
                    stack.truncate(pos);
                }
                i += end + 1;
                continue;
            } else {
                break;
            }
        }
        // Start tag: find closing '>' outside quoted attribute values.
        let mut j = i + 1;
        let mut quote: Option<u8> = None;
        while j < bytes.len() {
            let b = bytes[j];
            match quote {
                Some(q) => {
                    if b == q {
                        quote = None;
                    }
                }
                None => {
                    if b == b'"' || b == b'\'' {
                        quote = Some(b);
                    } else if b == b'>' {
                        break;
                    }
                }
            }
            j += 1;
        }
        if j >= bytes.len() {
            break;
        }
        let content = &svg[i + 1..j];
        let self_closing = content.trim_end().ends_with('/');
        let inner = content.trim_end().trim_end_matches('/').trim();
        let tag = inner
            .split(|c: char| c.is_ascii_whitespace())
            .next()
            .unwrap_or("")
            .to_string();
        if !tag.is_empty() {
            let attrs = parse_attrs(inner);
            let parent = stack.last();
            let mut clip_refs = parent.map(|f| f.clip_refs.clone()).unwrap_or_default();
            if let Some(cp) = attrs.get("clip-path").and_then(|v| url_ref(v)) {
                clip_refs.push(cp);
            }
            let mut transforms = parent.map(|f| f.transforms.clone()).unwrap_or_default();
            if let Some(t) = attrs.get("transform") {
                if !t.trim().is_empty() {
                    transforms.push(t.clone());
                }
            }
            let parent_defs = parent.map(|f| f.in_defs).unwrap_or(false);
            let parent_clip = parent.map(|f| f.in_clip_path).unwrap_or(false);
            let in_defs = parent_defs || tag == "defs";
            let in_clip_path = parent_clip || tag == "clipPath";
            let clip_path_id = if tag == "clipPath" {
                attrs.get("id").cloned()
            } else {
                parent.and_then(|f| f.clip_path_id.clone())
            };
            out.push(SvgElement {
                tag: tag.clone(),
                attrs: attrs.clone(),
                clip_refs: clip_refs.clone(),
                transforms: transforms.clone(),
                in_defs,
                in_clip_path,
                clip_path_id: clip_path_id.clone(),
            });
            if !self_closing && !is_void_svg_tag(&tag) {
                stack.push(OpenFrame {
                    tag,
                    clip_refs,
                    transforms,
                    in_defs,
                    in_clip_path,
                    clip_path_id,
                });
            }
        }
        i = j + 1;
    }
    out
}

pub fn attrs_f64(el: &SvgElement, key: &str) -> Option<f64> {
    el.attrs
        .get(key)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

pub fn rect_from_attrs(el: &SvgElement) -> Option<SvgRect> {
    let width = attrs_f64(el, "width")?;
    let height = attrs_f64(el, "height")?;
    let x = attrs_f64(el, "x").unwrap_or(0.0);
    let y = attrs_f64(el, "y").unwrap_or(0.0);
    Some(SvgRect {
        x,
        y,
        width,
        height,
    })
}

/// `<clipPath id="..."><rect .../></clipPath>` rectangles found in the SVG.
pub fn clip_path_rects(svg: &str) -> Vec<(String, SvgRect)> {
    let mut out = Vec::new();
    for el in scan_svg_elements(svg) {
        if el.tag == "rect" && el.in_clip_path {
            if let Some(rect) = rect_from_attrs(&el) {
                out.push((el.clip_path_id.clone().unwrap_or_default(), rect));
            }
        }
    }
    out
}

pub fn elements_with_entity<'a>(els: &'a [SvgElement], id: &str) -> Vec<&'a SvgElement> {
    els.iter()
        .filter(|el| el.attrs.get("data-entity").map(|s| s.as_str()) == Some(id))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    pub fn identity() -> Affine {
        Affine {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    pub fn mul(self, rhs: Affine) -> Affine {
        Affine {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            e: self.a * rhs.e + self.c * rhs.f + self.e,
            f: self.b * rhs.e + self.d * rhs.f + self.f,
        }
    }

    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }
}

fn parse_number_list(args: &str) -> Vec<f64> {
    args.replace(',', " ")
        .split_whitespace()
        .filter_map(|t| t.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .collect()
}

fn transform_function_matrix(name: &str, args: &[f64]) -> Result<Affine, String> {
    let deg = |v: f64| v * std::f64::consts::PI / 180.0;
    match name {
        "translate" => {
            if args.is_empty() || args.len() > 2 {
                return Err(format!("translate takes 1 or 2 args, got {:?}", args));
            }
            Ok(Affine {
                a: 1.0,
                b: 0.0,
                c: 0.0,
                d: 1.0,
                e: args[0],
                f: args.get(1).copied().unwrap_or(0.0),
            })
        }
        "scale" => {
            if args.is_empty() || args.len() > 2 {
                return Err(format!("scale takes 1 or 2 args, got {:?}", args));
            }
            let sx = args[0];
            let sy = args.get(1).copied().unwrap_or(sx);
            Ok(Affine {
                a: sx,
                b: 0.0,
                c: 0.0,
                d: sy,
                e: 0.0,
                f: 0.0,
            })
        }
        "rotate" => {
            if args.is_empty() || args.len() == 2 || args.len() > 3 {
                return Err(format!("rotate takes 1 or 3 args, got {:?}", args));
            }
            let (s, c) = deg(args[0]).sin_cos();
            let r = Affine {
                a: c,
                b: s,
                c: -s,
                d: c,
                e: 0.0,
                f: 0.0,
            };
            if args.len() == 3 {
                let (cx, cy) = (args[1], args[2]);
                let to_origin = Affine {
                    a: 1.0,
                    b: 0.0,
                    c: 0.0,
                    d: 1.0,
                    e: -cx,
                    f: -cy,
                };
                let back = Affine {
                    a: 1.0,
                    b: 0.0,
                    c: 0.0,
                    d: 1.0,
                    e: cx,
                    f: cy,
                };
                Ok(back.mul(r).mul(to_origin))
            } else {
                Ok(r)
            }
        }
        "matrix" => {
            if args.len() != 6 {
                return Err(format!("matrix takes 6 args, got {:?}", args));
            }
            Ok(Affine {
                a: args[0],
                b: args[1],
                c: args[2],
                d: args[3],
                e: args[4],
                f: args[5],
            })
        }
        "skewX" | "skewY" => {
            if args.len() != 1 {
                return Err(format!("{} takes 1 arg, got {:?}", name, args));
            }
            let t = deg(args[0]).tan();
            if name == "skewX" {
                Ok(Affine {
                    a: 1.0,
                    b: 0.0,
                    c: t,
                    d: 1.0,
                    e: 0.0,
                    f: 0.0,
                })
            } else {
                Ok(Affine {
                    a: 1.0,
                    b: t,
                    c: 0.0,
                    d: 1.0,
                    e: 0.0,
                    f: 0.0,
                })
            }
        }
        other => Err(format!("unknown SVG transform `{}`", other)),
    }
}

/// Compose an element's ancestor+own transform list (outer first). SVG
/// transform lists apply right-to-left to points; we accumulate `m = m * fn`.
pub fn parse_svg_transforms(list: &[String]) -> Result<Affine, String> {
    let mut m = Affine::identity();
    for transform in list {
        let mut rest = transform.trim();
        while !rest.is_empty() {
            let open = rest
                .find('(')
                .ok_or_else(|| format!("malformed SVG transform `{}`", transform))?;
            let name = rest[..open].trim().to_string();
            let close = rest[open + 1..]
                .find(')')
                .ok_or_else(|| format!("malformed SVG transform `{}`", transform))?;
            let args = parse_number_list(&rest[open + 1..open + 1 + close]);
            let fn_m = transform_function_matrix(&name, &args)?;
            m = m.mul(fn_m);
            rest = rest[open + 1 + close + 1..].trim();
        }
    }
    Ok(m)
}

pub fn element_transform(el: &SvgElement) -> Result<Affine, String> {
    parse_svg_transforms(&el.transforms)
}

/// Baked or transformed `(x1,y1)-(x2,y2)` endpoints of line/path entities
/// carrying `data-entity="id"`. Returns one pair per matching element.
pub fn entity_line_endpoints_px(
    els: &[SvgElement],
    id: &str,
) -> Result<Vec<((f64, f64), (f64, f64))>, String> {
    let mut out = Vec::new();
    for el in elements_with_entity(els, id) {
        let m = element_transform(el)?;
        match el.tag.as_str() {
            "line" => {
                let x1 = attrs_f64(el, "x1").ok_or("line lacks x1")?;
                let y1 = attrs_f64(el, "y1").ok_or("line lacks y1")?;
                let x2 = attrs_f64(el, "x2").ok_or("line lacks x2")?;
                let y2 = attrs_f64(el, "y2").ok_or("line lacks y2")?;
                out.push((m.apply(x1, y1), m.apply(x2, y2)));
            }
            "polyline" | "polygon" => {
                let pts = el.attrs.get("points").ok_or("polyline lacks points")?;
                let nums = parse_number_list(pts);
                if nums.len() >= 4 {
                    let a = m.apply(nums[0], nums[1]);
                    let b = m.apply(nums[nums.len() - 2], nums[nums.len() - 1]);
                    out.push((a, b));
                }
            }
            "path" => {
                let d = el.attrs.get("d").ok_or("path lacks d")?;
                // Take the first M/L coordinate pair and the last pair in d
                // (sufficient for straight model/paper lines rendered as paths).
                let nums = parse_number_list(
                    &d.replace(|c: char| c.is_ascii_alphabetic(), " "),
                );
                if nums.len() >= 4 {
                    let a = m.apply(nums[0], nums[1]);
                    let b = m.apply(nums[nums.len() - 2], nums[nums.len() - 1]);
                    out.push((a, b));
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

/// Any element carrying `data-entity="id"` whose active clip refs include
/// `clip_id` (or, when `clip_id` is empty, any clip ref).
pub fn entity_clipped_by(els: &[SvgElement], id: &str, clip_id: Option<&str>) -> bool {
    elements_with_entity(els, id).iter().any(|el| match clip_id {
        Some(cid) => el.clip_refs.iter().any(|r| r == cid),
        None => !el.clip_refs.is_empty(),
    })
}

/// Visible (non-defs, non-clipPath) `<rect>` elements matching `target`.
pub fn visible_rects_matching(svg: &str, target: &SvgRect, tol: f64) -> Vec<String> {
    let mut out = Vec::new();
    for el in scan_svg_elements(svg) {
        if el.tag != "rect" || el.in_defs || el.in_clip_path {
            continue;
        }
        if let Some(r) = rect_from_attrs(&el) {
            if r.matches(target, tol) {
                out.push(format!(
                    "rect at ({:.3},{:.3}) {:.3}x{:.3}",
                    r.x, r.y, r.width, r.height
                ));
            }
        }
    }
    out
}

/// Visible `<line>` elements (no `data-entity`) that exactly draw an edge of
/// `target` — a plotted viewport frame would be caught here.
pub fn visible_frame_lines_on_rect(svg: &str, target: &SvgRect, tol: f64) -> Vec<String> {
    let edges = [
        ((target.x, target.y), (target.x + target.width, target.y)),
        (
            (target.x + target.width, target.y),
            (target.x + target.width, target.y + target.height),
        ),
        (
            (target.x + target.width, target.y + target.height),
            (target.x, target.y + target.height),
        ),
        ((target.x, target.y + target.height), (target.x, target.y)),
    ];
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol;
    let mut out = Vec::new();
    for el in scan_svg_elements(svg) {
        if el.tag != "line" || el.in_defs || el.attrs.contains_key("data-entity") {
            continue;
        }
        let Ok(m) = element_transform(&el) else {
            continue;
        };
        let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
            attrs_f64(&el, "x1"),
            attrs_f64(&el, "y1"),
            attrs_f64(&el, "x2"),
            attrs_f64(&el, "y2"),
        ) else {
            continue;
        };
        let a = m.apply(x1, y1);
        let b = m.apply(x2, y2);
        for (ea, eb) in edges {
            if (near(a, ea) && near(b, eb)) || (near(a, eb) && near(b, ea)) {
                out.push(format!(
                    "line ({:.3},{:.3})-({:.3},{:.3})",
                    a.0, a.1, b.0, b.1
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_svg() -> &'static str {
        r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="420mm" height="297mm" viewBox="0 0 420 297">
  <rect x="0" y="0" width="420" height="297" fill="#FFFFFF"/>
  <line x1="0" y1="0" x2="100" y2="0" stroke="#7C3AED" stroke-dasharray="4 2"/>
  <text x="5" y="290">plan paper-loop</text>
  <text x="5" y="285"><tspan>FACTS 0</tspan> / <tspan>DERIVED 7</tspan> / <tspan>ESTIMATES 0</tspan> / <tspan>PROPOSED 2</tspan></text>
  <text x="5" y="280">PROPOSED</text>
  <text x="5" y="275">not claimed: semantic labels</text>
</svg>
"##
    }

    #[test]
    fn strips_tags_and_separates_text_nodes() {
        let compact = svg_plain_text("<a>hi</a><b>there</b>")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(compact, "hi there");
        let text = svg_plain_text(sample_svg());
        assert!(text.contains("FACTS 0"));
        assert!(text.contains("DERIVED 7"));
        assert!(!text.contains("<text"));
    }

    #[test]
    fn check_svg_accepts_contract_render() {
        check_svg(
            sample_svg(),
            &SvgExpectations {
                plan_name: "paper-loop",
                proposed_geometry: true,
            },
        )
        .unwrap();
        // Lowercase hex also accepted.
        let lower = sample_svg().replace("#7C3AED", "#7c3aed");
        check_svg(
            &lower,
            &SvgExpectations {
                plan_name: "paper-loop",
                proposed_geometry: true,
            },
        )
        .unwrap();
    }

    #[test]
    fn check_svg_rejects_missing_honesty_markers_and_colour() {
        let no_proposed = sample_svg().replace("PROPOSED", "PLANNED");
        assert!(check_svg(
            &no_proposed,
            &SvgExpectations {
                plan_name: "paper-loop",
                proposed_geometry: false
            }
        )
        .unwrap_err()
        .contains("PROPOSED"));

        let no_color = sample_svg().replace("#7C3AED", "#000000");
        assert!(check_svg(
            &no_color,
            &SvgExpectations {
                plan_name: "paper-loop",
                proposed_geometry: true
            }
        )
        .unwrap_err()
        .contains("#7C3AED"));
        // Same SVG is fine when no proposed geometry is expected.
        check_svg(
            &no_color,
            &SvgExpectations {
                plan_name: "paper-loop",
                proposed_geometry: false,
            },
        )
        .unwrap();

        let no_register = sample_svg().replace("DERIVED 7", "VALUE 7");
        assert!(check_svg(
            &no_register,
            &SvgExpectations {
                plan_name: "paper-loop",
                proposed_geometry: false
            }
        )
        .unwrap_err()
        .contains("DERIVED"));

        let no_name = sample_svg().replace("paper-loop", "other");
        assert!(check_svg(
            &no_name,
            &SvgExpectations {
                plan_name: "paper-loop",
                proposed_geometry: false
            }
        )
        .unwrap_err()
        .contains("plan name"));
    }

    #[test]
    fn scans_clip_paths_entities_and_viewport_frames() {
        let svg = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1587.4 1122.5">
  <defs>
    <clipPath id="page-clip"><rect x="0" y="0" width="1587.4" height="1122.5"/></clipPath>
    <clipPath id="viewport-vp1"><rect x="226.770" y="340.155" width="1133.850" height="755.900"/></clipPath>
  </defs>
  <rect x="0" y="0" width="1587.4" height="1122.5" fill="#FFFFFF"/>
  <g clip-path="url(#viewport-vp1)">
    <line data-entity="e1" data-kind="line" x1="566.925" y1="434.150" x2="1020.465" y2="434.150" stroke="#1B222A"/>
  </g>
  <g transform="translate(10 20) scale(2)">
    <line data-entity="e9" x1="0" y1="0" x2="10" y2="0" stroke="#000"/>
  </g>
  <text data-entity="e7" x="100" y="100">A3 PLAN 1:100</text>
</svg>
"##;
        let els = scan_svg_elements(svg);
        let clips = clip_path_rects(svg);
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[1].0, "viewport-vp1");
        assert!((clips[1].1.x - 226.770).abs() < 1e-6);
        assert!((clips[1].1.width - 1133.850).abs() < 1e-6);
        assert!(entity_clipped_by(&els, "e1", Some("viewport-vp1")));
        assert!(!entity_clipped_by(&els, "e1", Some("page-clip")));
        assert!(!entity_clipped_by(&els, "e9", None));
        let pts = entity_line_endpoints_px(&els, "e1").unwrap();
        assert_eq!(pts.len(), 1);
        assert!((pts[0].0 .0 - 566.925).abs() < 1e-6);
        // Ancestor transform translate(10,20) scale(2): point (10,0) -> (30,20).
        let pts9 = entity_line_endpoints_px(&els, "e9").unwrap();
        assert_eq!(pts9.len(), 1);
        assert!((pts9[0].0 .0 - 10.0).abs() < 1e-6 && (pts9[0].0 .1 - 20.0).abs() < 1e-6);
        assert!((pts9[0].1 .0 - 30.0).abs() < 1e-6 && (pts9[0].1 .1 - 20.0).abs() < 1e-6);
        // The viewport window rect is only defined inside clipPath, not
        // plotted as a visible frame.
        let target = SvgRect {
            x: 226.770,
            y: 340.155,
            width: 1133.850,
            height: 755.900,
        };
        assert!(visible_rects_matching(svg, &target, 1e-3).is_empty());
        assert!(visible_frame_lines_on_rect(svg, &target, 1e-3).is_empty());
        // A plotted frame is detected.
        let framed = svg.replace(
            "</defs>",
            "</defs>\n<rect x=\"226.770\" y=\"340.155\" width=\"1133.850\" height=\"755.900\" fill=\"none\" stroke=\"#000\"/>\n<line x1=\"226.770\" y1=\"340.155\" x2=\"1360.620\" y2=\"340.155\" stroke=\"#000\"/>\n</defs>",
        );
        assert_eq!(visible_rects_matching(&framed, &target, 1e-3).len(), 1);
        assert!(!visible_frame_lines_on_rect(&framed, &target, 1e-3).is_empty());
        // Transform math: rotate 90° CCW in SVG coords maps +X to +Y.
        let m = parse_svg_transforms(&["rotate(90)".to_string()]).unwrap();
        let (x, y) = m.apply(10.0, 0.0);
        assert!(x.abs() < 1e-9 && (y - 10.0).abs() < 1e-9);
        let m2 = parse_svg_transforms(&["translate(5 7)".to_string()]).unwrap();
        assert_eq!(m2.apply(2.0, 3.0), (7.0, 10.0));
    }
}
