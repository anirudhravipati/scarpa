//! Tokyonight dark (default) and Catppuccin light tokens from `DESIGN.md`.
//!
//! Semantic slots keep their identity across themes. PROPOSED is always a purple dashed
//! ghost, never an issued style. Print/SVG ink stays the fixed `#7C3AED`; on the dark
//! screen the stroke uses a lighter violet (`proposed_ink = #A78BFA`) so the ghost clears
//! 3:1 on both canvas and panels. Light-theme muted text and focus rings use contrast-
//! corrected values (`#5C5F77`, `#4E5FD6`) rather than the lower-contrast DESIGN.md
//! placeholders; see `docs/research/ui0-build.md` for the measured ratios and token delta.

use gpui::{Hsla, rgb};

/// Fixed purple used for PROPOSED in print/SVG and as the semantic reference.
pub const PROPOSED_PRINT: u32 = 0x7c3aed;
/// Fixed dark ink for high-luminance layer colours on a white paper sheet (both themes).
pub const PAPER_INK: u32 = 0x1b222a;
/// Darker violet for PROPOSED ghosts drawn on a white paper sheet (≥3:1 on both sheets).
/// Print/SVG keeps `PROPOSED_PRINT` (#7C3AED); the dark model screen uses `proposed_ink`.
pub const PROPOSED_PAPER: u32 = 0x5b21b6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Dark => "Tokyonight",
            ThemeMode::Light => "Catppuccin",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dark" | "tokyonight" | "tokyo" => Some(ThemeMode::Dark),
            "light" | "catppuccin" | "cat" | "latte" => Some(ThemeMode::Light),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub mode: ThemeMode,
    pub canvas: u32,
    pub canvas_grid: u32,
    pub canvas_grid_major: u32,
    pub chrome: u32,
    pub panel: u32,
    pub panel_raised: u32,
    pub border: u32,
    pub ink: u32,
    pub ink_muted: u32,
    pub primary: u32,
    /// Full-strength focus rings and current-item underlines (≥3:1 on panel/canvas).
    pub focus: u32,
    pub accent: u32,
    pub success: u32,
    pub warning: u32,
    pub error: u32,
    pub info: u32,
    pub paper_sheet: u32,
    /// Print/SVG PROPOSED purple (`#7C3AED`).
    pub proposed: u32,
    /// Screen stroke/swatch for PROPOSED ghosts on the model canvas (≥3:1 on canvas and panels).
    pub proposed_ink: u32,
    /// PROPOSED ghost stroke on a white paper sheet (`#5B21B6`, ≥3:1 on both sheet colours).
    pub proposed_paper: u32,
    /// Selection outline/halo/grips drawn on a white paper sheet (≥3:1 on paper).
    pub paper_select: u32,
    /// Hover tint drawn on a white paper sheet.
    pub paper_hover: u32,
    pub marquee_window: u32,
    pub marquee_crossing: u32,
    /// SVG-like ink for layer colours that would vanish on the canvas (ACI 7 adaptation).
    pub drawing_ink: u32,
}

impl Theme {
    pub const TOKYONIGHT: Theme = Theme {
        mode: ThemeMode::Dark,
        canvas: 0x1a1b26,
        canvas_grid: 0x292e42,
        canvas_grid_major: 0x3b4261,
        chrome: 0x1e2030,
        panel: 0x222436,
        panel_raised: 0x292e42,
        border: 0x3b4261,
        ink: 0xc0caf5,
        ink_muted: 0x9099b2,
        primary: 0x7aa2f7,
        focus: 0x7aa2f7,
        accent: 0xff9e64,
        success: 0x9ece6a,
        warning: 0xe0af68,
        error: 0xf7768e,
        info: 0x7dcfff,
        paper_sheet: 0xf7f7f2,
        proposed: PROPOSED_PRINT,
        proposed_ink: 0xa78bfa,
        proposed_paper: PROPOSED_PAPER,
        paper_select: 0x2f5fd0,
        paper_hover: 0x0b6e8a,
        marquee_window: 0x2f7fd1,
        marquee_crossing: 0x3f9d4a,
        drawing_ink: 0xc0caf5,
    };

