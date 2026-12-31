//! Fit / check statistics: support association, ink→curve residuals, curve coverage and
//! the tolerance verdict. Everything here is measured; nothing is assumed.
//!
//! Nearest-point queries are accelerated with spatial indices (a segment BVH over the
//! flattened curve and a kd-tree over ink pixels), so dense ROIs do not degrade to
//! quadratic scans; `point_at_fraction` is O(log segments). The curve flattenings are
//! passed in by the caller so a single flattening is reused for both paper and pixel
//! measurements.

use serde::Serialize;

use crate::calib::Calibration;
use crate::curve::Curve;
use crate::geom::{dist, round_dp, PointIndex, PolylineIndex, Pt, Sampled};
use crate::image::Roi;

/// An ink pixel with both pixel and paper coordinates.
#[derive(Clone, Copy, Debug)]
pub struct InkPoint {
    pub px: Pt,
    pub paper: Pt,
}

impl InkPoint {
    pub fn new(px: Pt, calib: &Calibration) -> Self {
        Self {
            px,
            paper: calib.px_to_paper(px),
        }
    }
}

/// Statistics block of `scarpa.trace.result/1`.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Statistics {
    pub ink_points: u64,
    pub support_points: u64,
    pub coverage: f64,
    pub rms_px: f64,
    pub rms_um: f64,
    pub max_px: f64,
    pub within_tolerance: bool,
    pub confidence: f64,
}

impl Statistics {
    pub fn zero(ink_points: u64) -> Self {
        Self {
            ink_points,
            support_points: 0,
            coverage: 0.0,
            rms_px: 0.0,
            rms_um: 0.0,
            max_px: 0.0,
            within_tolerance: false,
            confidence: 0.0,
        }
    }
}

/// Options that govern measurement and the tolerance verdict.
#[derive(Clone, Debug)]
pub struct EvalOptions {
    pub sagitta_um: f64,
    pub assoc_radius_px: f64,
    pub max_residual_px: f64,
    pub min_support_px: usize,
    pub min_coverage: f64,
    pub roi: Roi,
}

/// Full evaluation of one curve against the ink pixels.
#[derive(Clone, Debug)]
pub struct Evaluation {
    pub stats: Statistics,
    /// Indices into the ink list that lie within the association radius of the curve.
    pub support_idx: Vec<usize>,
    /// Curve sampled in pixel space (for the overlay and for support association).
    pub curve_px: Sampled,
    /// Residual whiskers `(curve sample px, nearest ink px)` inside the ROI.
    pub whiskers: Vec<(Pt, Pt)>,
    pub coverage_samples: usize,
    pub coverage_outside_roi: usize,
    pub notes: Vec<String>,
}

/// Ink indices within `assoc_px` of the curve's pixel-space flattening, using the curve's
/// segment index (`curve_index` must have been built from `curve_px`).
pub fn associate(
    ink: &[InkPoint],
    curve_px: &Sampled,
    curve_index: &PolylineIndex,
    assoc_px: f64,
) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, p) in ink.iter().enumerate() {
        if curve_index.nearest(curve_px, p.px).dist <= assoc_px + 1e-9 {
            out.push(i);
        }
    }
    out
}

