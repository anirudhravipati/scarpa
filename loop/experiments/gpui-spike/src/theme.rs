//! Tokyonight dark tokens from `DESIGN.md` (OpenCode `tokyonight` theme), as GPUI colours.
//! Only the dark theme is wired in this spike; the semantic slots mirror the token table
//! so the Catppuccin light table can be added later without renaming anything.

use gpui::{Hsla, rgb};

#[derive(Clone, Copy, Debug)]
pub struct Theme {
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
    /// Fixed semantic identity across themes — always a dashed ghost, never an issued style.
    pub proposed: u32,
    pub room_fill: u32,
}

impl Theme {
    pub const TOKYONIGHT: Theme = Theme {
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
        proposed: 0x7c3aed,
        room_fill: 0x1f2335,
    };
}

/// Opaque colour from an `0xRRGGBB` token.
pub fn hex(v: u32) -> Hsla {
    rgb(v).into()
}

/// Translucent colour from an `0xRRGGBB` token and alpha in `0.0..=1.0`.
pub fn hex_a(v: u32, a: f32) -> Hsla {
    rgb(v).alpha(a).into()
}
