//! `fit` and `check` orchestration: image → ink → seed/entity → fit/measure → result +
//! overlay.

use serde_json::json;

use crate::calib::{fmt_num, Calibration};
use crate::curve::{describe_curve, map_sampled_to_px, parse_entity_json, Curve, ModelKind};
use crate::fitcore::{self, EllipseParams};
use crate::geom::{PolylineIndex, Pt, Sampled};
use crate::image::{extract_ink, load_luma, GrayImage, InkFailure, InkResult, Roi};
use crate::overlay::{render_png, OverlayInput};
use crate::result::{Command, TraceResult, RESULT_SCHEMA};
use crate::spec::{SeedFailure, Spec};
use crate::stats::{associate, evaluate, EvalOptions, InkPoint, Statistics};
use crate::TraceError;

/// Result document plus the encoded overlay PNG for one run.
pub struct RunOutput {
    pub result: TraceResult,
    pub overlay_png: Vec<u8>,
}

fn upper(s: &str) -> String {
    s.to_uppercase()
}

fn tolerance_note(stats: &Statistics, opts: &crate::spec::Options) -> String {
    format!(
        "outside tolerance: rms_px {} / max_px {} vs max_residual_px {}; coverage {} vs min_coverage {}; support {} vs min_support_px {}",
        stats.rms_px, stats.max_px, opts.max_residual_px, stats.coverage, opts.min_coverage, stats.support_points, opts.min_support_px
    )
}

fn ink_note(r: &InkResult, roi: Roi) -> String {
    let mode = match (r.mode, r.separation) {
        ("otsu", Some(sep)) => format!(
            "otsu threshold {} (class separation {} luma levels)",
            r.threshold,
            fmt_num(sep)
        ),
        _ => format!("fixed threshold {}", r.threshold),
    };
    format!(
        "ink: {mode}; {} ink pixel(s) in ROI cols {}..{} rows {}..{} ({}x{} px), ink fraction {}",
        r.ink.len(),
        roi.x0,
        roi.x1,
        roi.y0,
        roi.y1,
        roi.width(),
        roi.height(),
        fmt_num(r.ink_fraction)
    )
}

fn success_legend(op: &str, model: &str, stats: &Statistics) -> Vec<String> {
    let verdict = if stats.within_tolerance { "OK" } else { "TOLERANCE FAIL" };
    vec![
        format!("{op} {} {verdict}", upper(model)),
        format!("RMS {:.2}PX MAX {:.2}PX", stats.rms_px, stats.max_px),
        format!(
            "COV {:.3} SUP {}/{}",
            stats.coverage, stats.support_points, stats.ink_points
        ),
    ]
}

fn build_eval_opts(spec: &Spec, roi: Roi) -> EvalOptions {
    EvalOptions {
        sagitta_um: spec.options.sagitta_um,
        assoc_radius_px: spec.options.assoc_radius_px(&spec.calibration),
        max_residual_px: spec.options.max_residual_px,
        min_support_px: spec.options.min_support_px,
        min_coverage: spec.options.min_coverage,
        roi,
    }
}

fn load_image_and_roi(spec: &Spec) -> Result<(GrayImage, Roi), TraceError> {
    let img = load_luma(&spec.image_path)?;
    let roi = Roi::from_json(Some(&json!(spec.roi_px)), img.width, img.height)
        .map_err(|e| TraceError::Spec(format!("invalid spec: {e}")))?;
    Ok((img, roi))
}

#[allow(clippy::too_many_arguments)]
fn fit_failure_output(
    img: &GrayImage,
    roi: Roi,
    model: &str,
    reason: &str,
    stats: Statistics,
    seed_px: Option<&Sampled>,
    notes: Vec<String>,
    min_support: usize,
) -> Result<RunOutput, TraceError> {
    let legend = vec![
        format!("FIT {} FAIL", upper(model)),
        format!("REASON {}", upper(reason)),
        format!(
            "INK {} SUP {} MIN {}",
            stats.ink_points, stats.support_points, min_support
        ),
    ];
    let overlay_png = render_png(&OverlayInput {
        img,
        roi,
        curve_px: None,
        seed_px,
        whiskers: &[],
        curve_good: false,
        legend: &legend,
    })?;
    Ok(RunOutput {
        result: TraceResult {
            schema: RESULT_SCHEMA,
            op: "fit",
            ok: false,
            model: model.to_string(),
            reason: Some(reason.to_string()),
            command: None,
            statistics: stats,
            overlay: Some("overlay.png".to_string()),
            notes,
        },
        overlay_png,
    })
}