/// Measure `curve` against `ink`.
///
/// * `paper` — the curve flattened in paper space at the requested sagitta;
/// * `curve_px` — the same flattening mapped to pixel space;
/// * `support_idx` — precomputed support indices (computed here when `None`).
///
/// Nearest queries use a segment BVH over both flattenings and a kd-tree over the ink
/// pixels, so cost is roughly O((ink + support + samples) · log(...)) instead of
/// quadratic in the number of segments / ink pixels.
pub fn evaluate(
    curve: &Curve,
    paper: &Sampled,
    curve_px: &Sampled,
    ink: &[InkPoint],
    calib: &Calibration,
    opts: &EvalOptions,
    support_idx: Option<Vec<usize>>,
) -> Evaluation {
    let mut notes = Vec::new();
    let px_index = PolylineIndex::build(curve_px);
    let paper_index = PolylineIndex::build(paper);
    let ink_px: Vec<Pt> = ink.iter().map(|p| p.px).collect();
    let ink_index = PointIndex::build(&ink_px);
    let support_idx = match support_idx {
        Some(s) => s,
        None => associate(ink, curve_px, &px_index, opts.assoc_radius_px),
    };

    // --- coverage over curve samples inside the ROI -------------------------------------
    let total_px = curve_px.total_length();
    let n_samples = ((total_px / 1.0).ceil() as usize).clamp(16, 20_000);
    let mut judged = 0usize;
    let mut outside = 0usize;
    let mut covered = 0usize;
    let mut whisker_candidates: Vec<(Pt, Pt)> = Vec::new();
    let mut sample_px_dists: Vec<f64> = Vec::new();
    let mut sample_um_dists: Vec<f64> = Vec::new();
    for k in 0..n_samples {
        let u = (k as f64 + 0.5) / n_samples as f64;
        let q = curve_px.point_at_fraction(u);
        if !opts.roi.contains_continuous(q) {
            outside += 1;
            continue;
        }
        judged += 1;
        let Some((idx, d)) = ink_index.nearest(&ink_px, q) else {
            continue;
        };
        sample_px_dists.push(d);
        let q_paper = calib.px_to_paper(q);
        sample_um_dists.push(dist(q_paper, ink[idx].paper));
        if d <= opts.assoc_radius_px + 1e-9 {
            covered += 1;
        }
        if d > 0.5 {
            whisker_candidates.push((q, ink[idx].px));
        }
    }
    let coverage = if judged > 0 {
        covered as f64 / judged as f64
    } else {
        0.0
    };
    // Limit whiskers to at most 64, evenly subsampled, deterministic.
    let mut whiskers = Vec::new();
    if !whisker_candidates.is_empty() {
        let step = (whisker_candidates.len() as f64 / 64.0).ceil().max(1.0) as usize;
        for (i, w) in whisker_candidates.iter().enumerate() {
            if i % step == 0 && whiskers.len() < 64 {
                whiskers.push(*w);
            }
        }
    }

    // --- residuals ----------------------------------------------------------------------
    let (rms_px_raw, max_px_raw, rms_um_raw);
    if !support_idx.is_empty() {
        let mut sum_px = 0.0;
        let mut sum_um = 0.0;
        let mut mx = 0.0f64;
        for &i in &support_idx {
            let p = ink[i];
            let d_px = px_index.nearest(curve_px, p.px).dist;
            sum_px += d_px * d_px;
            if d_px > mx {
                mx = d_px;
            }
            let d_um = curve.distance_paper_indexed(p.paper, paper, &paper_index);
            sum_um += d_um * d_um;
        }
        let k = support_idx.len() as f64;
        rms_px_raw = (sum_px / k).sqrt();
        max_px_raw = mx;
        rms_um_raw = (sum_um / k).sqrt();
    } else {
        notes.push(
            "no ink within the association radius: rms_px, max_px and rms_um are curve-to-nearest-ink distances over the curve samples inside the ROI, not ink-to-curve residuals"
                .to_string(),
        );
        if !sample_px_dists.is_empty() {
            let k = sample_px_dists.len() as f64;
            rms_px_raw = (sample_px_dists.iter().map(|d| d * d).sum::<f64>() / k).sqrt();
            max_px_raw = sample_px_dists.iter().cloned().fold(0.0f64, f64::max);
            rms_um_raw = (sample_um_dists.iter().map(|d| d * d).sum::<f64>() / k).sqrt();
        } else {
            rms_px_raw = 0.0;
            max_px_raw = 0.0;
            rms_um_raw = 0.0;
        }
    }

    if outside > 0 {
        notes.push(format!(
            "{outside} of {n_samples} curve samples lie outside the ROI and were not judged"
        ));
    }
    if judged == 0 {
        notes.push("ROI contains no judged curve samples (the curve lies outside the ROI)".to_string());
    }

    let tol = opts.max_residual_px.max(1e-9);
    let support_points = support_idx.len();
    let within_tolerance = support_points >= opts.min_support_px
        && rms_px_raw <= opts.max_residual_px
        && max_px_raw <= opts.max_residual_px
        && coverage >= opts.min_coverage
        && judged > 0;
    let confidence_raw = (coverage / (1.0 + rms_px_raw / tol)).clamp(0.0, 1.0).min(1.0);

    let stats = Statistics {
        ink_points: ink.len() as u64,
        support_points: support_points as u64,
        coverage: round_dp(coverage, 4),
        rms_px: round_dp(rms_px_raw, 4),
        rms_um: round_dp(rms_um_raw, 2),
        max_px: round_dp(max_px_raw, 4),
        within_tolerance,
        confidence: round_dp(confidence_raw, 4),
    };

    Evaluation {
        stats,
        support_idx,
        curve_px: curve_px.clone(),
        whiskers,
        coverage_samples: judged,
        coverage_outside_roi: outside,
        notes,
    }
}