    pub const CATPPUCCIN: Theme = Theme {
        mode: ThemeMode::Light,
        canvas: 0xeff1f5,
        canvas_grid: 0xccd0da,
        canvas_grid_major: 0xbcc0cc,
        chrome: 0xe6e9ef,
        panel: 0xe6e9ef,
        panel_raised: 0xdce0e8,
        border: 0xbcc0cc,
        ink: 0x4c4f69,
        ink_muted: 0x5c5f77,
        primary: 0x7287fd,
        focus: 0x4e5fd6,
        accent: 0xd20f39,
        success: 0x40a02b,
        warning: 0xdf8e1d,
        error: 0xd20f39,
        info: 0x04a5e5,
        paper_sheet: 0xfbfaf7,
        proposed: PROPOSED_PRINT,
        proposed_ink: PROPOSED_PRINT,
        proposed_paper: PROPOSED_PAPER,
        paper_select: 0x2f5fd0,
        paper_hover: 0x0b6e8a,
        marquee_window: 0x2e7de9,
        marquee_crossing: 0x40a02b,
        drawing_ink: 0x4c4f69,
    };

    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::TOKYONIGHT,
            ThemeMode::Light => Self::CATPPUCCIN,
        }
    }

    pub fn is_dark(&self) -> bool {
        self.mode == ThemeMode::Dark
    }
}

/// Opaque colour from an `0xRRGGBB` token.
pub fn hex(v: u32) -> Hsla {
    rgb(v).into()
}

/// Translucent colour from an `0xRRGGBB` token and alpha in `0.0..=1.0`.
pub fn hex_a(v: u32, a: f32) -> Hsla {
    rgb(v).alpha(a).into()
}

/// Parse `#RRGGBB` (or `RRGGBB`) into a token.
pub fn parse_hex(s: &str) -> Option<u32> {
    let t = s.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(t, 16).ok()
}

