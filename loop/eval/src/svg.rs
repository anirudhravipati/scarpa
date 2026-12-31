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
}
