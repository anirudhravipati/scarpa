//! Transcript scoring helpers (word / character error rate) for tests and eval.
//!
//! Deterministic, dependency-free Levenshtein alignment. Normalisation is deliberately
//! simple and documented: case-folded; for WER tokens are whitespace-separated; for CER
//! whitespace is ignored. Punctuation is compared as-is (callers may normalise first).

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ErrorRate {
    pub substitutions: usize,
    pub deletions: usize,
    pub insertions: usize,
    pub reference_units: usize,
    /// `(S + D + I) / reference_units`; 0.0 when both are empty, 1.0 when the reference is
    /// empty but the hypothesis is not (documented convention, never NaN/infinity).
    pub rate: f64,
}

fn levenshtein_counts<T: PartialEq>(reference: &[T], hypothesis: &[T]) -> (usize, usize, usize) {
    let n = reference.len();
    let m = hypothesis.len();
    // Cell = (cost, subs, dels, ins)
    let mut prev: Vec<(usize, usize, usize, usize)> = (0..=m).map(|j| (j, 0, 0, j)).collect();
    let mut cur: Vec<(usize, usize, usize, usize)> = vec![(0, 0, 0, 0); m + 1];
    for i in 1..=n {
        cur[0] = (i, 0, i, 0);
        for j in 1..=m {
            let sub_cost = if reference[i - 1] == hypothesis[j - 1] { 0 } else { 1 };
            let diag = prev[j - 1];
            let up = prev[j];
            let left = cur[j - 1];
            let candidates = [
                (
                    diag.0 + sub_cost,
                    diag.1 + sub_cost,
                    diag.2,
                    diag.3,
                ),
                (up.0 + 1, up.1, up.2 + 1, up.3),
                (left.0 + 1, left.1, left.2, left.3 + 1),
            ];
            let mut best = candidates[0];
            for c in candidates.iter().skip(1) {
                if c.0 < best.0 {
                    best = *c;
                }
            }
            cur[j] = best;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    let best = prev[m];
    (best.1, best.2, best.3)
}

fn make_error_rate(
    reference_units: usize,
    hypothesis_units: usize,
    counts: (usize, usize, usize),
) -> ErrorRate {
    let (substitutions, deletions, insertions) = counts;
    let rate = if reference_units == 0 {
        if hypothesis_units == 0 {
            0.0
        } else {
            1.0
        }
    } else {
        (substitutions + deletions + insertions) as f64 / reference_units as f64
    };
    ErrorRate {
        substitutions,
        deletions,
        insertions,
        reference_units,
        rate,
    }
}

/// Word error rate over case-folded whitespace-separated words.
pub fn word_error_rate(reference: &str, hypothesis: &str) -> ErrorRate {
    let r: Vec<String> = reference
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .collect();
    let h: Vec<String> = hypothesis
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .collect();
    let counts = levenshtein_counts(&r, &h);
    make_error_rate(r.len(), h.len(), counts)
}

/// Character error rate over case-folded non-whitespace characters (useful for zh/CJK).
pub fn character_error_rate(reference: &str, hypothesis: &str) -> ErrorRate {
    let r: Vec<char> = reference
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect();
    let h: Vec<char> = hypothesis
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect();
    let counts = levenshtein_counts(&r, &h);
    make_error_rate(r.len(), h.len(), counts)
}