/// Convert an `0xRRGGBB` token to a display hex string.
pub fn hex_string(v: u32) -> String {
    format!("#{:02X}{:02X}{:02X}", (v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff)
}

/// Relative luminance (sRGB, 0..1) for contrast-aware display decisions.
pub fn luminance(v: u32) -> f32 {
    fn channel(c: u32) -> f32 {
        let s = (c as f32) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel((v >> 16) & 0xff) + 0.7152 * channel((v >> 8) & 0xff) + 0.0722 * channel(v & 0xff)
}

/// WCAG 2.x contrast ratio between two opaque hex colours (1..21).
pub fn contrast_ratio(a: u32, b: u32) -> f32 {
    let la = luminance(a);
    let lb = luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Layer colour on the viewport. On model space ACI-7-like near-black (dark theme) or
/// near-white (light theme) is adapted to the canvas ink so plans exported with
/// `#1B222A` stay legible. On a paper sheet the true layer colour is used unless it
/// would fall below 3:1 against the sheet; then the fixed dark `PAPER_INK` is used
/// (never the light theme's pale ink, which would vanish on white).
pub fn layer_display_color(layer_rgb: u32, theme: &Theme, on_paper: bool) -> Hsla {
    if on_paper {
        if contrast_ratio(layer_rgb, theme.paper_sheet) < 3.0 {
            return hex(PAPER_INK);
        }
        return hex(layer_rgb);
    }
    let lum = luminance(layer_rgb);
    if theme.is_dark() {
        if lum < 0.20 {
            hex(theme.drawing_ink)
        } else {
            hex(layer_rgb)
        }
    } else if lum > 0.78 {
        hex(theme.drawing_ink)
    } else {
        hex(layer_rgb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committed_tokens_match_design() {
        let d = Theme::TOKYONIGHT;
        assert_eq!(d.canvas, 0x1a1b26);
        assert_eq!(d.chrome, 0x1e2030);
        assert_eq!(d.panel, 0x222436);
        assert_eq!(d.border, 0x3b4261);
        assert_eq!(d.primary, 0x7aa2f7);
        assert_eq!(d.accent, 0xff9e64);
        assert_eq!(d.proposed, 0x7c3aed);
        let l = Theme::CATPPUCCIN;
        assert_eq!(l.canvas, 0xeff1f5);
        assert_eq!(l.panel, 0xe6e9ef);
        assert_eq!(l.primary, 0x7287fd);
        assert_eq!(l.accent, 0xd20f39);
        assert_eq!(l.proposed, 0x7c3aed);
        assert_eq!(l.proposed_ink, 0x7c3aed);
        assert_eq!(d.proposed, 0x7c3aed);
        assert_eq!(d.proposed_ink, 0xa78bfa);
        assert_eq!(d.proposed_paper, 0x5b21b6);
        assert_eq!(l.proposed_paper, 0x5b21b6);
        assert_eq!(l.paper_sheet, 0xfbfaf7);
        assert_eq!(PAPER_INK, 0x1b222a);
    }

    #[test]
    fn contrast_tokens_clear_wcag_aa_floors() {
        let d = Theme::TOKYONIGHT;
        let l = Theme::CATPPUCCIN;
        // Muted chrome text ≥4.5:1 on all light surfaces (contrast-corrected #5C5F77).
        for (name, bg) in [("canvas", l.canvas), ("chrome", l.chrome), ("panel", l.panel), ("raised", l.panel_raised)] {
            let r = contrast_ratio(l.ink_muted, bg);
            assert!(r >= 4.5, "light ink_muted on {name} = {r:.2}");
            let ri = contrast_ratio(l.ink, bg);
            assert!(ri >= 4.5, "light ink on {name} = {ri:.2}");
        }
        // Dark muted text stays ≥4.5:1 on its surfaces.
        for (name, bg) in [("canvas", d.canvas), ("chrome", d.chrome), ("panel", d.panel), ("raised", d.panel_raised)] {
            let r = contrast_ratio(d.ink_muted, bg);
            assert!(r >= 4.5, "dark ink_muted on {name} = {r:.2}");
        }
        // Focus rings ≥3:1 against their surfaces in both themes.
        for theme in [d, l] {
            for (name, bg) in [("canvas", theme.canvas), ("chrome", theme.chrome), ("panel", theme.panel), ("raised", theme.panel_raised)] {
                let r = contrast_ratio(theme.focus, bg);
                assert!(r >= 3.0, "{:?} focus on {name} = {r:.2}", theme.mode);
            }
        }
        // PROPOSED ghost stroke clears 3:1 on canvas and panels in both themes.
        for theme in [d, l] {
            for (name, bg) in [("canvas", theme.canvas), ("panel", theme.panel), ("raised", theme.panel_raised)] {
                let r = contrast_ratio(theme.proposed_ink, bg);
                assert!(r >= 3.0, "{:?} proposed ghost on {name} = {r:.2}", theme.mode);
            }
            // On a white paper sheet the ghost uses the darker paper violet (not dark #A78BFA).
            let rp = contrast_ratio(theme.proposed_paper, theme.paper_sheet);
            assert!(rp >= 4.5, "{:?} proposed ghost on paper = {rp:.2}", theme.mode);
            assert_eq!(theme.proposed_paper, 0x5b21b6, "paper proposed token");
            // Regression guard: the dark screen token would be <3:1 on paper, so paper must not use it.
            assert!(contrast_ratio(d.proposed_ink, d.paper_sheet) < 3.0, "dark screen violet must not be reused on paper");
        }
        // Selection on a white paper sheet clears 3:1 in both themes.
        for theme in [d, l] {
            let r = contrast_ratio(theme.paper_select, theme.paper_sheet);
            assert!(r >= 3.0, "{:?} paper_select on sheet = {r:.2}", theme.mode);
            let h = contrast_ratio(theme.paper_hover, theme.paper_sheet);
            assert!(h >= 3.0, "{:?} paper_hover on sheet = {h:.2}", theme.mode);
        }
        // High-luminance layers on paper use dark PAPER_INK (not pale theme.ink).
        for theme in [d, l] {
            let r = contrast_ratio(PAPER_INK, theme.paper_sheet);
            assert!(r >= 4.5, "{:?} paper ink on sheet = {r:.2}", theme.mode);
            assert_eq!(layer_display_color(0xf7f7f2, &theme, true), hex(PAPER_INK), "near-white layer on paper");
            assert_eq!(layer_display_color(0x1b222a, &theme, true), hex(0x1b222a), "dark layer ink stays true on paper");
        }
    }

    #[test]
    fn parses_hex_and_theme_names() {
        assert_eq!(parse_hex("#1B222A"), Some(0x1b222a));
        assert_eq!(parse_hex("7aa2f7"), Some(0x7aa2f7));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(ThemeMode::parse("light"), Some(ThemeMode::Light));
        assert_eq!(ThemeMode::parse("TOKYONIGHT"), Some(ThemeMode::Dark));
        assert_eq!(ThemeMode::parse("sepia"), None);
    }

    #[test]
    fn dark_layer_colour_is_adapted_but_other_colours_survive() {
        let t = Theme::TOKYONIGHT;
        // A near-black plan ink becomes readable ink on the dark field.
        let adapted = layer_display_color(0x1b222a, &t, false);
        assert_eq!(adapted, hex(t.drawing_ink));
        // A saturated mid colour is kept.
        let blue = layer_display_color(0x3b82f6, &t, false);
        assert_eq!(blue, hex(0x3b82f6));
        // On a paper sheet the true ink is kept; a near-white layer becomes fixed dark paper ink.
        let paper = layer_display_color(0x1b222a, &t, true);
        assert_eq!(paper, hex(0x1b222a));
        let pale = layer_display_color(0xf0f0f0, &t, true);
        assert_eq!(pale, hex(PAPER_INK), "pale layer must not use pale dark-theme ink on white paper");
    }
}
