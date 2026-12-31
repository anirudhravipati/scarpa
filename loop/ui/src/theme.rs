//! Tokyonight dark (default) and Catppuccin light tokens from `DESIGN.md`.
//!
//! Semantic slots keep their identity across themes. PROPOSED is always the fixed
//! purple dashed ghost (`#7c3aed`), never an issued style.

use gpui::{Hsla, rgb};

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
    pub accent: u32,
    pub success: u32,
    pub warning: u32,
    pub error: u32,
    pub info: u32,
    pub paper_sheet: u32,
    pub proposed: u32,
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
        ink_muted: 0x828bb8,
        primary: 0x7aa2f7,
        accent: 0xff9e64,
        success: 0x9ece6a,
        warning: 0xe0af68,
        error: 0xf7768e,
        info: 0x7dcfff,
        paper_sheet: 0xf7f7f2,
        proposed: 0x7c3aed,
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
        ink_muted: 0x6c6f85,
        primary: 0x7287fd,
        accent: 0xd20f39,
        success: 0x40a02b,
        warning: 0xdf8e1d,
        error: 0xd20f39,
        info: 0x04a5e5,
        paper_sheet: 0xfbfaf7,
        proposed: 0x7c3aed,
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

/// Layer colour on the viewport. ACI-7-like near-black (or near-white on a light
/// canvas) is adapted to the canvas ink so plans exported with `#1B222A` stay legible;
/// on a paper sheet the true layer colour is used. All other colours are drawn as-is.
pub fn layer_display_color(layer_rgb: u32, theme: &Theme, on_paper: bool) -> Hsla {
    if on_paper {
        if luminance(layer_rgb) > 0.72 {
            return hex(theme.ink);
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
        assert_eq!(l.paper_sheet, 0xfbfaf7);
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
        // On a paper sheet the true ink is kept.
        let paper = layer_display_color(0x1b222a, &t, true);
        assert_eq!(paper, hex(0x1b222a));
    }
}