/// Run `op = fit`.
pub fn run_fit(spec: &Spec) -> Result<RunOutput, TraceError> {
    let model = spec
        .model
        .ok_or_else(|| TraceError::Spec("spec.model is required for op \"fit\"".to_string()))?;
    let seed = spec
        .seed
        .as_ref()
        .ok_or_else(|| TraceError::Spec("spec.seed is required for op \"fit\"".to_string()))?;
    let (img, roi) = load_image_and_roi(spec)?;
    let mut notes: Vec<String> = Vec::new();
    notes.push(spec.calibration.note());

    let ink_result = match extract_ink(
        &img,
        roi,
        spec.options.ink_threshold,
        spec.options.max_ink_points,
    ) {
        Ok(r) => r,
        Err(failure) => {
            let reason = failure.reason();
            notes.push(failure.message());
            let ink_count = match failure {
                InkFailure::TooManyInk { ink_points, .. } => ink_points,
                InkFailure::Threshold { .. } => 0,
            };
            let stats = Statistics::zero(ink_count);
            return fit_failure_output(
                &img,
                roi,
                model.name(),
                reason,
                stats,
                None,
                notes,
                spec.options.min_support_px,
            );
        }
    };
    notes.push(ink_note(&ink_result, roi));
    let ink: Vec<InkPoint> = ink_result
        .ink
        .iter()
        .map(|p| InkPoint::new(*p, &spec.calibration))
        .collect();
    let eval_opts = build_eval_opts(spec, roi);
    let assoc_px = eval_opts.assoc_radius_px;
    notes.push(format!(
        "association radius {} px (ink within this distance of the curve counts as support and coverage)",
        fmt_num(assoc_px)
    ));
    notes.extend(seed.notes());

    if ink.is_empty() {
        notes.push(format!(
            "no ink pixels in the ROI at threshold {} ({})",
            ink_result.threshold, ink_result.mode
        ));
        return fit_failure_output(
            &img,
            roi,
            model.name(),
            "insufficient_ink",
            Statistics::zero(0),
            None,
            notes,
            spec.options.min_support_px,
        );
    }

    let seed_curve = match seed.initial_curve() {
        Ok(c) => c,
        Err(SeedFailure { reason, message }) => {
            notes.push(message);
            return fit_failure_output(
                &img,
                roi,
                model.name(),
                reason,
                Statistics::zero(ink.len() as u64),
                None,
                notes,
                spec.options.min_support_px,
            );
        }
    };
    // Flatten the seed once in paper space (sagitta-checked; a refusal means the seed can
    // never be measured honestly at the requested tolerance) and map it to pixels.
    let seed_sampled = match seed_curve.flatten(spec.options.sagitta_um) {
        Ok(s) => s,
        Err(e) => {
            notes.push(e.message.clone());
            return fit_failure_output(
                &img,
                roi,
                model.name(),
                e.reason,
                Statistics::zero(ink.len() as u64),
                None,
                notes,
                spec.options.min_support_px,
            );
        }
    };
    let seed_px = map_sampled_to_px(&seed_sampled, &spec.calibration);
    let seed_px_index = PolylineIndex::build(&seed_px);
    let support0 = associate(&ink, &seed_px, &seed_px_index, assoc_px);

    if support0.len() < spec.options.min_support_px {
        let eval = evaluate(
            &seed_curve,
            &seed_sampled,
            &seed_px,
            &ink,
            &spec.calibration,
            &eval_opts,
            Some(support0.clone()),
        );
        let mut stats = eval.stats.clone();
        stats.within_tolerance = false;
        stats.confidence = 0.0;
        notes.push(format!(
            "insufficient support: {} ink pixel(s) lie within {} px of the seed curve, below min_support_px {}; statistics describe the seed curve and no fit was produced",
            support0.len(),
            fmt_num(assoc_px),
            spec.options.min_support_px
        ));
        return fit_failure_output(
            &img,
            roi,
            model.name(),
            "insufficient_support",
            stats,
            Some(&seed_px),
            notes,
            spec.options.min_support_px,
        );
    }

    // --- deterministic fit rounds with support re-association ---------------------------
    let mut support_idx = support0;
    let mut fitted: Option<Curve> = None;
    let mut fail: Option<(&'static str, String)> = None;
    let mut rounds_used = 0usize;
    for round in 0..=4 {
        rounds_used = round + 1;
        let pts: Vec<Pt> = support_idx.iter().map(|&i| ink[i].paper).collect();
        match fit_model(model, &seed_curve, &seed_sampled, &pts, &spec.calibration, &eval_opts) {
            Ok(c) => fitted = Some(c),
            Err((r, m)) => {
                fail = Some((r, m));
                fitted = None;
                break;
            }
        }
        let Some(candidate) = fitted.as_ref() else {
            fail = Some(("cannot_fit", "fit produced no curve".to_string()));
            break;
        };
        let candidate_paper = match candidate.flatten(spec.options.sagitta_um) {
            Ok(s) => s,
            Err(e) => {
                fail = Some((e.reason, e.message));
                fitted = None;
                break;
            }
        };
        let cpx = map_sampled_to_px(&candidate_paper, &spec.calibration);
        let cpx_index = PolylineIndex::build(&cpx);
        let new_support = associate(&ink, &cpx, &cpx_index, assoc_px);
        if new_support.len() < spec.options.min_support_px {
            fail = Some((
                "insufficient_support",
                format!(
                    "after refit round {} only {} ink pixel(s) lie within {} px of the fitted curve (min_support_px {})",
                    round + 1,
                    new_support.len(),
                    fmt_num(assoc_px),
                    spec.options.min_support_px
                ),
            ));
            fitted = None;
            break;
        }
        if new_support == support_idx {
            break;
        }
        support_idx = new_support;
    }

    // Helper: evaluate the seed curve for failure statistics (never reported as within
    // tolerance). Reuses the seed flattening already computed above.
    let seed_failure_stats = |notes: &mut Vec<String>, message: String| -> Statistics {
        let eval = evaluate(
            &seed_curve,
            &seed_sampled,
            &seed_px,
            &ink,
            &spec.calibration,
            &eval_opts,
            None,
        );
        let mut stats = eval.stats.clone();
        stats.within_tolerance = false;
        stats.confidence = 0.0;
        notes.push(message);
        notes.push("statistics describe the seed curve; no fit was produced".to_string());
        stats
    };

    let Some(fitted_raw) = fitted else {
        let (reason, message) = fail.unwrap_or(("cannot_fit", "fit produced no curve".to_string()));
        let stats = seed_failure_stats(&mut notes, message);
        return fit_failure_output(
            &img,
            roi,
            model.name(),
            reason,
            stats,
            Some(&seed_px),
            notes,
            spec.options.min_support_px,
        );
    };

    let quantised = fitted_raw.quantize();
    if let Err((reason, message)) = validate_fitted(&quantised) {
        let stats = seed_failure_stats(&mut notes, message);
        return fit_failure_output(
            &img,
            roi,
            model.name(),
            reason,
            stats,
            Some(&seed_px),
            notes,
            spec.options.min_support_px,
        );
    }

    // Statistics are measured on the quantised command curve (what will be committed):
    // flatten it once in paper space and map that flattening to pixels.
    let quant_paper = match quantised.flatten(spec.options.sagitta_um) {
        Ok(s) => s,
        Err(e) => {
            let stats = seed_failure_stats(&mut notes, e.message.clone());
            return fit_failure_output(
                &img,
                roi,
                model.name(),
                e.reason,
                stats,
                Some(&seed_px),
                notes,
                spec.options.min_support_px,
            );
        }
    };
    let quant_px = map_sampled_to_px(&quant_paper, &spec.calibration);
    let eval = evaluate(
        &quantised,
        &quant_paper,
        &quant_px,
        &ink,
        &spec.calibration,
        &eval_opts,
        None,
    );
    if (eval.stats.support_points as usize) < spec.options.min_support_px {
        let mut stats = eval.stats.clone();
        stats.within_tolerance = false;
        stats.confidence = 0.0;
        notes.push(format!(
            "the quantised fitted curve has only {} support ink pixel(s) (< min_support_px {}); no command emitted",
            eval.stats.support_points, spec.options.min_support_px
        ));
        return fit_failure_output(
            &img,
            roi,
            model.name(),
            "insufficient_support",
            stats,
            Some(&seed_px),
            notes,
            spec.options.min_support_px,
        );
    }

    let within = eval.stats.within_tolerance;
    notes.push(format!(
        "fit: {rounds_used} least-squares round(s); statistics measured on the quantised command curve: {}",
        describe_curve(&quantised)
    ));
    if !within {
        notes.push(tolerance_note(&eval.stats, &spec.options));
    }
    notes.extend(eval.notes.iter().cloned());

    let command = Command {
        name: model.command_name().to_string(),
        version: 1,
        args: quantised.command_args(&spec.layer),
    };
    let legend = success_legend("FIT", model.name(), &eval.stats);
    let overlay_png = render_png(&OverlayInput {
        img: &img,
        roi,
        curve_px: Some(&eval.curve_px),
        seed_px: None,
        whiskers: &eval.whiskers,
        curve_good: within,
        legend: &legend,
    })?;
    Ok(RunOutput {
        result: TraceResult {
            schema: RESULT_SCHEMA,
            op: "fit",
            ok: true,
            model: model.name().to_string(),
            reason: None,
            command: Some(command),
            statistics: eval.stats,
            overlay: Some("overlay.png".to_string()),
            notes,
        },
        overlay_png,
    })
}

/// Check the quantised fitted curve against the entity contract; specific typed reasons
/// for the arc / line edge cases.
fn validate_fitted(q: &Curve) -> Result<(), (&'static str, String)> {
    match q {
        Curve::Arc { sweep_mdeg, .. } => {
            if sweep_mdeg.abs() >= 360_000.0 {
                return Err((
                    "full_turn_arc",
                    "the fitted arc spans a full turn; use the circle model instead".to_string(),
                ));
            }
            if *sweep_mdeg == 0.0 {
                return Err((
                    "cannot_fit",
                    "the fitted arc sweep rounds to 0 mdeg".to_string(),
                ));
            }
        }
        Curve::Ellipse { sweep_mdeg, .. } => {
            if *sweep_mdeg == 0.0 {
                return Err((
                    "cannot_fit",
                    "the fitted ellipse sweep rounds to 0 mdeg".to_string(),
                ));
            }
        }
        Curve::Line { a, b } => {
            if a == b {
                return Err((
                    "cannot_fit",
                    "the fitted line endpoints round to the same point".to_string(),
                ));
            }
        }
        _ => {}
    }
    q.validate()
        .map_err(|e| ("cannot_fit", format!("fitted curve violates the entity contract after quantisation: {e}")))
}

/// Angular extent from folded support offsets `off in [0, 2π)` measured along the seed's
/// sweep direction: returns `(min_off, max_off)` over support points within
/// `sweep0 + margin` of the seed start. Points wrapped behind the start (offset near 2π)
/// are ignored.
fn extent_from_offsets(offsets: &[f64], sweep0: f64, margin: f64) -> Option<(f64, f64)> {
    let mut mn = f64::INFINITY;
    let mut mx = f64::NEG_INFINITY;
    let mut any = false;
    for &off in offsets {
        if off <= sweep0 + margin {
            any = true;
            if off < mn {
                mn = off;
            }
            if off > mx {
                mx = off;
            }
        }
    }
    if any {
        Some((mn, mx))
    } else {
        None
    }
}

/// Fit one model to paper-space support points.
fn fit_model(
    model: ModelKind,
    seed_curve: &Curve,
    seed_sampled: &Sampled,
    pts: &[Pt],
    calib: &Calibration,
    eval_opts: &EvalOptions,
) -> Result<Curve, (&'static str, String)> {
    let assoc_um = eval_opts.assoc_radius_px * calib.nominal_um_per_px();
    let to_rad = std::f64::consts::PI / 180_000.0;
    let to_mdeg = 180_000.0 / std::f64::consts::PI;
    let tau = std::f64::consts::TAU;
    match model {
        ModelKind::Line => match seed_curve {
            Curve::Line { a, b } => fitcore::fit_line_tls(pts, *a, *b)
                .map(|(a, b)| Curve::Line { a, b })
                .ok_or((
                    "cannot_fit",
                    "line total-least-squares fit failed: support points are coincident or the projected seed segment is degenerate".to_string(),
                )),
            _ => Err(("cannot_fit", "internal: seed curve is not a line".to_string())),
        },
        ModelKind::Circle => match seed_curve {
            Curve::Circle { center, radius } => fitcore::fit_circle_lm(pts, (center.x, center.y, *radius))
                .map(|(cx, cy, r)| Curve::Circle {
                    center: Pt::new(cx, cy),
                    radius: r,
                })
                .ok_or((
                    "cannot_fit",
                    "circle geometric least-squares fit failed to converge to a positive radius".to_string(),
                )),
            _ => Err(("cannot_fit", "internal: seed curve is not a circle".to_string())),
        },
        ModelKind::Arc => {
            let Curve::Arc {
                center,
                radius,
                start_mdeg,
                sweep_mdeg,
            } = seed_curve
            else {
                return Err(("cannot_fit", "internal: seed curve is not an arc".to_string()));
            };
            let (cx, cy, r) = fitcore::fit_circle_lm(pts, (center.x, center.y, *radius)).ok_or((
                "cannot_fit",
                "arc circle fit failed to converge to a positive radius".to_string(),
            ))?;
            let dir = if *sweep_mdeg >= 0.0 { 1.0 } else { -1.0 };
            let start0 = start_mdeg * to_rad;
            let sweep0 = (sweep_mdeg * to_rad).abs();
            let margin = (assoc_um / r).min(0.999_999).asin() + 1e-9;
            if sweep0 + 2.0 * margin >= tau {
                return Err((
                    "cannot_fit",
                    "arc seed is too close to a full turn for a well-defined angular extent; use the circle model".to_string(),
                ));
            }
            let mut offsets = Vec::with_capacity(pts.len());
            for p in pts {
                let theta = (p.y - cy).atan2(p.x - cx);
                offsets.push((dir * (theta - start0)).rem_euclid(tau));
            }
            let Some((mn, mx)) = extent_from_offsets(&offsets, sweep0, margin) else {
                return Err((
                    "cannot_fit",
                    "no support point falls within the seed arc sweep".to_string(),
                ));
            };
            let sweep_new = dir * (mx - mn);
            if sweep_new.abs() >= tau - 1e-6 {
                return Err((
                    "full_turn_arc",
                    "the support points cover a full turn; use the circle model instead".to_string(),
                ));
            }
            if sweep_new.abs() < 1e-9 {
                return Err(("cannot_fit", "fitted arc sweep is zero".to_string()));
            }
            if sweep_new.abs() * r * calib.nominal_px_per_um() < 1.0 {
                return Err(("cannot_fit", "fitted arc is shorter than 1 px".to_string()));
            }
            let start_new = start0 + dir * mn;
            Ok(Curve::Arc {
                center: Pt::new(cx, cy),
                radius: r,
                start_mdeg: (start_new * to_mdeg).rem_euclid(360_000.0),
                sweep_mdeg: sweep_new * to_mdeg,
            })
        }
        ModelKind::Ellipse => {
            let Curve::Ellipse {
                center,
                major,
                minor,
                rotation_mdeg,
                start_mdeg,
                sweep_mdeg,
            } = seed_curve
            else {
                return Err(("cannot_fit", "internal: seed curve is not an ellipse".to_string()));
            };
            let seed_e = EllipseParams {
                center: *center,
                major: *major,
                minor: *minor,
                rot: rotation_mdeg * to_rad,
            };
            let fit = fitcore::fit_ellipse(pts, seed_e).ok_or((
                "cannot_fit",
                "ellipse fit failed (degenerate support or non-elliptic conic)".to_string(),
            ))?;
            let full = sweep_mdeg.abs() >= 360_000.0 - 1e-9;
            if full {
                return Ok(Curve::Ellipse {
                    center: fit.center,
                    major: fit.major,
                    minor: fit.minor,
                    rotation_mdeg: fit.rot * to_mdeg,
                    start_mdeg: 0.0,
                    sweep_mdeg: 360_000.0,
                });
            }
            let dir = if *sweep_mdeg >= 0.0 { 1.0 } else { -1.0 };
            let start0 = start_mdeg * to_rad;
            let sweep0 = (sweep_mdeg * to_rad).abs();
            let margin_t = (assoc_um / fit.minor).min(0.5);
            if sweep0 + 2.0 * margin_t >= tau {
                return Err((
                    "cannot_fit",
                    "elliptical arc seed is too close to a full turn for a well-defined angular extent; use a full ellipse".to_string(),
                ));
            }
            let mut offsets = Vec::with_capacity(pts.len());
            for p in pts {
                let t = fit.param_of(*p);
                offsets.push((dir * (t - start0)).rem_euclid(tau));
            }
            let Some((mn, mx)) = extent_from_offsets(&offsets, sweep0, margin_t) else {
                return Err((
                    "cannot_fit",
                    "no support point falls within the seed elliptical arc sweep".to_string(),
                ));
            };
            let sweep_new = dir * (mx - mn);
            if sweep_new.abs() >= tau - 1e-6 {
                return Ok(Curve::Ellipse {
                    center: fit.center,
                    major: fit.major,
                    minor: fit.minor,
                    rotation_mdeg: fit.rot * to_mdeg,
                    start_mdeg: 0.0,
                    sweep_mdeg: 360_000.0,
                });
            }
            if sweep_new.abs() < 1e-9 {
                return Err(("cannot_fit", "fitted ellipse sweep is zero".to_string()));
            }
            let start_new = start0 + dir * mn;
            Ok(Curve::Ellipse {
                center: fit.center,
                major: fit.major,
                minor: fit.minor,
                rotation_mdeg: fit.rot * to_mdeg,
                start_mdeg: (start_new * to_mdeg).rem_euclid(360_000.0),
                sweep_mdeg: sweep_new * to_mdeg,
            })
        }
        ModelKind::Bezier => {
            let Curve::Spline { control, .. } = seed_curve else {
                return Err(("cannot_fit", "internal: seed curve is not a spline".to_string()));
            };
            if control.len() != 4 {
                return Err(("cannot_fit", "internal: bezier seed needs 4 control points".to_string()));
            }
            let seed_ctrl = [control[0], control[1], control[2], control[3]];
            // Pin the curve endpoints to the ink extent: the centroid of the support
            // cross-section at each end of the seed parameter range (a band about 1.25 px
            // of arc length wide). Using a band instead of the single extreme pixel keeps
            // the anchor on the stroke centreline rather than on a cap edge.
            let seed_index = PolylineIndex::build(seed_sampled);
            let mut us: Vec<f64> = Vec::with_capacity(pts.len());
            let mut u_min = f64::INFINITY;
            let mut u_max = f64::NEG_INFINITY;
            for p in pts.iter() {
                let n = seed_index.nearest(seed_sampled, *p);
                let u = seed_sampled.param_of_nearest(&n).unwrap_or(0.0).clamp(0.0, 1.0);
                us.push(u);
                if u < u_min {
                    u_min = u;
                }
                if u > u_max {
                    u_max = u;
                }
            }
            let seed_len = seed_sampled.total_length().max(1e-9);
            let band = (1.25 * calib.nominal_um_per_px() / seed_len).max(1e-6);
            let centroid = |lo: f64, hi: f64, fallback_idx: usize| -> Pt {
                let mut sx = 0.0;
                let mut sy = 0.0;
                let mut cnt = 0usize;
                for (i, p) in pts.iter().enumerate() {
                    if us[i] >= lo && us[i] <= hi {
                        sx += p.x;
                        sy += p.y;
                        cnt += 1;
                    }
                }
                if cnt > 0 {
                    Pt::new(sx / cnt as f64, sy / cnt as f64)
                } else {
                    pts[fallback_idx]
                }
            };
            let i_min = (0..pts.len()).min_by(|&a, &b| us[a].total_cmp(&us[b]).then(a.cmp(&b))).unwrap_or(0);
            let i_max = (0..pts.len()).max_by(|&a, &b| us[a].total_cmp(&us[b]).then(b.cmp(&a))).unwrap_or(0);
            let p0 = centroid(u_min, u_min + band, i_min);
            let p3 = centroid(u_max - band, u_max, i_max);
            fitcore::fit_bezier(pts, &seed_ctrl, seed_sampled, p0, p3, 3)
                .map(|c| Curve::Spline {
                    control: c.to_vec(),
                    degree: 3,
                    closed: false,
                })
                .ok_or((
                    "cannot_fit",
                    "cubic bezier least squares failed (singular normal equations or degenerate support)".to_string(),
                ))
        }
        ModelKind::BSpline => {
            let Curve::Spline {
                control,
                degree,
                closed,
            } = seed_curve
            else {
                return Err(("cannot_fit", "internal: seed curve is not a spline".to_string()));
            };
            fitcore::fit_spline(pts, control, *degree as usize, *closed, seed_sampled, 3)
                .map(|c| Curve::Spline {
                    control: c,
                    degree: *degree,
                    closed: *closed,
                })
                .ok_or((
                    "cannot_fit",
                    "B-spline least squares failed (singular normal equations or too little support for the control points)".to_string(),
                ))
        }
    }
}

/// Run `op = check`.
pub fn run_check(spec: &Spec) -> Result<RunOutput, TraceError> {
    let entity = spec
        .entity
        .as_ref()
        .ok_or_else(|| TraceError::Spec("spec.entity is required for op \"check\"".to_string()))?;
    let hint = spec.model.map(|m| m.name());
    let (curve, kind, source) = parse_entity_json(entity, hint)
        .map_err(|e| TraceError::Spec(format!("invalid spec: invalid entity: {e}")))?;
    let (img, roi) = load_image_and_roi(spec)?;
    let eval_opts = build_eval_opts(spec, roi);
    let assoc_px = eval_opts.assoc_radius_px;
    let mut notes: Vec<String> = Vec::new();
    notes.push(spec.calibration.note());

    // Typed check refusal: render the crop with the verdict legend and no curve/stats.
    let check_refusal = |img: &GrayImage,
                         kind: &str,
                         reason: &str,
                         stats: Statistics,
                         notes: Vec<String>|
     -> Result<RunOutput, TraceError> {
        let legend = vec![
            format!("CHECK {} FAIL", upper(kind)),
            format!("REASON {}", upper(reason)),
            "NO INK MEASUREMENT".to_string(),
        ];
        let overlay_png = render_png(&OverlayInput {
            img,
            roi,
            curve_px: None,
            seed_px: None,
            whiskers: &[],
            curve_good: false,
            legend: &legend,
        })?;
        Ok(RunOutput {
            result: TraceResult {
                schema: RESULT_SCHEMA,
                op: "check",
                ok: false,
                model: kind.to_string(),
                reason: Some(reason.to_string()),
                command: None,
                statistics: stats,
                overlay: Some("overlay.png".to_string()),
                notes,
            },
            overlay_png,
        })
    };

    let ink_result = match extract_ink(
        &img,
        roi,
        spec.options.ink_threshold,
        spec.options.max_ink_points,
    ) {
        Ok(r) => r,
        Err(failure) => {
            let reason = failure.reason();
            notes.push(failure.message());
            let ink_count = match failure {
                InkFailure::TooManyInk { ink_points, .. } => ink_points,
                InkFailure::Threshold { .. } => 0,
            };
            return check_refusal(&img, kind, reason, Statistics::zero(ink_count), notes);
        }
    };
    notes.push(ink_note(&ink_result, roi));
    notes.push(format!(
        "association radius {} px (ink within this distance of the curve counts as support and coverage)",
        fmt_num(assoc_px)
    ));
    let ink: Vec<InkPoint> = ink_result
        .ink
        .iter()
        .map(|p| InkPoint::new(*p, &spec.calibration))
        .collect();
    if ink.is_empty() {
        notes.push(format!(
            "the ROI has no ink pixels at threshold {} ({}): residual is not measurable and the rms fields are 0 by convention",
            ink_result.threshold, ink_result.mode
        ));
    }
    // Flatten the authored entity once in paper space (sagitta-checked; a refusal is a
    // typed ok:false result, never a silent tolerance overrun) and map to pixels.
    let paper = match curve.flatten(spec.options.sagitta_um) {
        Ok(s) => s,
        Err(e) => {
            notes.push(e.message.clone());
            return check_refusal(&img, kind, e.reason, Statistics::zero(ink.len() as u64), notes);
        }
    };
    let curve_px = map_sampled_to_px(&paper, &spec.calibration);
    let eval = evaluate(
        &curve,
        &paper,
        &curve_px,
        &ink,
        &spec.calibration,
        &eval_opts,
        None,
    );
    notes.push(format!("checked {source}: {}", describe_curve(&curve)));
    if !eval.stats.within_tolerance {
        notes.push(tolerance_note(&eval.stats, &spec.options));
    }
    notes.extend(eval.notes.iter().cloned());
    let within = eval.stats.within_tolerance;
    let legend = success_legend("CHECK", kind, &eval.stats);
    let overlay_png = render_png(&OverlayInput {
        img: &img,
        roi,
        curve_px: Some(&eval.curve_px),
        seed_px: None,
        whiskers: &eval.whiskers,
        curve_good: within,
        legend: &legend,
    })?;
    Ok(RunOutput {
        result: TraceResult {
            schema: RESULT_SCHEMA,
            op: "check",
            ok: true,
            model: kind.to_string(),
            reason: None,
            command: None,
            statistics: eval.stats,
            overlay: Some("overlay.png".to_string()),
            notes,
        },
        overlay_png,
    })
}
