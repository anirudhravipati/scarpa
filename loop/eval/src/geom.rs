//! Geometry tolerance and line-matching helpers for the eval harness.
//!
//! Coordinates are paper micrometres (µm), the contract's world frame.
//! Tolerances are absolute µm / degrees and are printed in failure messages.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointUm {
    pub x: f64,
    pub y: f64,
}

impl PointUm {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn shifted(&self, dx: f64, dy: f64) -> PointUm {
        PointUm::new(self.x + dx, self.y + dy)
    }

    pub fn dist(&self, other: &PointUm) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }

    /// Absolute distance tolerance in µm.
    pub fn close(&self, other: &PointUm, tol_um: f64) -> bool {
        self.dist(other) <= tol_um + 1e-9
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineSeg {
    pub a: PointUm,
    pub b: PointUm,
}

impl LineSeg {
    pub fn new(a: PointUm, b: PointUm) -> Self {
        Self { a, b }
    }

    pub fn length_um(&self) -> f64 {
        self.a.dist(&self.b)
    }

    pub fn direction(&self) -> (f64, f64) {
        (self.b.x - self.a.x, self.b.y - self.a.y)
    }

    /// Undirected acute angle between two segments' directions, in degrees
    /// (0..=90). A reversed collinear segment has angle 0.
    pub fn acute_angle_deg(&self, other: &LineSeg) -> f64 {
        let (ax, ay) = self.direction();
        let (bx, by) = other.direction();
        let cross = (ax * by - ay * bx).abs();
        let dot = (ax * bx + ay * by).abs();
        if cross == 0.0 && dot == 0.0 {
            return 0.0;
        }
        cross.atan2(dot).to_degrees()
    }

    /// True when the segment's endpoints match the pair `(a, b)` in either
    /// orientation within `tol_um`.
    pub fn endpoints_match(&self, a: PointUm, b: PointUm, tol_um: f64) -> bool {
        (self.a.close(&a, tol_um) && self.b.close(&b, tol_um))
            || (self.a.close(&b, tol_um) && self.b.close(&a, tol_um))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatchParams {
    pub endpoint_tol_um: f64,
    pub angle_tol_deg: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineMatchError {
    pub max_endpoint_um: f64,
    pub angle_deg: f64,
    pub reversed: bool,
}

/// Evaluate whether a sensed line matches a truth line within the given
/// endpoint and angle tolerances. Returns the error metrics when it matches.
///
/// Endpoint tolerance is inclusive (`<=`); angle tolerance is strict (`<`),
/// matching the scenario requirement "endpoint tolerance 3mm, angle < 3°".
pub fn evaluate_line_match(
    truth: &LineSeg,
    sensed: &LineSeg,
    params: &MatchParams,
) -> Option<LineMatchError> {
    let direct = truth.a.dist(&sensed.a).max(truth.b.dist(&sensed.b));
    let swapped = truth.a.dist(&sensed.b).max(truth.b.dist(&sensed.a));
    let (max_endpoint_um, reversed) = if swapped < direct {
        (swapped, true)
    } else {
        (direct, false)
    };
    if max_endpoint_um > params.endpoint_tol_um + 1e-9 {
        return None;
    }
    let angle_deg = truth.acute_angle_deg(sensed);
    if !(angle_deg < params.angle_tol_deg) {
        return None;
    }
    Some(LineMatchError {
        max_endpoint_um,
        angle_deg,
        reversed,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchOutcome {
    /// `(truth_index, sensed_index, error)` for each accepted pair.
    pub pairs: Vec<(usize, usize, LineMatchError)>,
    pub truth_count: usize,
    pub sensed_count: usize,
    pub matched: usize,
    pub recall: f64,
    pub precision: f64,
    pub max_endpoint_um: Option<f64>,
    pub max_angle_deg: Option<f64>,
}

/// Deterministic greedy one-to-one matching of truth lines to sensed lines:
/// candidate pairs that satisfy the tolerances are considered in ascending
/// `(max_endpoint_um, angle_deg, truth_index, sensed_index)` order.
pub fn match_lines(truth: &[LineSeg], sensed: &[LineSeg], params: &MatchParams) -> MatchOutcome {
    let mut candidates: Vec<(usize, usize, LineMatchError)> = Vec::new();
    for (ti, t) in truth.iter().enumerate() {
        for (si, s) in sensed.iter().enumerate() {
            if let Some(err) = evaluate_line_match(t, s, params) {
                candidates.push((ti, si, err));
            }
        }
    }
    candidates.sort_by(|x, y| {
        x.2.max_endpoint_um
            .total_cmp(&y.2.max_endpoint_um)
            .then_with(|| x.2.angle_deg.total_cmp(&y.2.angle_deg))
            .then_with(|| x.0.cmp(&y.0))
            .then_with(|| x.1.cmp(&y.1))
    });
    let mut used_truth = vec![false; truth.len()];
    let mut used_sensed = vec![false; sensed.len()];
    let mut pairs = Vec::new();
    for (ti, si, err) in candidates {
        if used_truth[ti] || used_sensed[si] {
            continue;
        }
        used_truth[ti] = true;
        used_sensed[si] = true;
        pairs.push((ti, si, err));
    }
    pairs.sort_by_key(|(ti, si, _)| (*ti, *si));
    let matched = pairs.len();
    let truth_count = truth.len();
    let sensed_count = sensed.len();
    let recall = if truth_count == 0 {
        0.0
    } else {
        matched as f64 / truth_count as f64
    };
    let precision = if sensed_count == 0 {
        0.0
    } else {
        matched as f64 / sensed_count as f64
    };
    let max_endpoint_um = pairs
        .iter()
        .map(|(_, _, e)| e.max_endpoint_um)
        .fold(None, |acc: Option<f64>, v| Some(acc.map_or(v, |a| a.max(v))));
    let max_angle_deg = pairs
        .iter()
        .map(|(_, _, e)| e.angle_deg)
        .fold(None, |acc: Option<f64>, v| Some(acc.map_or(v, |a| a.max(v))));
    MatchOutcome {
        pairs,
        truth_count,
        sensed_count,
        matched,
        recall,
        precision,
        max_endpoint_um,
        max_angle_deg,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(ax: f64, ay: f64, bx: f64, by: f64) -> LineSeg {
        LineSeg::new(PointUm::new(ax, ay), PointUm::new(bx, by))
    }

    fn params() -> MatchParams {
        MatchParams {
            endpoint_tol_um: 3000.0,
            angle_tol_deg: 3.0,
        }
    }

    #[test]
    fn distance_and_close_use_absolute_micrometres() {
        let a = PointUm::new(0.0, 0.0);
        let b = PointUm::new(3000.0, 4000.0);
        assert!((a.dist(&b) - 5000.0).abs() < 1e-9);
        assert!(a.close(&PointUm::new(3000.0, 0.0), 3000.0));
        assert!(!a.close(&PointUm::new(3000.01, 0.0), 3000.0));
    }

    #[test]
    fn acute_angle_is_undirected_and_acute() {
        let h = seg(0.0, 0.0, 100000.0, 0.0);
        assert!(h.acute_angle_deg(&seg(0.0, 0.0, -50000.0, 0.0)).abs() < 1e-9);
        assert!((h.acute_angle_deg(&seg(0.0, 0.0, 0.0, 100.0)) - 90.0).abs() < 1e-9);
        // 1 degree rotation: (cos1, sin1)
        let tilted = seg(0.0, 0.0, 100000.0 * 1.0_f64.to_radians().cos(), 100000.0 * 1.0_f64.to_radians().sin());
        assert!((h.acute_angle_deg(&tilted) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn exact_line_matches_direct_and_reversed() {
        let t = seg(0.0, 0.0, 100000.0, 0.0);
        let s = seg(0.0, 0.0, 100000.0, 0.0);
        let e = evaluate_line_match(&t, &s, &params()).unwrap();
        assert_eq!(e.max_endpoint_um, 0.0);
        assert_eq!(e.angle_deg, 0.0);
        assert!(!e.reversed);

        let r = seg(100000.0, 0.0, 0.0, 0.0);
        let e = evaluate_line_match(&t, &r, &params()).unwrap();
        assert!(e.reversed);
        assert_eq!(e.max_endpoint_um, 0.0);
    }

    #[test]
    fn endpoint_tolerance_is_3mm_inclusive() {
        let t = seg(0.0, 0.0, 100000.0, 0.0);
        let inside = seg(2500.0, 0.0, 102500.0, 0.0);
        let edge = seg(3000.0, 0.0, 103000.0, 0.0);
        let outside = seg(3001.0, 0.0, 103001.0, 0.0);
        assert!(evaluate_line_match(&t, &inside, &params()).is_some());
        assert!(evaluate_line_match(&t, &edge, &params()).is_some());
        assert!(evaluate_line_match(&t, &outside, &params()).is_none());
        // Diagonal offset of (2121, 2121) ≈ 2999.5 µm passes; (2122, 2122) ≈ 3001 µm fails.
        assert!(evaluate_line_match(&t, &seg(2121.0, 2121.0, 102121.0, 2121.0), &params()).is_some());
        assert!(evaluate_line_match(&t, &seg(2122.0, 2122.0, 102122.0, 2122.0), &params()).is_none());
    }

    #[test]
    fn angle_tolerance_is_strictly_less_than_3_degrees() {
        // 50 mm truth line; rotating about its midpoint by θ moves each
        // endpoint by 25000 * 2*sin(θ/2) ≈ 25 mm * θ_rad (within 3 mm for θ ≤ 4°),
        // isolating the angle tolerance from the endpoint tolerance.
        let t = seg(0.0, 0.0, 50000.0, 0.0);
        let rotated = |deg: f64| {
            let r = deg.to_radians();
            let (c, s) = (r.cos(), r.sin());
            let mid = 25000.0_f64;
            seg(
                mid - mid * c,
                -mid * s,
                mid + mid * c,
                mid * s,
            )
        };
        for deg in [1.0, 2.5] {
            let m = evaluate_line_match(&t, &rotated(deg), &params())
                .unwrap_or_else(|| panic!("{}° rotation should match (endpoints within 3mm)", deg));
            assert!((m.angle_deg - deg).abs() < 1e-9);
            assert!((m.max_endpoint_um - 2.0 * 25000.0 * (deg.to_radians() / 2.0).sin()).abs() < 1e-6);
        }
        // Exactly 3° fails (strict <) even though endpoints stay within 3 mm.
        let exact3 = rotated(3.0);
        assert!(evaluate_line_match(&t, &exact3, &params()).is_none());
        assert!(evaluate_line_match(&t, &rotated(4.0), &params()).is_none());
    }

    #[test]
    fn greedy_matching_reports_recall_precision_and_metrics() {
        let truth = vec![
            seg(0.0, 0.0, 100000.0, 0.0),
            seg(0.0, 50000.0, 100000.0, 50000.0),
            seg(0.0, 100000.0, 100000.0, 100000.0),
            seg(0.0, 150000.0, 100000.0, 150000.0),
        ];
        let sensed = vec![
            seg(100000.0, 0.0, 0.0, 0.0),          // reversed, matches truth[0]
            seg(1000.0, 50000.0, 101000.0, 50000.0), // shifted 1mm, matches truth[1]
            seg(0.0, 100000.0, 100000.0, 100000.0), // matches truth[2]
            seg(0.0, 200000.0, 100000.0, 200000.0), // spurious
        ];
        let out = match_lines(&truth, &sensed, &params());
        assert_eq!(out.truth_count, 4);
        assert_eq!(out.sensed_count, 4);
        assert_eq!(out.matched, 3);
        assert!((out.recall - 0.75).abs() < 1e-12);
        assert!((out.precision - 0.75).abs() < 1e-12);
        assert_eq!(out.max_endpoint_um, Some(1000.0));
        assert_eq!(out.max_angle_deg, Some(0.0));
        // Pairs are unique and deterministic.
        assert_eq!(out.pairs.len(), 3);
        let mut ts: Vec<usize> = out.pairs.iter().map(|p| p.0).collect();
        ts.sort_unstable();
        ts.dedup();
        assert_eq!(ts.len(), 3);
    }

    #[test]
    fn matching_empty_inputs_is_zero_scores_not_panic() {
        let out = match_lines(&[], &[seg(0.0, 0.0, 1.0, 0.0)], &params());
        assert_eq!(out.matched, 0);
        assert_eq!(out.recall, 0.0);
        assert_eq!(out.precision, 0.0);
        assert_eq!(out.max_endpoint_um, None);
    }
}
