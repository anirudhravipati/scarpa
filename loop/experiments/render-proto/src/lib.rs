//! scarpa-render-proto — experiments towards a fast, deterministic CPU
//! rasteriser for `scarpa.plan/1` plan sheets.
//!
//! Modules:
//! * [`plan`] — the contract document model (`scarpa.plan/1`);
//! * [`display`] — plan -> pixel-space display list (transforms, lineweights,
//!   dashes, arc flattening, placeholder text);
//! * [`coverage`] — closed-form analytic capsule coverage + circle/polygon
//!   intersection (the math the tile rasteriser uses, unit-tested against
//!   dense numeric integration);
//! * [`raster`] — tiled parallel rasteriser: method A (analytic) and method B
//!   (ssaa point sampling), plus the brute-force supersampled reference;
//! * [`pngio`] — deterministic RGB8 PNG encode;
//! * [`synth`] — deterministic demo + benchmark plan generators;
//! * [`selftest`], [`bench`] — `--selftest` and `--bench` harnesses.

pub mod bench;
pub mod coverage;
pub mod display;
pub mod plan;
pub mod pngio;
pub mod raster;
pub mod selftest;
pub mod synth;
