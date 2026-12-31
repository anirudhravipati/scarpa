//! Six original nominal plan studies "in the manner of" six architects,
//! authored as A3 paper-space geometry and converted to `.scarpa` plans and
//! SVG plots through the built `scarpa-loop` CLI.
//!
//! Honesty: every study is original authored geometry — not a copy, trace or
//! survey of any real building — and every sheet says so on its face.

pub mod draft;
pub mod sheet;
pub mod studies;

#[cfg(test)]
mod tests;

use sheet::Sheet;

/// Paper note carried in the sensed JSON paper block.
pub const SENSED_NOTE: &str = "Authored A3 paper sheet 420 x 297 mm; sheet size declared, geometry authored directly in paper space; the 1:100 label is a nominal study scale, not a measured survey";

pub struct Study {
    pub slug: &'static str,
    pub architect: &'static str,
    /// Short description of the plan logic the study demonstrates.
    pub logic: &'static str,
    pub build: fn(Option<u64>) -> Sheet,
}

/// The six studies in sheet order.
pub fn studies() -> Vec<Study> {
    vec![
        Study {
            slug: "scarpa-jointed-threshold",
            architect: "Carlo Scarpa",
            logic: "jointed thresholds, layered stone reveals, water channel and court, circular basin, off-axis entry on stepping stones",
            build: studies::scarpa::build,
        },
        Study {
            slug: "wright-hearth-court",
            architect: "Frank Lloyd Wright",
            logic: "cruciform plan around a masonry hearth, long horizontal wings with ribbon windows, textile-block terrace and walled entry court",
            build: studies::wright::build,
        },
        Study {
            slug: "kahn-served-servant-square",
            architect: "Louis Kahn",
            logic: "square thick-wall plan with four servant corner towers and deep circular openings in square reveals around a central room bay",
            build: studies::kahn::build,
        },
        Study {
            slug: "lecorbusier-free-plan-ramp",
            architect: "Le Corbusier",
            logic: "free plan on a pilotis grid: service pod, curved screen wall, ribbon openings, straight ramp and roof-terrace outline, reflecting pool",
            build: studies::lecorbusier::build,
        },
        Study {
            slug: "aalto-fan-courtyard",
            architect: "Alvar Aalto",
            logic: "fan-shaped hall with radiating seating, curved reading wing around a wedge courtyard with reflecting pool, circular entrance hub and roof light wells",
            build: studies::aalto::build,
        },
        Study {
            slug: "utzon-additive-courtyard",
            architect: "Jørn Utzon",
            logic: "additive courtyard house on a 36 mm module: alternating rooms and two-module walled courts, a clear phase-by-phase side-adjacency rule",
            build: studies::utzon::build,
        },
    ]
}
